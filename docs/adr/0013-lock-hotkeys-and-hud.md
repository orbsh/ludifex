# 0013 — Unified F lock hotkeys, god/game rules and lock HUD

> **Languages:** English (primary) · [中文](0013-lock-hotkeys-and-hud.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

The locks were separate ad-hoc controls (F toggled roam/fly, view/viewport locks lived in the Camera tab/console). They need one key with modifier chords, rules that depend on god vs game modes, and a visible top-centre lock status glyph.

## Decision

1. **Single-key chords** (`handle_ui_keys`, `crates/ludifex-app/src/ui.rs`, ordered after `InputSystems` so `ButtonInput<KeyCode>` reflects held modifiers):
   - `F` — toggle view lock (camera yaw/pitch pinned).
   - `Alt+F` — toggle viewport lock (protagonist anchor follows logical focus).
   - `Ctrl+F` — toggle character lock (selection fixed to the protagonist).
   - `Ctrl+Shift+F` — toggle flight/ground (`CameraMode::{Fly, Roam}`).
   Outcomes (accepted or refused) are logged to the console output and bump `LudifexConsole.revision`.
2. **God vs game rules** (`toggle_lock`, `set_character_lock`, `set_flight_mode` in `ludifex-bevy`, used by both hotkeys and console):
   - `ControlMode::God` (`mode god` / "edit"/"free"): all four toggles always allowed; entering god mode sets `viewport_lock=false`, `view_lock=false`, `character_lock=false`, `mode=Fly`.
   - Game modes: RTS refuses character-lock toggles (stays free multi-select); RPG allows toggling character lock (unlocking lets selection commands select a free set; enabling snaps to protagonist). View/viewport locks toggle freely in all modes.
   - Flight/ground in game modes: switching to `Fly` requires every effective selected unit (or the locked protagonist when selection is empty) to have `CharacterInfo.can_fly`; switching back to ground is always allowed. Empty selection refuses. RTS uses the current multi-selection; RPG uses the locked protagonist/protagonist default. In this showcase `Hero` and `Tess` can fly; `Mira` and `Bran` are ground-only.
   - `CharacterInfo` gains `can_fly: bool`; `LudifexCamera` gains `character_lock: bool` (default true). Selection commands and `inspect` follow `character_lock`; console `camera character_lock on|off` and `camera flight|mode ground|roam|fly` apply the same rules.
3. **Top-centre lock HUD** (`crates/ludifex-app/src/lock_hud.rs`, `LudifexLockHudPlugin`): absolute top-centre 176 px widget, procedural SDF-generated RGBA textures (ivory fill + dark halo, anti-aliased, shown only when active):
   - centre: eye (almond outline + pupil) = view lock (later replaced by a small crosshair reticle, smaller 58 px top-bar HUD and layer spacing in ADR-0014);
   - next layer: square ring = viewport lock;
   - next layer: circle ring = character lock;
   - outermost: abstract wings = flight mode; three horizontal bars per side, top longest / bottom shortest (inverted trapezoid silhouette), outer tips cut diagonally, no membrane.
   `sync_lock_hud` shows each `LockLayer` from `LudifexCamera` state; `GlobalZIndex(120)` keeps it above the help overlay scrim.

## Consequences

- Tests: `ludifex-bevy` console 7 (new `lock_toggles_follow_god_rts_and_unit_flight_rules` and `console_mode_god_and_lock_commands_follow_rules`); `ludifex-app` 6 (new lock HUD spawn/SDF/layer tests); gate green.
- `camera view_lock` / `camera viewport_lock` console setters remain direct switches (no game restriction); character/flight commands go through the rule helpers. `mode god` is the escape hatch for every toggle.
- The HUD is generated at startup; live-window rendering of the textures has not been screenshot-verified in a display session (unit tests validate SDF centres/edges, layer spawning and visibility mapping).
