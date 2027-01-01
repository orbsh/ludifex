# 0034 — Teleport markers, character model tiers and staged building user data

Status: Accepted 2027-01-01 (landed: character tiers, markers/teleport animation + loading wait, build-editor plans wired to staged building data; god airdrop and built teleport-array special building pending)

## Context

Three gameplay/data requirements are recorded before implementation: camp character model tiers, a marked-position teleport with a loading-aware visual channel, and persistent building user input data organized by build stage.

## Decision

1. **Character model tiers (camp)**:
   - Default playable character uses the 2.7k hero model (`wooden-mannequin/stylized-mannequin-rigged-light.glb`, `HeroLightMannequin`, 2,674 triangles). The 26.8k/27k original (`wooden-mannequin/stylized-mannequin-rigged.glb`, `MannequinGlb`) is kept and never deleted; it is shown as the "original" comparison character.
   - Add a 1k tier (`wooden-mannequin/stylized-mannequin-rigged-1k.glb`, `Hero1kMannequin`, target ~1,000 triangles) as a third comparison character.
   - Characters are placed back in the camp clearing: the default 2.7k protagonist at the camp spawn, the 27k original and 1k comparison nearby inside the camp (not scattered outside the fence). Existing deer/animal characters stay as before. (Implemented: `Hero1kMannequin` + `stylized-mannequin-rigged-1k.glb` 1,002 tris; protagonist default 2.7k; 27k original and 1k comparison spawned in camp; arena protagonist also 2.7k.)
2. **Position markers and teleport**:
   - Personal markers are scene-local user data: console commands `mark [name]` records the player's current ground position, `mark list` lists markers, `mark remove <id>` removes one, `teleport <id|name>` / `tp <id|name>` teleports to it; markers persist in the scene snapshot (`SceneSnapshot.markers`).
   - Separately, players may build **teleport arrays** (传送阵) — special buildings visible to all users. Personal markers and built teleport arrays are unrelated mechanisms; which one exists depends on the game mode/play (no coupling in data or availability). In god mode there is no such restriction. (Built teleport-array special building is recorded here; personal marker teleport is implemented, teleport-array building is pending.)
   - In-game teleport animation uses the character's own ring: same appearance and original color (current character selection ring color, radius 0.62 m). The exit sequence starts from the base ring at the feet; the copied ring rises from feet to head pulling out an open-top cylindrical light curtain (no cap); if the destination chunk must load, the cylinder stays waiting and its transparency/brightness breathes sinusoidally; once the destination terrain is ready the cylinder quickly shrinks into a thin vertical line and disappears.
   - Arrival animation is the reverse: vertical line → cylinder expands → ring descends from head to feet while the tube shortens → base ring disappears.
   - If the destination chunk is not loaded, the destination chunk (plus a small neighbourhood) loads through the streaming focus while the cylinder is in the waiting/breathing state; there is no separate UI progress bar — the teleport animation is the channel. Once terrain is ready the player moves and the reversed arrival animation plays.
   - Scene loading (startup, arena/subspace load) has no teleport animation. God mode has a separate airdrop-from-above entry (recorded; implementation pending). (Implemented: `mark|marker|markers`, `teleport|tp`; markers persisted; `TeleportState` Exit → Loading (terrain focus + breathing curtain) → Collapse (fast shrink to line) → Arrive; protagonist hidden during Loading/Collapse; teleport VFX not persisted; ring/curtain share `CHARACTER_RING_RGB` and `CHARACTER_RING_RADIUS` with the selection ring.)
3. **Staged building user data**:
   - Building persistence stores the user's inputs at every build stage, not final node geometry/DAG. Each stage's input is kept so loading can rebuild mesh/colliders deterministically.
   - Wall example stages:
     1. Curve: control points with position and tangent/handle (curve info already carries position, angle/direction, length/size), plus whether the curve is closed.
     2. Frame: thickness and height.
     3. Decoration: decoration input list (not implemented yet; stored as an empty list until decorations exist).
     4. Fill progress: how much material has been filled (progress amount/fraction).
   - `StagedBuildingInputs` carries `kind`, `stage`, wall `curve` (`CurvePointInput` point + handle) and `closed`, `thickness`, `height`, house `foundations` (`FoundationInput` shape/center/half/rotation/partition), `decorations` (empty placeholder until decorations exist) and `fill_progress`. `BuildingPlacement` (cabin-style streamed buildings, `kind = "cabin"`, `stage = 3`, `fill_progress = 1.0`) and build-editor plans persist this schema.
   - Build-editor plans (`WallPlan` Curve/Frame/Volume/Filled, `HousePlan` Outline/Frame/Hollow/Hollowed) export/import `StagedBuildingInputs` via `BuildPlan::staged_data` / `restore_staged`; `BuildState::staged_plans()` is saved into `SceneSnapshot.staged_plans` and restored at startup into `BuildState`, after which the existing build systems rebuild meshes and colliders from stage inputs. For a wall: stage 1 curve (point+handle+closed), stage 2 thickness/height, stage 3 decorations (empty placeholder), stage 4 fill progress (Filled sets 1.0, earlier stages 0.0). Empty drafts are not persisted. Fill progress is stored but not yet used to drive partial geometry, and decorations are not built yet.

## Consequences

- Default character rendering uses the 2.7k tier; 27k and 1k remain in camp for side-by-side comparison.
- Marker teleport reuses `StreamingFocus` and waits for `StreamedTerrainChunk`; teleport VFX is transient and not saved.
- Building records become user-input records per stage; derived meshes, parts and colliders are rebuilt on load and not persisted.
