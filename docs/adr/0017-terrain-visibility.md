# 0017 — Terrain visibility: full-map chunk visibility, double-sided sheet, fog range

> **Languages:** English (primary) · [中文](0017-terrain-visibility.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

After the winding fix (ADR-0016), half-transparent terrain triangles and fully transparent far mountains were still reported. Winding is now correct and tested, so two remaining mechanisms were responsible: `ChunkVisibility` defaulted to `radius_chunks = 2` / `max_distance = 128` (only a 5×5 chunk neighbourhood around the camera stayed visible; the rest of the 8×8 heightfield map — i.e. far mountains — had `Visibility::Hidden`), and `DistanceFog` 64..160 faded the remaining far terrain into sky colour. Terrain also used the default back-face culling on a single-sided heightfield sheet.

## Decision

1. **Cover the whole showcase map**: the app sets `ChunkVisibility { radius_chunks: 16, max_distance: 1024.0 }` in `setup_scene`, so every heightmap chunk is visible (64 chunks total) and far mountains never disappear into sky.
2. **Disable GPU occlusion culling for the app**: `.with_gpu_occlusion_culling(false)` — unnecessary for this 64-chunk map and avoids occlusion/prepass interactions with the off-screen `ViewportNode` render target.
3. **Double-sided terrain sheet**: the heightmap material sets `cull_mode: None`; even steep/edge-on heightfield triangles cannot be back-face culled into transparent holes. Winding remains fixed and tested (`terrain_mesh_triangles_all_face_upward`).
4. **Lighter fog**: `DistanceFog` / `LudifexRenderSettings` defaults become `80..320` (was `64..160`), keeping atmospheric haze without fading the far ridge into the sky.
5. **Tests**: no new pure test beyond the winding test already in `ludifex-world` heightmap 6; `nu scripts/gate.nu` green (app 10, console 8, plugin 27, heightmap 6).

## Consequences

- Terrain is no longer culled by chunk distance and shows both faces, so the remaining visible half-triangle/far-mountain transparency disappears even if a triangle winding edge case slips through.
- Full-map visibility is appropriate for the 128×128 dev map; larger worlds should configure `ChunkVisibility` together with streaming LOD.
- Fog now starts later and ends farther; console `fog <start> <end>` still overrides.
