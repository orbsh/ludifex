# ADR-0024 — Modal operation modes and virtual-keyboard HUD

Status: Superseded by [ADR-0038](0038-arpg-moba-modes-aiming-and-teleport.md) (2027-01-02: mode roster Arpg/Moba/God/Assets, manual MOBA lock, Tab dual-mode switch, build as MOBA aux)

## Context

Control schemes, camera locks and viewport locks grew as independent toggles (`mode rpg|rts|god`, F lock hotkeys, separate `camera viewport_lock/view_lock/character_lock` config, build mode as an app-local side state, and a fixed three-button build radial menu). The engine is moving to several complete play modes (shoot, RPG, RTS, build, MOBA) and needs one Vim-style modal system: switching mode switches the whole control preset, auxiliaries can layer on a main mode, and the HUD always shows the keys valid right now.

## Decision

1. `MainMode` = `Shoot | Rpg | Rts | Build | Moba`, owned by `LudifexModes` resource in `ludifex-bevy`. Each main mode owns a `ModePreset` (control scheme, camera mode, viewport_lock, view_lock, character_lock, optional view distance); the old locks are derived from the active mode, not separately configured in UI (F lock hotkeys and lock buttons are removed; low-level console camera commands remain debug-only).
2. `default` is configurable; `Esc` from any non-default main mode returns to the default; `Tab` cycles enabled modes. Modes can be disabled (`mode disable <m>`), but the default mode cannot be disabled.
3. Auxiliary modes (`AuxMode::Melee`, `AuxMode::Shoot`) can be loaded on top of a main mode when that mode allows them (RPG allows melee and shoot); switching main mode clears auxiliaries. Auxiliary modes are loaded state + presentation hooks (shoot aux selects the crosshair pointer); combat behaviour lands in later gameplay modules.
4. The app build flow is a main mode: entering `Build` opens the build state and leaving it exits (plan geometry persists). Build's center buttons are removed; the bottom-centre virtual-keyboard HUD (`hud_keys.rs`) shows only the keys valid for the current mode/build stage with keycap labels and short descriptions.
5. Next recorded directions: shooting mode depth, vegetation, unified UI/operation hints, and asset management. Operation modes come first.

## Why not

- Per-view independent lock switches: users should not configure "character lock + view lock + viewport lock" to get a mode; that leaks implementation axes into gameplay.
- One monolithic app state enum with every tool: modes are a platform concept shared by gameplay/UI/build; gameplay modules need to query and layer auxiliary modes.
- Keeping the center radial buttons: it duplicates keyboard operations and hides "what can I do next"; the virtual keyboard replaces it with context-driven key hints.

## Consequences

- `LudifexModes` is initialized by `LudifexPlugin`; `apply_mode_preset` derives camera fields on change. Mode changes sync with app `BuildState`.
- Console: `mode [shoot|rpg|rts|build|moba]`, `mode default <m>`, `mode disable|enable <m>`, `mode aux <melee|shoot|clear>`.
- Tests cover parse/presets, default/disabled rules, auxiliary mode validity, and HUD build radial keys.
