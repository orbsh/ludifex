# Red Deer Stag

- Source: Grab3D, "Red Deer Stag (Rigged)" — <https://grab3d.com/models/animals/red-deer-stag>
- License: CC0 1.0 Universal.
- Original rigged GLB: 300,000 triangles / 208,774 vertices / 48-joint `purebind_armature` skin / 5 clips (`idle`, `jump`, `look-around`, `run`, `walk`) / three 4K JPEG textures; dimensions 1.11 × 2.13 × 2.30 m.
- Same weld+smooth decimation pipeline as the hero mannequin: merge position-duplicate vertices (208,774 → 149,894), clear custom split normals, shade smooth, Blender Decimate collapse with triangulate (no symmetry).
  - `red-deer-stag-high.glb`: ratio 0.09 → 27,000 triangles / 13,394 vertices (3.66 MB), 0 unweighted vertices, skin and all 5 clips preserved.
  - `red-deer-stag-light.glb`: ratio 0.009 → 2,700 triangles / 1,244 vertices (2.26 MB), same checks.
- Used by: `crates/ludifex-app/src/main.rs` (`assets/red-deer-stag/...`), static-spawned via `mannequin::spawn_static_scene` (rest pose, idle).
