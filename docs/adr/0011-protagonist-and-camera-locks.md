# 0011 — Protagonist model, RPG/RTS control modes and configurable camera locks

> **Languages:** English (primary) · [中文](0011-protagonist-and-camera-locks.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

The window app had no visible player model: the camera was the player. Control was a single fixed first-person/fly rig. The design wiki records two separate selections: RPG fixes one protagonist, RTS can select any number of any characters, and camera settings (character lock, view lock, first/third person) are configuration rather than hard-coded modes.

## Decision

1. **Visible protagonist and companions.** The app spawns four low-poly characters (`Hero` = protagonist id 0, plus `Mira`, `Bran`, `Tess`) from cylinder body/arms, sphere head and cone hat with per-character tunic/hat colours. `CharacterActor` marks each root; a `SelectionRing` child disk highlights selected characters. Characters are registered in `LudifexCharacters` (`CharacterInfo { id, name, protagonist }`).
2. **Logical player focus and follow camera are separate entities.** `LudifexPlayer` moves the logical focus (existing movement/terrain clamping and tests); the `Camera3d` entity (`FollowCamera`) is placed in `PostUpdate` before transform propagation at `focus - forward * view_distance`. `view_distance = 0` is first person (protagonist model hidden); `4.5` is the default third-person view; the character root sits on the terrain at its anchor.
3. **RPG/RTS control mode is configurable.** `LudifexCamera.control: ControlMode { Rpg, Rts }` (default `Rpg`) plus `LudifexConsole.selected_characters: Vec<u32>`:
   - `mode rpg`: fixes selection to the protagonist, turns `viewport_lock` on (command `mode rpg`; selection commands report the fixed protagonist).
   - `mode rts`: `viewport_lock` off by default, `select character <id>...` selects any subset (deduplicated, validated), `select all` selects every character, `select clear` clears; `inspect` lists the selection.
   Both are commands on the existing console interface and buttons in the Camera help tab.
4. **Viewport lock and view lock are configuration.** `LudifexCamera.viewport_lock` (default true): the protagonist anchor follows the logical camera focus, so movement moves the character with the viewport; false keeps characters in place while the logical focus/camera moves independently (RTS free camera). `LudifexCamera.view_lock` (default false): `drive_player` ignores mouse look and pins player yaw/pitch to `locked_yaw`/`locked_pitch`; `camera lock yaw|pitch <degrees>` configures the fixed angle, `camera distance <d>` sets first/third person. Camera tab exposes On/Off, angle and distance buttons; all are also console commands (`camera viewport_lock`, `camera view_lock`, `camera lock yaw|pitch`, `camera distance`).
5. **Third-person camera placement.** The camera entity is positioned at `focus - forward * view_distance` with the same rotation as the logical focus, so mouse look orbits around the protagonist without teleporting the model; the protagonist model rotates by yaw only (not pitch).

## Consequences

- Selection is currently command/mouse-independent: there is no click-pick in 3D yet; commands and selection rings are the bridge. Adding a raycast/click character picker and box selection is follow-up work.
- Movement always drives the logical focus; in RPG/viewport-lock the protagonist follows it, in RTS/free viewport the characters stay and a `focus`-selection command would move the camera to them in a later phase.
- `sync_character_rig` uses disjoint `Without<...>` filters to avoid Bevy B0001 query conflicts; tested in `crates/ludifex-app/src/main.rs` (`rig_locks_camera_to_protagonist_and_switches_to_free_viewport`). Console tests cover RPG/RTS selection and lock commands.
