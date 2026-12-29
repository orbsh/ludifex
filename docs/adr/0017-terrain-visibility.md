# 0017 — Terrain visibility and triangle tiling: full-map chunk visibility, paired diagonals, fog range

> **Languages:** English (primary) · [中文](0017-terrain-visibility.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

After the winding fix (ADR-0016), the ground still had a regular half-triangle hole pattern and far mountains were transparent. Two independent defects were responsible.

1. **Non-complementary triangle pairs**: each grid cell emitted `[p0, p2, p1]` (diagonal `p0–p2`) and `[p1, p3, p2]` (diagonal `p1–p3`). The two triangles used different diagonals, so they overlapped on one quadrant and left another quadrant uncovered — a 25% sky-coloured gap per cell, repeated across the map (same bug in river water quads). The winding test only checked face normal direction, not cell coverage.
2. **Default chunk visibility and fog**: `ChunkVisibility` defaulted to `radius_chunks = 2` / `max_distance = 128` (only a 5×5 neighbourhood around the camera stayed visible; the rest of the 8×8 heightfield map, i.e. far mountains, had `Visibility::Hidden`), and `DistanceFog` 64..160 faded remaining far terrain into sky colour. The app also ran GPU occlusion culling though it has only 64 chunks and an off-screen `ViewportNode` render target.

## Decision

1. **Tile each cell with one diagonal**: terrain emits `[p0, p2, p1]` and `[p0, p3, p2]` (shared diagonal `p0–p2`); water emits `[base, base + 2, base + 1]` and `[base, base + 3, base + 2]`. Both triangles face +Y (validated by `terrain_mesh_triangles_all_face_upward`).
2. **Coverage regression test**: `terrain_and_water_triangle_pairs_tile_each_cell` asserts every triangle pair shares an edge whose endpoints differ in both X and Z (a diagonal, not a grid side) and covers four unique corners.
3. **Cover the whole showcase map**: the app sets `ChunkVisibility { radius_chunks: 16, max_distance: 1024.0 }` in `setup_scene`, so every heightmap chunk (64) is visible.
4. **Disable GPU occlusion culling for the app**: `.with_gpu_occlusion_culling(false)` — unnecessary for 64 chunks and avoids occlusion/prepass interactions with the off-screen `ViewportNode`.
5. **Defensive double-sided terrain**: the heightmap material sets `cull_mode: None` and `double_sided: true`; even an edge-on/steep triangle cannot be back-face culled into a hole.
6. **Lighter fog**: `DistanceFog` / `LudifexRenderSettings` defaults become `80..320` (was `64..160`).
7. **Tests**: `nu scripts/gate.nu` green (heightmap 7, app 10, console 8, plugin 27).

## Consequences

- Every grid cell is covered once; the half-triangle sky holes in ground and mountains are gone, verified visually on the running app.
- Full-map visibility is appropriate for the 128×128 dev map; larger worlds should configure `ChunkVisibility` together with streaming LOD.
- Fog starts later and ends farther; console `fog <start> <end>` still overrides.
