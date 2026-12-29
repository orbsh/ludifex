# 0020 — Algorithm-generated wooden mannequin and model source findings

> **Languages:** English (primary) · [中文](0020-procedural-wooden-mannequin.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

The basic strategy is algorithm-generated models with precise low-poly control. The protagonist keeps the downloaded CC0 rigged wooden mannequin GLB during development (ADR-0018) as a comparison baseline. We now need the wooden artist's mannequin itself as an algorithm-generated model, plus a view on animals and on sampling high-poly meshes into quad-friendly low-poly meshes.

## Decision

1. **Add `crates/ludifex-app/src/wooden.rs`**: a symmetric low-poly wooden artist's mannequin of about 1.8 m built from the shared `FlatMesh`/`limb_flat`/`add_blob` primitives. Pale-ash wood body, dark-walnut ball joints, faceless egg head, 8-sided limbs split into 4 horizontal bands (32 quads / 64 triangles per long limb segment), zero jitter and fixed ring phase. **920 triangles** total (640 wood + 280 walnut joints), two material parts (wood, walnut).
2. **Keep the protagonist's GLB** unchanged and add one extra compare character, id 4 `Ash`, at `(65.6, 102.5)` with `CharacterModel::WoodenMannequin`; `CharacterSpawn` now carries `model: CharacterModel { MannequinGlb, Humanoid, WoodenMannequin }` so both mannequins stand side by side. Companions remain `Humanoid`.
3. **Gate**: `nu scripts/gate.nu` green (app 12 tests; `wooden` test checks symmetry, unit flat normals, ground contact, height 1.75–1.85 m and 900–1700 triangle budget).
4. **High-poly sampling / quad remeshing findings** (for future animals/props):
   - Curvature-aware triangle simplification exists: quadric error metric edge collapse (Garland & Heckbert 1997), feature/curvature-weighted variants. Tools: libigl `qslim`, Open3D `simplify_quadric_decimation`, pymeshlab/MeshLab quadric edge collapse, Blender Decimate, meshoptimizer (Rust crate `meshopt`) for LOD. These output triangles, not quads.
   - Quad-dominant output comes from field-aligned quad remeshing: Instant Meshes (Jakob et al. 2015, `wjakob/instant-meshes`), QuadriFlow (Huang et al. 2018, `hjwdzh/QuadriFlow`, in Blender as QuadriFlow Remesh), AutoRemesher (`huxingyi/autoremesher`); curvature-adaptive CVT coarsening: ACVD (`valette/ACVD`), CGAL isotropic remeshing. A curvature/feature pass (dihedral angle / curvature extrema) normally only marks features or sizes elements; the quad topology comes from the orientation field, not from directly sampling curvature maxima.
   - For rigid-part objects like the mannequin, direct parametric construction is preferred over sampling the 267k-triangle GLB: it keeps each limb a separate rigid part, gives exact quad-laid-out rings split into triangles, fixed proportions and a 920-triangle budget; remeshing the skinned GLB would not separate the joint segments or guarantee pure quads without cleanup.
5. **Animal asset/library findings**: no mature runtime procedural-animal library was found for Rust/Bevy; ready CC0 low-poly options are Quaternius (Animated Animals 12 species, Farm Animal Pack 7, LowPoly Bundle 250+, CC0, glTF/FBX/Blend), Kenney Cube Pets (CC0), and Poly Pizza listings. Web "animal generators" (e.g. mediageni Low Poly Animal Generator, lowpoly3d AI) are tools/services, not embeddable libraries. Our own parametric builder is the controlled route; ready CC0 assets are useful as references or temporary placeholders.

## Consequences

- The game has both mannequins visible for comparison: the detailed CC0 GLB protagonist and the 920-triangle procedural `Ash`. The procedural one matches the low-poly world style and costs two orders of magnitude less than the 267k-triangle GLB.
- `CharacterSpawn.model` makes model origin explicit and extensible for future animals/creature types.
- If animals are later sampled from high-poly meshes, use Instant Meshes/QuadriFlow/AutoRemesher offline and import the quad result; do not add those heavy C++ tools to the runtime crate.
