# ludifex

[中文版](README.zh-CN.md)

A layered, extensible sandbox engine: an enhanced Minecraft-style block sandbox as the base, with pluggable gameplay modules — combat, barracks, building, magic, heavy firepower, vehicles — stacked on it to compose different games; a domain selects which modules and rules apply within it. The editor is part of the game. `world tree` in these documents names only the model's data structure (the world tree beside item trees of the forest), not the product.

**Highlight — Duet (Gandalf) mode.** One character fights through two input channels: swing a sword in Embodied, switch to Observer to cast a ground-target spell, switch back to Embodied to continue the combo. Observer has no fine control, so the cast must fit the swing's recovery window — cast too slowly and the character stands idle after the swing. Teleport sharpens the tempo: switching to Observer while an action has not finished casts teleport without wind-up, and switching back to Embodied on arrival cancels the recovery animation and enters the attack-ready state at once — played fast enough, the blade falls from afar and the character appears in front of the opponent (ADR-0040, ADR-0041).

**Status: pre-alpha. Phases 0a, 0, 1, 2, 2.5, 3, 4, 5, 6, 7 and 8 are landed (`ludifex-ext`, `ludifex-op`, `ludifex-kernel`, `ludifex-eval`, `ludifex-store`, `ludifex-world`, `ludifex-bevy`, `ludifex-blender`); Phases 9a–9f, Phase 10 (performance route, ADR-0007), Phase 11 (chunk content and streaming), Phase 12 (vertical slice), Phase 13 (terrain generation), Phase 14 (keyboard/mouse input and voxel picking) and Phase 15 (window application) and Phase 16 (mesh heightfield terrain, sculpt tools, roaming camera and showcase map), procedural low-poly vegetation and viewport frame (Phases 17–24), and Phase 26 (rigged CC0 wooden mannequin protagonist) Phase 27 (algorithm-generated symmetric low-poly humanoid companions) Phase 28 (algorithm-generated wooden mannequin comparison) Phase 29 (data-driven creature spec generator for mannequin and deer) and Phase 30 (humanoid on creature spec with configurable triangle budget) are landed. Run `cargo run -p ludifex-app -- 2026`: WASD walk, mouse looks, F toggles view lock, Alt+F viewport lock, Ctrl+F character lock, Ctrl+Shift+F flight/ground (god mode toggles all; game flight requires unit capability; RTS refuses character lock); wheel zooms unless view lock is on; unlocked viewport becomes a movable/resizable/rotatable rectangular frame (drag border to move, corner handles scale, top knob rotates; right-drag look still rotates the camera when view lock is off); 1-4 select sculpt brush, LMB sculpts / RMB lowers in locked viewport, `?` opens the keyboard help/config overlay, `:` opens the command console (`help` lists commands; `mode rpg|rts|god`, `select character <id>...`, `select all`, `select chunk <x> <z>` + `inspect`, `camera character_lock on|off`, `camera viewport_lock on|off`, `camera view_lock on|off`, `camera distance <d>`), in RTS mode mouse click picks a character and dragging draws a selection box (Shift adds/toggles); compact top-bar HUD rings (crosshair/square/circle/wings) show active view/viewport/character locks and flight; Esc closes/releases the cursor; `LUDIFEX_CHILD_EXT=/path` installs an induction-style resident stdio logic extension.** The order of work is [docs/PLAN.md](docs/PLAN.md); the rulings are [docs/adr/](docs/adr/README.md).

## Shape

The core mechanism is reference-driven incremental modeling: in player view every modeling verb must name an existing target in the scene, takes its parameters from that target, and only adds to the scene. The world tree has no leaf without a reference. Item trees (a workshop, an inventory) are separate trees of the same schema; placement is one instance node on the world tree pointing at an item tree. "No creation from the void" is therefore a permission table over four root origins, not a geometry axiom.

```text
world tree ── instance node ── item tree (workshop / author / import)
   │
   └─ nodes: reference(s) + op + params + decoration children  (a DAG)
```

Geometry is evaluated through an engine-owned op IR; kernels (B-rep, mesh, SDF) are backends behind a trait. The kernel op set keeps the sweep family, shell/offset, boolean, section and measure; it has no fillet or chamfer. Evaluation caches on (subtree hash × kernel version); appending a leaf is O(1), editing an old node invalidates its ancestors. Presentation is pluggable the same way: rendering style is a presentation module, and entities in one scene may use different styles.

## Layout

- `crates/ludifex-ext` — module extension contract: manifests, selection resolution, kernel schedule sets, command outbox and snapshot handles
- `crates/ludifex-op` — op IR, operator DAG, subtree hashes, anchors
- `crates/ludifex-kernel` — geometry backend trait and adapters, boolmesh mesh authoring backend
- `crates/ludifex-eval` — evaluator, cache, invalidation
- `crates/ludifex-store` — the forest in okm
- `crates/ludifex-world` — trees, root origins, authority, references, chunk deltas
- `crates/ludifex-bevy` — Bevy plugin: components, async evaluation, mesh and collider swap
- `crates/ludifex-app` — window application: terrain fly camera, dig/place tools, cursor lock
- `crates/ludifex-blender` — glTF import with anchors, publish migration
- `crates/ludifex-logic` — Wasm logic extension host: snapshot in, batched command envelopes out, fuel budget

## Docs

Every document has an English primary file and a `.zh-CN.md` Chinese twin beside it.

| Document | What it holds |
|---|---|
| [docs/PLAN.md](docs/PLAN.md) | phases P0–P9, each with its task order and gate |
| [docs/adr/0001](docs/adr/0001-engine-layers-and-the-extension-boundary.md) | the four kernel layers and the three kinds of extension |
| [docs/adr/0002](docs/adr/0002-reference-driven-incremental-modeling.md) | reference, affordance, the two parameterization levels, anchors |
| [docs/adr/0003](docs/adr/0003-operator-forest-and-four-roots.md) | world tree, item tree, placement edge, four root origins, blueprints |
| [docs/adr/0004](docs/adr/0004-evaluation-cache-retention.md) | cache key, invalidation, checkpoints and flattening, runtime vs author retention |
| [docs/adr/0005](docs/adr/0005-kernel-op-set-and-backend-seam.md) | the op set, why fillet is out, backend trait, tool status |
| [docs/adr/0006](docs/adr/0006-module-extension-architecture-on-bevy.md) | module manifest, selection resolution, kernel schedule sets, one app per world with domain-selected modules |
| [docs/adr/0007](docs/adr/0007-performance-route-chunks-and-procedural-geometry.md) | performance route: chunk visibility, greedy meshing, LOD/HLOD, shared meshes, simple colliders |

Design discussion lives in the wiki: `game-design-logic.md`, section 「分层可扩展引擎：参考驱动的增量建模」 (Chinese).
