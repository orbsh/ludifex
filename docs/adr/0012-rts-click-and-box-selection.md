# 0012 — RTS mouse click selection and screen-space box selection

> **Languages:** English (primary) · [中文](0012-rts-click-and-box-selection.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

ADR-0011 landed character models, RPG/RTS control modes and selection state, but selection was only reachable through console commands. RTS control needs click picking and drag box selection with a visible free pointer.

## Decision

1. **RTS-only pointer selection** (`LudifexSelectionPlugin` in `crates/ludifex-app/src/selection.rs`). Active only when `ControlMode::Rts` and `LudifexInputCapture` is false (help/console own input otherwise). In RPG selection stays fixed to the protagonist; left click remains the terrain sculpt tool.
2. **Click pick**: `Camera::viewport_to_world` builds a cursor ray; each character is a torso sphere (root + `0.95 * Y`, radius `0.78`); `pick_character` returns the nearest front-facing hit. Clicking empty ground without Shift clears the selection; Shift toggles a character.
3. **Box select**: left press records the viewport start, drag beyond a 6 px threshold draws a UI rectangle (`SelectionBoxUi`, absolute Node with translucent fill and border, `GlobalZIndex(60)`), release projects every character torso with `Camera::world_to_viewport` and selects those whose screen point lies inside the rectangle (Shift adds). Bevy UI coordinates, `Window::cursor_position`, and camera viewport conversion all use the top-left origin, so one rectangle serves projection filtering and drawing.
4. **Mode defaults**: `mode rts` now sets `viewport_lock = false` and `view_lock = true` so the camera stays stable while dragging boxes; both remain configurable with `camera viewport_lock|view_lock` and `camera lock yaw|pitch`.
5. **Input routing**: in RTS the cursor is released and visible (`sync_cursor`), `apply_sculpt_picking` disables left-button terrain sculpting (right-button lower and console `sculpt` still work), and selection updates `LudifexConsole.selected_characters` + bumps revision so selection rings and the help header refresh.

## Consequences

- Box/click selection uses torso screen projection / ray-sphere, not mesh-accurate picking; occlusion behind terrain is not depth-tested yet (visible-character picking is the common case; add depth test/occluder check later).
- Selection remains per-viewport, in console state, not a world mutation (consistent with ADR-0010/0011).
- Tests: app `ray_pick_prefers_the_nearest_torso_and_misses_empty_space`; existing console/selection command tests; gate green.
