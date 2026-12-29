# 0016 — Terrain winding fix and procedural low-poly models

> **Languages:** English (primary) · [中文](0016-terrain-normals-and-lowpoly-models.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

Two rendering problems: many terrain triangles rendered transparent and normals looked wrong; and vegetation/characters were built from regular primitives (spheres, cones, cylinders) instead of the intended low-poly style.

## Decision

1. **Terrain winding fix** (`crates/ludifex-world/src/heightmap.rs`): in `chunk_mesh` the second triangle of every grid cell was `[p1, p2, p3]` and the second water triangle `[base+1, base+2, base+3]`; with the vertex layout `p0=(i,j), p1=(i+1,j), p2=(i+1,j+1), p3=(i,j+1)` those triangles had negative Y cross products (facing down), so backface culling made half of each terrain/water quad vanish and the averaged normals cancelled/flipped. Changed to `[p1, p3, p2]` and `[base+1, base+3, base+2]` (all face +Y). Regression test `terrain_mesh_triangles_all_face_upward` checks every terrain/water triangle has positive Y face normal (heightmap tests 6).
2. **Procedural low-poly generator** (`crates/ludifex-app/src/lowpoly.rs`): `FlatMesh` emits flat-shaded triangles (duplicated vertices, one face normal each) and orients every face by an outward hint so winding is never wrong. Deterministic `splitmix64` hash provides per-vertex/per-lobe jitter (no RNG dependency).
   - **Parameterized plant model**: `TreeParams` (trunk sides/height/radii/bend/rings, crown shape `Blobs | DroopingBlobs | Tiered`, crown centre/spread/lobes/lobe radius/y scale, conifer radius/height/tiers) and `LimbParams` (seed, sides, height, radii, bulge, bend, rings, centered, jitter). Each `VegetationKind` gets two deterministic seed variants (`plant_variants`).
   - **Simplified current plants**: trees = irregular tapered bent trunk (`limb_flat`, 5–6 sides, jittered rings, root flare, flat caps) + crown mesh (broadleaf/willow = clusters of deformed jittered icosahedron lobes; conifer = stacked irregular jittered low-poly tiers with apex offsets and underside caps). Understory: reeds = 5 bent 3-sided stalks + elongated seed heads + blades; fern = 7 arched double-sided fronds; flower = 3-sided stem + 6 double-sided petals + centre blob; grass tuft = 8 irregular bent blades. No regular sphere/cone/cylinder final shapes.
   - **All low-poly models follow the same mode**: character body/arms (limb generator), head (jittered icosahedron), hat (jittered 5-sided cone tier) now use the same generator; selection disk stays a simple indicator.
3. **App wiring** (`main.rs`): vegetation assets grouped per kind/variant with crown material per kind, shared bark/stem trunk materials; instances pick a variant by position/rotation hash, stand on the ground (`y + 0.02`) with uniform instance scale and no primitive y-offset/height-scale hacks. Characters build their generated parts per spawn seed.
4. **Tests**: `ludifex-world` heightmap 6 (new upward-face winding test); `ludifex-app` 10 (new `plant_variants_are_nonempty_flat_shaded_meshes`, `flat_mesh_orients_faces_by_hint_and_parameters_change_shape`); bevy console 8, plugin 27; gate green.

## Low-poly style algorithms (reference answer)

- **Core look**: flat shading (per-face normals, vertex duplication), coarse triangle counts (5–8 sides), deterministic vertex jitter, palette variation; avoid perfectly regular primitive silhouettes.
- **Trunks/branches**: tapered generalized cylinders along a bent centreline with low radial sides and per-ring jitter; recursive branching via L-systems, space colonization, or stochastic branch tables; parameter-driven taper/bend/ring profile.
- **Canopies**: clusters of noise-displaced low-res icosahedra/blobs (merge/deform/decimate), or tiered jittered cones; for rocks use convex hulls / Voronoi shards; for terrain/rocks dual contouring or marching-cubes decimation with flat shading.
- **Foliage cards/blades**: crossed double-sided triangles/quads with curved segmented blades; textures optional, shapes can stay geometry-only.
- **Low-poly post style**: quantization/limited palette, hard-normal flat shading, optional decimate/planar dissolve in a DCC, face colour jitter.
