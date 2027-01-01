# 0031 — Tree defense modes: omni-directional default and directional defensive trees

Status: Accepted 2026-12-31 (tree modes landed 2027-01-01; special construction UI pending)

## Context

Trees currently all use the layered canopy generation from ADR-0027 with vertical leaf panels that block sight. That makes every tree an occluding defensive object. We want traversal-friendly trees by default, keep the existing layered mechanism as an optional defensive kind, and be able to tune attack/defense balance by mixing the two kinds.

## Decision

1. **The default tree is omni-directional (unobstructed).** It has no vertical faces; only horizontal layers remain, and some horizontal blocks may randomly thicken to act as cover/obstacles. Its omni-directional collision has clear layers: a character can only climb or jump up onto them.
2. **Occluding directional trees are a defensive facility.** They require a special construction method and belong to defensive structures rather than ordinary vegetation. The current layered canopy generation mechanism (ADR-0027, with vertical faces) is preserved as one selectable tree kind, optional and not used by default.
3. **Mix ratio 8:2 in the current scene.** Place omni-directional trees and directional trees at 8:2 (omni-directional = 8) for comparison and tuning. Actual scenes may use the same mixed placement; adjusting the directional-tree share tunes the balance between attackers and defenders.
4. **Directional trees are fragile compared with walls.** They can be removed by rushing to the tree base and chopping it down, or by bombardment and similar means. Surrounding directional trees with walls is an efficient defensive construction.

## Why not

- *Use the current layered generation as the default tree:* its vertical faces make every tree a sight-blocking defensive structure; the default tree should provide layered traversal platforms without being an occlusion obstacle.
- *Treat directional trees as ordinary vegetation:* then there is no explicit defense/attack balance knob and no special construction gate; separating the kind lets the directional share be tuned.
- *Give directional trees wall-grade durability:* walls would lose their role; fragileness to close-range chopping and bombardment keeps directional trees as an outer defensive layer that walls protect.

## Consequences

- `VegetationInstance` carries `TreeDefense { Omni (default), Directional }`. Omni generation reuses each species layout, drops every vertical face, and in detailed LOD thickens 28% of horizontal slabs downward by 0.15–0.75 m (conifer cap 0.30 m) with the top level unchanged; thickened slabs become full-collision cover boxes (stored in `TreeCollisionEntry.boxes`, merged into `LudifexObstacles.static_boxes`, removed on felling) instead of mere one-way planks.
- Scatter uses `DEFAULT_DIRECTIONAL_TREE_SHARE = 0.2` (8:2 omni:directional); the app can override it with `LUDIFEX_DIRECTIONAL_TREE_RATIO=0..1`. The dev clearing places a showcase omni tree and a directional tree side by side for comparison.
- Directional trees keep the ADR-0027 layered generation unchanged and are off by default; their detailed-LOD trunks alternate dark/light 1-foot bands (lighter bark every other 1 ft) so they are easy to tell apart from omni trees. Existing chop/shockwave felling applies to both kinds. A special defensive construction UI and wall-enclosure fortification interaction remain pending.
