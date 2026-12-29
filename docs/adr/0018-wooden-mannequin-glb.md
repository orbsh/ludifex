# 0018 — Wooden mannequin characters from a CC0 rigged glTF asset

> **Languages:** English (primary) · [中文](0018-wooden-mannequin-glb.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

ADR-0016 replaced primitives with a procedural low-poly character generator. That model did not match the requested reference (`~/Downloads/man.webp`, a jointed pale-wood artist's mannequin): its proportions were blocky, its procedural wood grain was too loud, and its joints were separate static meshes rather than a real articulated skeleton. The user asked for a ready-made asset instead.

## Decision

1. **Use a rigged CC0 glTF asset**: Grab3D "Wooden Mannequin (Rigged)" (`https://grab3d.com/models/characters/stylized-mannequin`, CC0 1.0, no attribution), stored at `assets/wooden-mannequin/stylized-mannequin-rigged.glb` with a source/license note beside it. It is a 1.80 m pale-ash mannequin with walnut ball joints, brass pins, subtle wood grain, 24-joint skeleton and looping `run`/`walk` clips.
2. **Load it through Bevy's glTF pipeline**: app features add `bevy_gltf`, `bevy_scene`, `bevy_animation`, `gltf_animation`, `jpeg` and `reflect_auto_register`; `AssetPlugin.file_path` points at the repository `assets/` directory (Bevy otherwise resolves relative to the executable directory during development). `MannequinAssets` loads `Scene0` and `Animation1` (`walk`), builds one shared `AnimationGraph` per app, and `spawn_mannequin` parents `WorldAssetRoot` under each `CharacterActor` with a π Y rotation so the mannequin faces the character's -Z forward.
3. **Drive the skeleton from movement**: `start_mannequin_animations` starts the looping walk clip and tags the glTF `AnimationPlayer` with its actor id; `drive_mannequin_animations` sets playback speed from root displacement per second (`0.15` slow shuffle at rest up to `1.30` while walking). This gives real articulated motion without hand-written joint code.
4. **Remove procedural character meshes**: `lowpoly.rs` keeps only plants; the old `character_*` generators and their tests are deleted.
5. **Gate**: `nu scripts/gate.nu` green (app 10 tests, including the retained plant/lowpoly tests; world heightmap 7, console 8, plugin 27).

## Consequences

- Characters look like a real jointed wooden artist's mannequin with subtle grain and articulated walk animation; visual check confirmed the model loads, faces forward, is grounded and animates.
- The app now depends on glTF/JPEG/animation Bevy features and an on-disk asset folder; builds grow slightly and the binary requires `assets/` next to the compile-time repository (dev app; packaging later should embed or install assets).
- Character appearance is content: swapping the mannequin for another rigged glTF only requires replacing the file and updating the animation index/rotation constants.
