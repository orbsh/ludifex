# 0033 — Debug arena scene, scene selection and scene-local world storage

Status: Accepted 2027-01-01 (arena landed; subspace loading and streaming pending)

## Context

Action work needs a fast, isolated place to test attack timing and target feedback without the dev camp's 1739 trees, canopy layouts, 30 GLB characters and terrain. The app currently has a single hardcoded `setup_scene` world; scene selection only exists as mode/season environment variables. Startup is CPU-bound in `setup_scene` (debug measurement on this machine: full world ~986 ms, arena ~3.7 ms), not in GPU terrain rendering. The dev heightmap is a 128x128 square whose 8x8 chunks are all meshed at startup; vegetation is generated for every scatter instance before anything is shown, with LOD rings only reducing geometry, not generation.

## Decision

1. **Arena scene**: `LUDIFEX_SCENE=arena` selects a minimal sparring scene: flat 64 m heightmap (no scatter), a simple wooden plank floor, the protagonist and one algorithm-generated wooden mannequin target. Other values/default select the full dev world. The arena skips canopy layout/mesh generation and the animal/deer GLB set.
2. **Target hitstun feedback**: `TrainingTarget` tracks a short hitstun timer; when the player's action (`FlyingKick`/`SpinKick`) is active within `TRAINING_TARGET_HIT_RANGE`, the target is knocked back along the away vector, leans back, shakes and squashes, then restores its rest pose. This is the first concrete action-feedback consumer.
3. **Scene boundary**: scene-local world/state must not write into the main world's journal or okm namespaces. A scene is addressed by a `SceneId`; its map/terrain/vegetation data is stored in scene-scoped storage (dedicated okm namespace or scene file) and loaded into its own world instance; entering a "subspace" scene suspends the main world and swaps active scene state behind a progress/loading presentation. The main world's data stays untouched until the scene is left.
4. **Streaming target**: first render the protagonist's 50–100 m neighbourhood. For a 100 m diameter hexagon (radius 50 m), divide the map into chunks (hex/axial cells or a square grid clipped to the hex) and generate terrain, vegetation layouts, canopy meshes and colliders on demand around the current focus; unload chunks behind the player, keep only visibility/LOD state for already generated chunks, and mutate only dirty chunks. Current `ChunkStreaming` covers voxel chunks only; heightmap/vegetation streaming is the next step.

## Why not

- *Keep debugging attacks in the full camp*: every iteration pays for canopy/vegetation/GLB startup and noise from unrelated geometry.
- *Put every scene into the main world's okm namespaces*: a subspace map load would pollute the main journal/checkpoints and make scene unload/reload ambiguous.
- *Only reduce canopy LOD distances*: LOD already lowers triangle counts at 48/90 m but still generates every tree at startup; it does not reduce startup work or memory enough for large maps.

## Consequences

- `LUDIFEX_SCENE=arena` is the fast action-debug entry; `TrainingTarget` and `drive_training_target` live in the app.
- The arena relies on the same camera/UI/input/viewport plumbing; only world content is minimal.
- Subspace scene switching, progress UI and chunked heightmap/vegetation streaming remain to be implemented; until then switching scenes requires a restart and the whole dev heightmap is meshed at startup.
