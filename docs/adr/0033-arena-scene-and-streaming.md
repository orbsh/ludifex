# 0033 — Debug arena scene, scene selection and scene-local world storage

Status: Accepted 2027-01-01 (arena, staged subspace loading, terrain/vegetation/character streaming, 100 m hex map and scene-local persistent storage landed)

## Context

Action work needs a fast, isolated place to test attack timing and target feedback without the dev camp's 1739 trees, canopy layouts, 30 GLB characters and terrain. The app currently has a single hardcoded `setup_scene` world; scene selection only exists as mode/season environment variables. Startup is CPU-bound in `setup_scene` (debug measurement on this machine: full world ~986 ms, arena ~3.7 ms), not in GPU terrain rendering. The dev heightmap is a 128x128 square whose 8x8 chunks are all meshed at startup; vegetation is generated for every scatter instance before anything is shown, with LOD rings only reducing geometry, not generation.

## Decision

1. **Arena scene**: `LUDIFEX_SCENE=arena` selects a minimal sparring scene: flat 64 m heightmap (no scatter), a simple wooden plank floor, the protagonist and one algorithm-generated wooden mannequin target. Other values/default select the full dev world. The arena skips canopy layout/mesh generation and the animal/deer GLB set.
2. **Target hitstun feedback**: `TrainingTarget` tracks a short hitstun timer; when the player's action (`FlyingKick`/`SpinKick`) is active within `TRAINING_TARGET_HIT_RANGE`, the target is knocked back along the away vector, leans back, shakes and squashes, then restores its rest pose. This is the first concrete action-feedback consumer.
3. **Scene boundary**: scene-local world/state must not write into the main world's journal or okm namespaces. The runtime first slice keeps the main world's `World`/obstacles/characters/collisions in an in-memory backup, hides its scene objects by layer, and loads the arena subspace on top of the shared presentation shell; exiting restores the backup and unhides layers. Console commands are `subspace enter|arena` and `subspace exit|world`. A full `SceneId` + scene-scoped persistent storage (dedicated okm namespace or scene file) remains the next storage step.
4. **Generic layered loading order**: terrain → player → vegetation → characters. Loading is a generic layer pattern with no loading overlay, progress bar or animation: `drive_subspace` executes one layer per frame without an artificial delay; world content streaming processes vegetation chunks first and character chunks after them in the same pass. Characters load last so hidden actors are never revealed by an earlier load stage or dropped before the ground/cover exists. The arena spawns its floor in terrain, moves the player in player, has no vegetation, and spawns the target mannequin last in characters; exiting restores the same layers in order.
5. **Streaming**: `TerrainStreaming` (load/keep radius hysteresis) limits heightmap chunk meshes around the player chunk; world uses 90/120 m, arena/subspace 64/80 m. `WorldStreaming` applies the same load/keep pattern per content layer with 16 m cells: vegetation 64/80 m and characters 64/80 m. Vegetation chunks generate canopy layouts/trunks/grass visuals on demand; trees keep stable `TreeCollisions` indices, felling state survives unload/reload, and canopy boards/colliders are rebuilt per loaded chunk. Character chunks spawn entities and lazily load their GLB scene handles last; character collision cylinders are rebuilt from loaded chunks.
6. **100 m hexagon map**: `HeightMap::hex(seed)` builds a 112 m square grid (7x7 chunks of 16 m) whose playable footprint is a centred flat-top hexagon of circumradius 50 m (100 m diameter); `MapShape::Hex` clips terrain quads/river quads, chunk membership, vegetation scatter and player movement (`HeightMap::clamp_point`). The dev world uses this map; `HeightMap::dev` stays rectangular for tests/showcase compatibility.
7. **Scene-local persistent storage**: `SceneStorage` writes one postcard snapshot per `SceneId` under `$LUDIFEX_SCENE_STORE`, else `$XDG_DATA_HOME/ludifex/scenes/<scene>.scene` (fallback `~/.local/share/ludifex/scenes`). `world.scene` and `arena.scene` are completely separate files. Snapshots carry the scene heightmap, player pose/anchor and seed; world/arena startup loads its own snapshot before scatter/player spawn. Saving happens on subspace enter/exit, on app exit, and an autosave every 2 s so window close without graceful exit still persists. The snapshot currently covers terrain and player pose; per-scene world journal/voxel edits, felling state and subspace actors are not yet in the snapshot.

## Why not

- *Keep debugging attacks in the full camp*: every iteration pays for canopy/vegetation/GLB startup and noise from unrelated geometry.
- *Put every scene into the main world's okm namespaces*: a subspace map load would pollute the main journal/checkpoints and make scene unload/reload ambiguous.
- *Only reduce canopy LOD distances*: LOD already lowers triangle counts at 48/90 m but still generates every tree at startup; it does not reduce startup work or memory enough for large maps.

## Consequences

- `LUDIFEX_SCENE=arena` is the fast action-debug entry; `TrainingTarget` and `drive_training_target` live in the app.
- The arena relies on the same camera/UI/input/viewport plumbing; only world content is minimal.
- Subspace scene switching, progress UI and chunked heightmap/vegetation streaming remain to be implemented; until then switching scenes requires a restart and the whole dev heightmap is meshed at startup.
