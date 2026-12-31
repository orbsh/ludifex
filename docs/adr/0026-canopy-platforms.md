# ADR-0026 — Tree canopy as interactive plank platforms

Status: Accepted 2026-12-31

## Context

Low-poly tree crowns were blobs or cones: decorative only, hard to read as silhouettes when same-coloured, and unusable as movement space. The design discussion settled on turning broadleaf canopies into structures of rectangular planks that are cheap, readable with dark outlines and playable (jump-through platforms, cover, hiding), with sparse-leaf trees like palm getting only a few flat elongated platforms.

## Decision

1. Trees (broadleaf/willow/conifer) use deterministic 90-degree-grid plank layouts generated from a seed derived from the tree position and world seed. Planks are axis-aligned boxes snapped to the 0.15 m grid; thickness is fixed at half a foot (0.15 m).
2. Dense canopies start with a fragmented base cluster: one larger trunk-connector plank (1.2 m square) plus up to three fragmented planks around the trunk, never a complete ring; open gaps and holes let a careless player fall through. Four descending satellite steps from the ground reach the base cluster (step height ≤ 0.62 m), followed by upward satellite platforms and floating vertical baffle clusters. Horizontal plank length/width are 1–2 arm lengths (0.6–1.2 m, arm length taken 0.6 m); every platform is reachable from the ground; pieces do not overlap; platforms keep ≥ 0.15 m gaps and stay porous.
3. Sparse-leaf trees (Willow profile) get only a few elongated flat platforms (four 1.2 m × 0.6 m planks), no base ring and no vertical baffles.
4. Sunlight rule: lit faces are solid, backlit faces are passable. Horizontal planks are one-way platforms (solid top, passable underside, support only when the top is lit); vertical boards are one-way walls (solid side = normal pointing towards the sun, passable from the backlit side). Both the two-tone face colours and the collision flags derive from the same sun direction.
5. Vertical baffles are short pieces (0.45–0.75 m tall, 0.30–0.60 m long, same orientation within a cluster), staggered front/back/left/right, hovering 0.30–0.45 m above the platform instead of being attached to it.
6. Occlusion and hiding are physical: opaque planks block sight like walls, gaps at staggered angles let observers see inside selectively, and the outer surface stays porous (no large solid panels, gaps between platforms). No non-reciprocal one-way visibility is implemented.
7. Sun is fixed today but modelled as a `CanopySun` resource with future movement in mind: a `CanopyRuntime` timer checks the sun direction once every 10 game minutes (600 s), not per frame; only when the direction changed does it rebuild lit/shadow meshes and regenerate one-way collision lists. Outline hulls are static.
8. Rendering: per-tree unique meshes split into lit and shadow vertex-face sets (two-tone per kind), plus an expanded dark unlit outline hull with `cull_mode: Front` for a stylized edge. A showcase broadleaf tree is placed inside the starting clearing so the platforms can be reached from spawn.

## Why not

- Traditional leaf cards/blobs: cheap but decoration-only and low readability when colours merge; they also cannot carry the jump/hide gameplay.
- Unconstrained random layout: can generate overlaps, unreachable platforms or sealed shells; generation keeps the random composition but enforces reachability, gaps, non-overlap and porosity.
- A single large vertical board per platform: blocks too much of the canopy face and reads as a wall; small same-orientation staggered floating pieces give cover without sealing.
- One-way visibility/rendering: contradicts gaps that let outside viewers peek inside and complicates camera/multiplayer; physical opaque planks with staggered gaps achieve angle-dependent hiding.
- Real-time sunlight checks: per-frame scans of all canopy faces are unnecessary; a ten-minute check with unchanged-direction short-circuit is enough for future moving sun.

## Consequences

- `ludifex-bevy` adds `CanopyPlatform` and `CanopyBoard` one-way obstacles; `LudifexObstacles::support_height` accepts lit platforms and `resolve` passes the backlit side of boards while blocking the lit side. Unit tests cover one-way landing/passing and jump-over clearance.
- `ludifex-app` adds `canopy.rs` (layout generator, mesh builder, sun resource/periodic check, materials, tests) and wires canopy trees in `setup_scene`; gate green (app 33 tests, bevy plugin 35 tests).
- Canopy occlusion is physical geometry only; camera occlusion avoidance and any line-of-sight AI remain future work.
