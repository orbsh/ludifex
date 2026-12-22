# 0006 — Module extension architecture on Bevy

> **Languages:** [English](0006-module-extension-architecture-on-bevy.md) (primary) · [中文](0006-module-extension-architecture-on-bevy.zh-CN.md)

**Status:** Accepted (2026-12-19; amended 2026-12-21 — module selection is domain-scoped, not match-scoped) — extension contract landed (`crates/ludifex-ext`, 10 tests).
**Date:** 2026-12-19

## Context

ADR-0001 fixes the kernel layers and separates three extension kinds (content, logic, kernel); it says gameplay modules are packages of content and logic, and that a domain selects the module set in effect within it. It does not say how a module is loaded, how a selection is checked, or how module systems meet the kernel's tick. The runtime framework is Bevy: the event loop, ECS storage, schedules and the plugin build hook all come from it.

Bevy's `Plugin` trait alone is not enough for this boundary.

- A `Plugin` carries no identity, version or dependency list; `add_plugins` installs whatever the shell calls it with, in source order. A domain names a module set, so the set has to be checked before anything runs; a missing module has to fail loudly instead of producing a half-configured world.
- Bevy cannot remove a plugin after the app is built, and one world holds many domains at once — authored regions and skill-spawned fields — which appear and disappear while the world runs. Per-domain plugin installation is therefore not available: modules are installed once for the world, and which modules are in effect in a domain is rule data.
- Plugin code can reach the whole `World`; ADR-0001 allows exactly one mutation path, the command bus. The install hook therefore has to hand modules a command outbox and a read-only snapshot, not world state.
- Rule systems from the kernel and from different modules share the `FixedUpdate` schedule; without named sets the order between "emit a command", "apply" and "publish" is incidental.

## Decision

1. **One `App` per world; all available modules are installed once at startup, and at runtime a domain selects which of them are in effect within it.** The kernel plugin is installed first, then every linked module in resolved order at startup. At runtime a domain's module set is rule data judged at the single authority check in `Apply`, not plugin installation; a domain can be created, moved or removed without rebuilding the app. Content packs stay data and can reload without rebuilding the app.
2. **A module is a manifest plus a build hook (`ludifex_ext::Module`).** `manifest()` returns `ModuleManifest { id, version, requires }`; `build(&self, app: &mut App)` configures the app. The runtime installs it through a Bevy plugin wrapper named `ludifex-module:<id>`, so Bevy's plugin registry stays the single install path. `requires` names other modules, never kernel crates.
3. **Selection is a set; module order is derived, never written.** `ModuleRegistry::resolve(ModuleSet)` closes the selection over `requires`, then orders it dependency-first with a lexical tie-break. The same set always resolves to the same order regardless of how the set was written. An unknown selected module, a requirement that is not registered, and a requirement cycle are refused before any plugin is installed or a domain enters the world; `apply` leaves the app untouched on error. A duplicate id at registration is refused; there is no silent shadowing.
4. **The kernel owns the tick chain; modules only place systems in its sets.** `configure_kernel_schedule` chains `LudifexSet::Emit → Apply → Publish` inside `FixedUpdate`. In `Emit` a module reads the last published snapshot and emits commands into `CommandOut<C>`. Only the kernel's `Apply` system drains `CommandOut` (authority check against the domain's module set and rules, world mutation); only its `Publish` system replaces `Snapshot<S>`. Modules and presentation read `Snapshot<S>` in `Update` or in a later tick's `Emit`; they never hold world state.
5. **Modules interact through kernel surfaces only: commands, the snapshot and content data.** A module may add its own components, resources, events and systems; it may not name another module's Rust types or mutate world state. Cross-module coupling is data (reaction tables, field and tag queries) or commands, not a compile-time edge between module crates. A module never relies on install order for correctness; ordering comes from `requires` and the sets.
6. **The three extension kinds map onto three mechanisms (ADR-0001):**
   - Kernel extension (geometry op, physics primitive, renderer): a compile-time trait seam plus a capability declaration; not a module.
   - Gameplay module: `Module` (manifest plus build), compile-time linked; a domain selects whether it is in effect there; it may bundle content packs.
   - Logic extension (Wasm or script, P9): hosted inside a module later and sees only `CommandOut` and `Snapshot`; it gets no new plugin path.
   Content packs are schema-bound data loaded by modules or the kernel, not plugins. Presentation styles are modules on the same route; binding a style to an entity is presentation-layer work and does not change this contract.
7. **Bevy 0.20.1 is pinned (`default-features = false`, feature `std`), with rust-version 1.97.** avian3d 0.8.0 declares `bevy ^0.20`; the pair is recorded now because the extension contract compiles against it.

## Why not

- **Raw `Plugin` as the only abstraction.** No id, no dependency check, no selection; a module missing from the registry silently vanishes from the domain or fails deep inside a system.
- **Per-domain plugin installation.** Bevy plugins are app-wide and cannot be removed once the app is built, while domains coexist and change at runtime. Domain-scoped activation is rule data, not plugin installation.
- **Let modules write `World` directly for speed.** Two mutation paths break replay, the command journal and multiplayer authority (ADR-0001).
- **A module as an untyped data pack only.** Content schema cannot express rules; gameplay logic needs systems. A script host is the logic extension, deferred to P9.
- **Install in `add_plugins` call order.** The order becomes the order of lines in the shell's source; the same module set would assemble differently in two binaries.

## Consequences

- A shell (game binary, editor, tests) builds one app per world by registering the linked modules and applying the kernel and modules once; a headless test app is an `App` with the kernel stub and the installed modules. A domain's module set is checked with `resolve` before the domain enters the world.
- Module ids, versions and requirements are visible diagnostics (`ludifex-module:<id>`).
- A mismatch surfaces at assembly or at domain definition: an unknown module, a missing requirement or a cycle is an error value naming both sides; there is no partially installed app.
- `CommandOut<C>` and `Snapshot<S>` live in the extension crate as generic resources; the kernel instantiates them with its concrete command and snapshot types.
- Deferred: content-pack loading and schema validation, hot reload, the Wasm logic host, per-domain evaluation of module sets (P9), per-entity presentation style binding, multiplayer write-domain authority (P9).
