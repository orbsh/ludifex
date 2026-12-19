# yggdrasil

A layered, extensible sandbox engine: an enhanced Minecraft-style block sandbox as the base, with pluggable gameplay modules — combat, elemental magic, heavy firepower, vehicles, barracks — stacked on it to compose different games; a PvP match selects which modules are enabled. The editor is part of the game. Chinese name: 《世界树》; `world tree` in these documents names only the model's data structure (the world tree beside item trees of the forest), not the product.

**Status: pre-alpha, docs only — no code yet.** The order of work is [docs/PLAN.md](docs/PLAN.md); the rulings are [docs/adr/](docs/adr/README.md).

## Shape

The core mechanism is reference-driven incremental modeling: in player view every modeling verb must name an existing target in the scene, takes its parameters from that target, and only adds to the scene. The world tree has no leaf without a reference. Item trees (a workshop, an inventory) are separate trees of the same schema; placement is one instance node on the world tree pointing at an item tree. "No creation from the void" is therefore a permission table over four root origins, not a geometry axiom.

```text
world tree ── instance node ── item tree (workshop / author / import)
   │
   └─ nodes: reference(s) + op + params + decoration children  (a DAG)
```

Geometry is evaluated through an engine-owned op IR; kernels (B-rep, mesh, SDF) are backends behind a trait. The kernel op set keeps the sweep family, shell/offset, boolean, section and measure; it has no fillet or chamfer. Evaluation caches on (subtree hash × kernel version); appending a leaf is O(1), editing an old node invalidates its ancestors. Presentation is pluggable the same way: rendering style is a presentation module, and entities in one scene may use different styles.

## Layout (planned)

- `crates/yggdrasil-op` — op IR, operator DAG, subtree hashes, anchors
- `crates/yggdrasil-kernel` — geometry backend trait and adapters
- `crates/yggdrasil-eval` — evaluator, cache, invalidation
- `crates/yggdrasil-store` — the forest in okm
- `crates/yggdrasil-world` — trees, root origins, authority, references, chunk deltas
- `crates/yggdrasil-bevy` — Bevy plugin (P7)
- `crates/yggdrasil-blender` — glTF import with anchors, publish migration (P8)

## Docs

| Document | What it holds |
|---|---|
| [docs/PLAN.md](docs/PLAN.md) | phases P0–P9, each with its task order and gate |
| [docs/adr/0001](docs/adr/0001-engine-layers-and-the-extension-boundary.md) | the four kernel layers and the three kinds of extension |
| [docs/adr/0002](docs/adr/0002-reference-driven-incremental-modeling.md) | reference, affordance, the two parameterization levels, anchors |
| [docs/adr/0003](docs/adr/0003-operator-forest-and-four-roots.md) | world tree, item tree, placement edge, four root origins, blueprints |
| [docs/adr/0004](docs/adr/0004-evaluation-cache-retention.md) | cache key, invalidation, checkpoints and flattening, runtime vs author retention |
| [docs/adr/0005](docs/adr/0005-kernel-op-set-and-backend-seam.md) | the op set, why fillet is out, backend trait, tool status |

Design discussion lives in the wiki: `game-design-logic.md`, section 「分层可扩展引擎：参考驱动的增量建模」 (Chinese).
