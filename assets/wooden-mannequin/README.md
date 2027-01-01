# Wooden mannequin character asset

- File: `stylized-mannequin-rigged.glb`
- Source: Grab3D, "Wooden Mannequin (Rigged)" — <https://grab3d.com/models/characters/stylized-mannequin>
- License: CC0 1.0 Universal (public domain dedication, no attribution required)
- Contents: 1.80 m pale ash wooden artist's mannequin with walnut ball joints, small brass pins, subtle wood grain, a 24-joint skeleton, and looping `run` (index 0) and `walk` (index 1) animations.
- Decimation recipe (fixes cracks and shading seams): import original, merge UV-seam duplicate vertices by distance (146,732 → 133,786 vertices; per-loop UVs kept), clear custom split normals, shade smooth, then Blender Decimate collapse with triangulate and X symmetry. Full version ratio 0.10: 267,568 → 26,756 triangles, 13,380 unique vertices (18,410 after glTF UV/normal splits), 1.92 MB. Front-render diff vs original: mean 0.69/255, 0.60% pixels above 20/255. Weld components: 1; duplicate-position normal disagreement >15°: 0% (previous un-welded decimation had 11.2%).
- Also `stylized-mannequin-rigged-light.glb`: ratio 0.01 from the same welded source: 2,674 triangles, 1,339 unique vertices (3,135 glTF split), 0.98 MB; weld components 1; duplicate normal disagreement >15°: 0%; front-render diff vs original mean 1.77/255, 2.65% pixels above 20/255.
- Also `stylized-mannequin-rigged-1k.glb`: decimated from the light tier with Blender collapse ratio 0.375: 1,002 triangles, 1,688 glTF vertices, 879 KB; preserves 24-joint skin, `run`/`walk` clips, UVs and textures. Used as the 1k comparison tier (`ONEK_ASSET_PATH` / `Hero1kMannequin`).
- Both preserve 24-joint skin weights (0 unweighted vertices), `run`/`walk` clips, UVs, three JPEG textures and material.
- Used by: `crates/ludifex-app/src/mannequin.rs` (`ASSET_PATH`, `LIGHT_ASSET_PATH`, `ONEK_ASSET_PATH`), loaded with Bevy's glTF loader (`gltf_animation` + `jpeg` + `reflect_auto_register` features).
