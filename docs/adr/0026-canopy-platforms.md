# ADR-0026 — Tree canopy as layered plank shells

Status: Accepted 2026-12-31

## Context

Low-poly tree crowns were decorative blobs or cones: hard to read when colours merge, and unusable as movement space. The canopy direction is a layered plank shell that is cheap, readable with dark outlines, porous enough to hide in, and playable; sparse-leaf trees like palms need only a few elongated flat platforms. Later rulings decoupled passability from sunlight, added seasonal looks and dropped cross-tree overlap detection (overlaps are drawn directly).

## Decision

1. Double-random layout. The silhouette is stacked from 6-foot cubes (1.8 m) in connected layers. Broadleaf seeds grow 3–5 random connected outer-ring layers; conifer seeds use regular square rings that shrink by half a cube of radius per layer (slope is a constant, default 0.5 cube) until the single-cell top layer. The canopy geometry is no longer face panels with horizontal top/bottom sheets: each layer's cells are filled with randomly staggered vertical bars of 1/2-foot square cross-section (0.15 m × 0.15 m) at random density (at least one bar per cell in detailed mode); tops of the layers are the walkable surface, with no separate horizontal canopy panels. Sparse-leaf trees (Willow) keep four elongated 1.2 × 0.6 m flat platforms. Every tree uses this layered scheme: within 20 m of the clearing bars are 1/2-foot fine strips with collision platforms per layer cell; farther trees use one coarse 6-foot vertical bar per cell at lower density as a visual LOD, so no blob-crown fallback remains.
2. Passability no longer depends on the sun. Layer tops are one-way platforms: solid to stand on from above, passable upward from below. Vertical bars are passable in all directions and only block sight (occlusion geometry; no movement collision). Sunlight only classifies bar faces into lit/shadow shade.
3. Rendering: per-tree lit/shadow face meshes (two-tone), an expanded dark unlit outline hull (`cull_mode: Front`) and optional edge lines. Autumn palettes are yellow; spring is a lighter green; winter trees render only plank edges (LineList, no surfaces or hull). Seasonal look is selected through `LUDIFEX_CANOPY_SEASON`, the `CanopySeason` resource or the console command `set season 1|2|3|4` (spring/summer/autumn/winter). Ground terrain material and grass material receive a seasonal tint from the same season resource.
4. Cross-tree overlap detection is intentionally omitted: every canopy is drawn as generated, so overlapping trees interpenetrate (planks and outlines simply overlap). No generation-order carving or global consistency is required; horizontal platforms remain one-way support and vertical boards remain non-colliding.
5. Sun is fixed today but modelled as a `CanopySun` resource; a `CanopyRuntime` timer re-checks the sun direction once every 10 game minutes (600 s), not per frame, and only rebuilds lit/shadow meshes when the direction changed. Passability/collision never changes with the sun.
6. Occlusion and hiding are physical: opaque planks block sight like walls, gaps at staggered angles make inside visibility angle-dependent, and panel omission/gaps keep the surface porous. No non-reciprocal one-way visibility is implemented. A showcase broadleaf tree sits inside the starting clearing.

## Why not

- Traditional leaf cards/blobs: cheap but decoration-only, low readability when same-coloured, and unable to carry jump/hide gameplay.
- Sun-dependent solidity: sunlight-driven collision flips with the sun and traps players; using sunlight only for colour keeps rules stable while preserving the visual cue.
- One-way visibility/rendering: conflicts with gaps that let outside viewers peek inside and complicates camera/multiplayer; physical opaque planks with staggered gaps already give angle-dependent hiding.
- Per-frame sun scans: unnecessary; a ten-minute check with unchanged-direction short-circuit is enough for a future moving sun.
- Carving later-generated trees against earlier pieces: adds a global ordering rule without helping gameplay; direct drawing lets canopies interpenetrate and keeps generation purely local.

## Consequences

- `ludifex-bevy`: `CanopyPlatform` (one-way top support, no `solid_top`) and `CanopyBoard` (occluder data only, ignored by `resolve`). Tests cover one-way landing and all-direction passing of vertical boards.
- `ludifex-app`: `canopy.rs` owns layered voxel silhouette generation, panelization, mesh/edges construction, seasonal palettes/materials, periodic sun colour refresh and tests; `setup_scene` builds layered plank shells for every tree (detailed near the clearing, single-plank LOD farther out) and adds a handful of grass clumps around the protagonist. Ground and grass materials follow the season tint.
- Gate green: app 33 tests, bevy plugin 35 tests. Showcase startup smoke run exits clean.
- The authored canopy composition is random per tree (seed from position + world seed, deterministic) with no ground-reachability guarantee yet; camera-occlusion avoidance and line-of-sight AI remain future work.
