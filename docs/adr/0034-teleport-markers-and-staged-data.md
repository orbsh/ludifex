# 0034 — Teleport markers, character model tiers and staged building user data

Status: Accepted 2027-01-01 (requirements recorded first; first implementation slice landed: character tiers, markers/teleport animation + loading wait, staged building input schema; god airdrop and build-editor plan wiring pending)

## Context

Three gameplay/data requirements are recorded before implementation: camp character model tiers, a marked-position teleport with a loading-aware visual channel, and persistent building user input data organized by build stage.

## Decision

1. **Character model tiers (camp)**:
   - Default playable character uses the 2.7k hero model (`wooden-mannequin/stylized-mannequin-rigged-light.glb`, `HeroLightMannequin`, 2,674 triangles). The 26.8k/27k original (`wooden-mannequin/stylized-mannequin-rigged.glb`, `MannequinGlb`) is kept and never deleted; it is shown as the "original" comparison character.
   - Add a 1k tier (`wooden-mannequin/stylized-mannequin-rigged-1k.glb`, `Hero1kMannequin`, target ~1,000 triangles) as a third comparison character.
   - Characters are placed back in the camp clearing: the default 2.7k protagonist at the camp spawn, the 27k original and 1k comparison nearby inside the camp (not scattered outside the fence). Existing deer/animal characters stay as before. (Implemented: `Hero1kMannequin` + `stylized-mannequin-rigged-1k.glb` 1,002 tris; protagonist default 2.7k; 27k original and 1k comparison spawned in camp; arena protagonist also 2.7k.)
2. **Position markers and teleport**:
   - Console commands: `mark [name]` records the player's current ground position, `mark list` lists markers, `mark remove <id>` removes one, `teleport <id|name>` / `tp <id|name>` teleports to it. Markers are persisted in scene-local user data with the scene snapshot.
   - In-game teleport visual sequence (exit): a light ring appears under the character's feet; a duplicate ring rises from feet to head; a cylindrical light curtain surrounds the character; the cylinder narrows until it becomes a single vertical line, then disappears.
   - Arrival animation is the exact reverse: vertical line appears, cylinder widens around the destination, a ring descends from head to feet, and the base ring disappears.
   - If the destination chunk is not loaded, the destination chunk (plus a small neighbourhood) must be loaded first through the streaming focus while the teleport channel is in progress; there is no separate UI progress bar — the teleport animation is the channel. Once terrain is ready the player moves and the reversed arrival animation plays.
   - Scene loading (startup, arena/subspace load) has no teleport animation. God mode has a separate airdrop-from-above entry (recorded; implementation separate from marker teleport, pending). (Implemented: `mark|marker|markers`, `teleport|tp`; markers persisted in `SceneSnapshot.markers`; `TeleportState` Exit → Loading (terrain focus/wait) → Arrive with ring/rising ring/cylindrical curtain meshes; protagonist hidden during Loading; teleport VFX not persisted.)
3. **Staged building user data**:
   - Building persistence stores the user's inputs at every build stage, not final node geometry/DAG. Each stage's input is kept so loading can rebuild mesh/colliders deterministically.
   - Wall example stages:
     1. Curve: control points with position and tangent/handle (curve info already carries position, angle/direction, length/size), plus whether the curve is closed.
     2. Frame: thickness and height.
     3. Decoration: decoration input list (not implemented yet; stored as an empty list until decorations exist).
     4. Fill progress: how much material has been filled (progress amount/fraction).
   - Earlier simple building parameters (`BuildingPlacement`: position/yaw/width/depth/height) remain the current streamed cabin record; `StagedBuildingInputs` (`CurvePointInput` curve/handles + closed, thickness/height, `DecorationInput` list, `fill_progress`) is now carried by `BuildingPlacement` and persisted. `building add` fills a closed rectangular curve plus thickness/height and full fill progress; the wall/house build editor is not wired to commit plans into this record yet, decorations are an empty placeholder list, and fill progress is stored but not yet used for geometry.

## Consequences

- Default character rendering uses the 2.7k tier; 27k and 1k remain in camp for side-by-side comparison.
- Marker teleport reuses `StreamingFocus` and waits for `StreamedTerrainChunk`; teleport VFX is transient and not saved.
- Building records become user-input records per stage; derived meshes, parts and colliders are rebuilt on load and not persisted.
