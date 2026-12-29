# 0014 — Wheel zoom, free-viewport manipulation and compact crosshair HUD

> **Languages:** English (primary) · [中文](0014-zoom-free-viewport-and-hud-polish.zh-CN.md)

**Status:** Accepted (2026-12-29). The free-viewport panning in item 2 is superseded by ADR-0015 (movable/resizable/rotatable viewport frame); wheel zoom, right-drag look, crosshair and compact HUD remain.
**Date:** 2026-12-29

## Context

The app had no wheel zoom and no way to manipulate the view once `viewport_lock` was off (cursor stayed captured or only appeared for RTS selection). The lock HUD was a 176 px top-centre widget whose innermost eye represented view lock; the design now treats the locked view as aiming/shooting direction (muzzle direction, small crosshair) and wants the HUD much smaller and quieter in the top bar.

## Decision

1. **Wheel zoom** (`apply_zoom` / `read_mouse_wheel` in `ludifex-bevy`): `MouseWheel` line/pixel scroll changes `LudifexCamera.view_distance` by `0.9` per line, clamped to `0..24` (0 = first person); scroll up zooms in. `view_lock` forbids zoom (returns without change); UI capture blocks input. Logged/edited distance is still configurable by `camera distance <d>`.
2. **Free viewport manipulation when `viewport_lock = false`** (`read_keyboard_mouse`, `drive_player`, UI `FreeViewportBorder`, `sync_cursor`):
   - Cursor is released and visible whenever the viewport is unlocked (and in RTS), not only for RTS.
   - A thin frame appears inset by `FREE_VIEWPORT_INSET` (10 px) unless UI capture is active. Left-drag starting in the border band (`FREE_VIEWPORT_BORDER_BAND` 22 px around frame/window edges) pans the logical focus; middle-drag pans anywhere; pan is accumulated in `PlayerInput.pan_delta` and applied in `drive_player` along camera right/forward scaled by `0.02 * max(view_distance, 1)`.
   - Right-drag rotates the free view (mouse motion only accumulates while RMB is held in the unlocked viewport); `view_lock` still pins yaw/pitch, so rotation requires unlocking view lock. Wheel zoom works when `view_lock` is false.
   - RTS selection ignores left presses starting in the border band; sculpting/voxel picking with mouse buttons is disabled in the unlocked viewport and in RTS (console `sculpt` still edits terrain); locked viewport keeps LMB/RMB sculpt brushes.
3. **Character follows view rotation; crosshair aiming** (`sync_character_rig`): the protagonist root yaw follows the logical focus yaw (camera view rotation), so rotating the locked view turns the character; in locked viewport the camera forward is the character facing/muzzle direction and the innermost HUD glyph is a small crosshair reticle (four short arms, centre gap + dot) instead of an eye.
4. **Compact HUD** (`lock_hud.rs`): display 58 px (roughly one-third of 176 px), `top: 4px`, texture 128×128 rendered from the same 256-unit SDF space, ivory fill + subtle dark halo at 72% opacity. Layers keep visible gaps: crosshair extent 20, square half 42 (stroke 5.6), circle radius 64 (stroke 5.6), wings inner 78 / outer rows 116, 105, 94 (top longest → bottom shortest inverted trapezoid, slant-cut outer tips, three bars per side only). Each layer still appears only when its lock/flight state is active.
5. **Tests**: bevy console 9 (`wheel_zoom_respects_view_lock_and_clamps_distance`, `free_viewport_border_zone_matches_window_edges_not_centre`, plus lock rules), plugin 28 (`free_viewport_pan_moves_the_focus_along_camera_plane`), app 7 (`crosshair` SDF/spawn/layer tests, free viewport border visibility); gate green.

## Consequences

- Free-viewport pan/rotate/zoom are camera/focus operations, not a movable on-screen render rectangle; the border is the grab affordance around the view. A true transformable render-target viewport (resize/rotate the rendered rectangle) remains a separate future feature.
- Wheel zoom changes third-person distance rather than FOV; at distance 0 the camera is first person.
- Live-window gesture testing (border drag, cursor grab transitions, small HUD legibility) is not screenshot-verified in this environment; pure geometry/rule tests and app system tests cover the logic.
