# 0001 — Engine layers and the extension boundary

> **Languages:** [English](0001-engine-layers-and-the-extension-boundary.md) (primary) · [中文](0001-engine-layers-and-the-extension-boundary.zh-CN.md)

**Status:** Accepted (2026-12-16).
**Date:** 2026-12-16

## Context

The product is a layered, extensible sandbox engine: an enhanced Minecraft-style block sandbox is the base; pluggable gameplay modules (combat, elemental magic, heavy firepower, vehicles, barracks) stack on it to compose different games, and a domain selects the module set in effect within it. The editor is part of the game (see ADR-0002). Two criteria decide whether the layering holds: two games of different genre can land as extension packs with the kernel unchanged; and removing any upper layer leaves the lower layers compiling and running.

Everything else about the engine — which features it ships, how many content formats it supports — is secondary to those two sentences. The layer cut therefore follows one question: what cannot be defined without it.

## Decision

1. The kernel has four layers.
   - World state and storage: entities, operator forest, chunk deltas, timeline; stored in okm.
   - Execution: the tick, the command bus, a read-only snapshot. Every observable change is a command; there is no second mutation path.
   - Services: geometry evaluation, field and tag queries, physics stepping. Pure services, no game rules.
   - Presentation: rendering, animation blending, audio. Binds state to observables; holds no gameplay state. Rendering style is a pluggable presentation choice; entities in one scene may use different styles.
2. Gameplay modules are not kernel: combat, elemental magic, heavy firepower, vehicles and barracks are pluggable modules, each a package of content and logic extension; a domain selects the module set in effect within it. Action sets, element reaction tables, rules, levels, menus are content data.
3. Tools (a modeling editor, a Blender import bridge) are consumers of the engine, not a kernel layer. They speak the same command bus and the same op IR as anything else.
4. Three kinds of extension are kept apart:
   - Content extension: data packs constrained by schema (reaction tables, skills, levels, menus).
   - Logic extension: Wasm or script on the command bus — reads a snapshot, emits commands, hot-reloadable.
   - Kernel extension: a new geometry op, physics primitive or renderer; compile-time traits plus a capability declaration.
5. Elements and actions are content. The kernel provides field/tag queries and a data table of `tag × tag × condition → reaction`; the six element pairs of one game, and the state-derived move matrix of one game, are data in its pack.

## Why not

- **Scripting against arbitrary kernel traits.** That is the usual failure: no version, no capability declaration, one pack breaks the host. Kernel extensions stay compile-time and versioned; logic extensions see only the command bus.
- **Element rules as engine primitives.** It bakes one game's content into the kernel, and the next game cannot reuse the layer.
- **A separate editor application with its own mutation path.** Two mutation paths disagree under concurrency and replay; the editor is a command-bus client.
- **A single giant "engine script" format.** Content packs need schema-bound data without code; a scripting surface cannot replace that constraint.

## Consequences

- The command bus is the only mutation surface for every client: avatar abilities, editor front-ends, Blender publish, logic extensions.
- Kernel extensions must declare their capability (versioned op names, parameter schema), which is also what lets the evaluator's cache key include the kernel version (ADR-0004).
- The open point is the exact shape of the command envelope; it is fixed when P5 lands.
