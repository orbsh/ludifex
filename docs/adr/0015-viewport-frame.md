# 0015 — Movable, scalable, rotatable render-to-texture viewport frame

> **Languages:** English (primary) · [中文](0015-viewport-frame.zh-CN.md)

**Status:** Accepted (2026-12-29). Supersedes the free-viewport panning part of ADR-0014.
**Date:** 2026-12-29

## Context

ADR-0014 mapped unlocked-viewport dragging to camera/focus panning. The intended interaction is different: the viewport itself is a rectangular frame that can be dragged, scaled and rotated on screen (not a camera pan). The 3D view must render inside that transformed rectangle.

## Decision

1. **Offscreen scene camera + UI viewport node**: the 3D `Camera3d` now renders to an `Image` render target (`Image::new_target_texture`, `RenderTarget::Image`, camera order `-1`) instead of the window. A `Camera2d` UI camera (`IsDefaultUiCamera`, order `1`, dark clear color) composites the window; `ViewportNode::new(scene_camera)` draws the scene texture inside a UI rectangle whose render target is resized automatically by Bevy's `update_viewport_render_target_size`.
2. **`ViewportFrame` resource** (`crates/ludifex-app/src/viewport_frame.rs`): logical screen rectangle `{ center, size, rotation }` (clockwise radians matching `UiTransform::rotation`). The frame node updates `Node` left/top/width/height and `UiTransform` rotation; four corner handle nodes (11 px, blue) and one top rotation knob (13 px, amber) are positioned in rotated frame space, with `GlobalZIndex(25)`; the frame border is drawn on the node itself.
3. **Locked vs unlocked**: when `viewport_lock` is true the frame is pinned to the full window, rotation 0, border/handles hidden and the cursor is captured as before. Unlocking shrinks it to a centred 80% rectangle (so its border is visible and grabbable) and releases/shows the cursor. Re-locking resets to fullscreen. UI capture (help/console) hides handles and border.
4. **Direct manipulation** (`frame_hit` + `drag_viewport_frame`):
   - left-drag on the border band (`BORDER_HIT = 12` px around the rotated edge) moves the frame (`center += cursor delta`), clamped inside the window;
   - left-drag on any corner (`CORNER_HIT = 16` px) scales the frame uniformly around its centre (min 240×160, max 4× start);
   - left-drag on the top knob (`ROTATE_HANDLE_OFFSET = 24` px, hit 15 px) rotates the frame around its centre.
   No camera/focus panning is performed by frame dragging.
5. **Input and selection mapping**: `screen_to_viewport_uv` inverse-rotates the cursor into frame space; `ray_from_screen` builds the scene-camera ray via `Camera::ndc_to_world`; `world_to_frame_screen` projects world points through `world_to_ndc` into window space through the rotated frame. RTS click picking and box selection (`selection.rs`) use these helpers, skip presses on border/handles and outside the frame; the selection rectangle remains a normal window-space UI box. Wheel zoom (blocked by `view_lock`) and right-drag camera look (only when `view_lock` is off) remain; unlocked viewport still disables mouse sculpt/voxel brushes (console `sculpt` works).
6. **Tests**: app 8 (`frame_hit_classifies_border_corners_knob_and_interior`, `rotated_frame_maps_cursor_and_handle_consistently`, plus prior HUD/rig/pick/frame tests); bevy console 8 (zoom/lock rules; border-pan test removed), plugin 27 (pan test removed); gate green.

## Consequences

- The 3D view truly lives inside a movable/scaled/rotated rectangle; the window background outside the frame is the UI camera's dark clear colour.
- `ViewportNode` renders the camera texture through UI transforms; camera picking raycasts and character projection are mapped through `ViewportFrame` rather than raw window coordinates.
- The test environment has no display, so actual window rendering of the rotated `ViewportNode`, cursor grab transitions and handle drag feel are not screenshot-verified; pure frame geometry/mapping tests and app unit tests cover the math and state transitions.
