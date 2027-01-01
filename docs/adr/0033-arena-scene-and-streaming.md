# 0033 — Debug arena scene, scene selection and scene-local world storage

Status: Accepted 2027-01-01 (arena, staged subspace loading and terrain streaming landed; vegetation streaming pending)

## Context

Action work needs a fast, isolated place to test attack timing and target feedback without the dev camp's 1739 trees, canopy layouts, 30 GLB characters and terrain. The app currently has a single hardcoded `setup_scene` world; scene selection only exists as mode/season environment variables. Startup is CPU-bound in `setup_scene` (debug measurement on this machine: full world ~986 ms, arena ~3.7 ms), not in GPU terrain rendering. The dev heightmap is a 128x128 square whose 8x8 chunks are all meshed at startup; vegetation is generated for every scatter instance before anything is shown, with LOD rings only reducing geometry, not generation.

## Decision

1. **Arena scene**: `LUDIFEX_SCENE=arena` selects a minimal sparring scene: flat 64 m heightmap (no scatter), a simple wooden plank floor, the protagonist and one algorithm-generated wooden mannequin target. Other values/default select the full dev world. The arena skips canopy layout/mesh generation and the animal/deer GLB set.
2. **Target hitstun feedback**: `TrainingTarget` tracks a short hitstun timer; when the player's action (`FlyingKick`/`SpinKick`) is active within `TRAINING_TARGET_HIT_RANGE`, the target is knocked back along the away vector, leans back, shakes and squashes, then restores its rest pose. This is the first concrete action-feedback consumer.
3. **Scene boundary**: scene-local world/state must not write into the main world's journal or okm namespaces. The runtime first slice keeps the main world's `World`/obstacles/characters/collisions in an in-memory backup, hides its scene objects by layer, and loads the arena subspace on top of the shared presentation shell; exiting restores the backup and unhides layers. Console commands are `subspace enter|arena` and `subspace exit|world`. A full `SceneId` + scene-scoped persistent storage (dedicated okm namespace or scene file) remains the next storage step.
4. **Staged loading order**: terrain → player → vegetation → characters. `drive_subspace` runs these four layers over `SUBSPACE_STAGE_TIME` each with a full-screen loading overlay, progress bar and stage label; the arena spawns its floor in terrain, moves the player in player, (no vegetation), and spawns the target mannequin last in characters. On exit the same four layers restore terrain, player, vegetation and characters in that order. Characters load last so hidden actors are never revealed by an earlier load stage or dropped before the ground/cover exists.
5. **Terrain streaming**: `TerrainStreaming` (load radius / keep radius hysteresis) limits heightmap chunk mesh generation around the player chunk; world uses 90/120 m, arena/subspace 64/80 m. Chunks outside `keep_radius` despawn, new chunks outside `load_radius` are skipped. Vegetation/canopy and character streaming, and the 100 m hexagon map layout, remain pending.

## Why not

- *Keep debugging attacks in the full camp*: every iteration pays for canopy/vegetation/GLB startup and noise from unrelated geometry.
- *Put every scene into the main world's okm namespaces*: a subspace map load would pollute the main journal/checkpoints and make scene unload/reload ambiguous.
- *Only reduce canopy LOD distances*: LOD already lowers triangle counts at 48/90 m but still generates every tree at startup; it does not reduce startup work or memory enough for large maps.

## Consequences

- `LUDIFEX_SCENE=arena` is the fast action-debug entry; `TrainingTarget` and `drive_training_target` live in the app.
- The arena relies on the same camera/UI/input/viewport plumbing; only world content is minimal.
- Subspace scene switching, progress UI and chunked heightmap/vegetation streaming remain to be implemented; until then switching scenes requires a restart and the whole dev heightmap is meshed at startup.
