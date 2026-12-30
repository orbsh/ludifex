# 0009 — Mesh heightfield terrain, object-scoped tools and the roaming default camera

> **Languages:** English (primary) · [中文](0009-mesh-terrain-sculpt-and-roaming-camera.zh-CN.md)

**Status:** Accepted (2026-12-28), amended 2026-12-30 (drag sculpt with a falloff stage, ADR-0023).
**Date:** 2026-12-28

## Context

The voxel terrain prototype rendered terrain as large cubes, which contradicted the terrain representation recorded in the design wiki (heightfield contours, static meshes for cliffs, brushes rather than voxel-by-voxel terrain). The window app also started in a free-flying god camera and had no rich default development map.

The modelling principle requested alongside this change: **different object types expose different tool sets**; a tool never crosses object types. Terrain is edited with sculpt brushes, voxel chunks with dig/place, vegetation with scatter/paint, structures with their assembly tools.

## Decision

1. **Terrain is a mesh heightfield, not voxel cubes.** `ludifex-world::HeightMap` stores a shared grid (default `128×128` cells at `1.0` unit, split into `8×8` chunks of `16` units) so neighbouring chunk meshes share boundary heights and meet without cracks. `HeightMap::chunk_mesh` emits grid triangles plus one water quad per river cell; `to_bevy_mesh_terrain` gives them normals and per-vertex vertex colours. Voxel chunks remain for block structures and dig/place tests; they are not the terrain representation of the default map.
2. **Terrain editing is sculpt-only.** `SculptMode { Raise, Lower, Smooth, Flatten }` and `Command::SculptTerrain { center, radius, strength, mode }` journal brush edits, bump `HeightMap::version`, mark touched chunks dirty and let the bevy streaming/collider systems rebuild their grid meshes. `LudifexTool::Sculpt` is the gameplay tool variant; `SetVoxel` stays scoped to voxel chunks. The bevy input map selects brush modes with keys 1–4. The sculpt interaction is a drag: the surface and its neighbourhood follow continuously as the pointer moves, and it is multi-staged with one stage setting the influence falloff range (ADR-0023); `Command::SculptTerrain` remains the single-point brush primitive underneath the stroke.
3. **Default showcase development map.** `HeightMap::dev(seed)` builds rolling hills and mountain masses, then derives:
   - **Rivers** by D8 flow accumulation on the heightfield (steepest downhill receiver, accumulated upstream area, threshold channel) and carving channel cells; water level per river cell sits below its banks. River paths follow elevation contours/gradients.
   - **Moisture** by multi-source BFS distance to river cells (`1 - distance / 26`).
   - **Sunlight** from slope normals and a heightfield ray-march toward the sun direction (hillshade).
   - **Vegetation** with a deterministic jittered-grid scatter keyed by `(seed, cell)` hashes: no vegetation in river cells, no steep slopes; types follow rules — wet banks get Reed/Willow/Broadleaf, moist sunny cells Broadleaf/Flower/GrassTuft, moist shaded Fern, drier sunny slopes Conifer/GrassTuft. Ground colour is grass/meadow/moss only; no sand or rock pigments.
4. **Roaming is the default camera.** `LudifexCamera { mode: CameraMode::Roam, eye_height: 1.7 }`; `drive_player` walks horizontally on the heightfield surface in Roam mode (clamped to the map extent, `y = height + eye_height`) and keeps the free 3D movement in `Fly` mode (toggle key F in the app). The mode and eye height are resources, not hard-coded.

## Consequences

- The default map is bounded (`128×128` units) for focused development; streaming an unbounded heightfield is a later step. Heightfields cannot express overhangs/caves; those remain static meshes (per the wiki).
- Existing voxel chunk streaming, pick and collider tests stay valid as the structure path; a heightfield chunk and a voxel chunk are different object types with disjoint tool sets.
- The tool-set principle is recorded in the design wiki under 「建造系统：结构件与笔刷」; camera-default and dev-map rules are recorded under 「世界参数与角色形态」.
