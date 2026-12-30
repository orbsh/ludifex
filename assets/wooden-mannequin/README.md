# Wooden mannequin character asset

- File: `stylized-mannequin-rigged.glb`
- Source: Grab3D, "Wooden Mannequin (Rigged)" — <https://grab3d.com/models/characters/stylized-mannequin>
- License: CC0 1.0 Universal (public domain dedication, no attribution required)
- Contents: 1.80 m pale ash wooden artist's mannequin with walnut ball joints, small brass pins, subtle wood grain, a 24-joint skeleton, and looping `run` (index 0) and `walk` (index 1) animations.
- Decimated with Blender's collapse modifier at ratio 0.10 (triangulated): 267,568 → 26,756 triangles, 146,732 → 23,486 vertices, 11.64 MB → 2.13 MB; UVs, textures, 24-joint skin weights and both clips preserved. Visual front-render diff vs original: mean 0.77/255, 0.78% pixels above 20/255.
- Also `stylized-mannequin-rigged-light.glb`: another 10x collapse decimation (2,675 triangles, 3,531 vertices, 1.00 MB) for side-by-side comparison; same skeleton, textures, clips and 0 unweighted vertices. Front-render diff vs original: mean 3.23/255, 5.16% pixels above 20/255.
- Used by: `crates/ludifex-app/src/mannequin.rs` (`ASSET_PATH`, `LIGHT_ASSET_PATH`), loaded with Bevy's glTF loader (`gltf_animation` + `jpeg` + `reflect_auto_register` features).
