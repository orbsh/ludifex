# 0010 — Command console, help overlay and induction-shaped child logic extensions

> **Languages:** English (primary) · [中文](0010-console-help-and-child-extensions.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

The window app had only HUD/Help via window title and direct key bindings, no config surface and no console. Debugging objects (selecting chunks/trees/nodes, inspecting them, editing config) with only mouse/keyboard is awkward. The extension story only had the Wasm logic host; the design wiki already listed logic extensions as "Wasm or scripts on the command bus", and skiff's induction child host is the established resident-process carrier on this machine.

## Decision

1. **`?` help overlay and config tabs use Bevy UI.** Bevy 0.20 UI is `Node` trees with `BackgroundColor`, `BorderColor`, `BorderRadius`, `BoxShadow`, `Text`/`TextFont`/`TextColor` and the `Button` widget from `bevy_ui_widgets` (plus picking). Bevy UI 0.20 has no CSS `backdrop-filter`; the overlay is a translucent dark scrim + translucent panels (`Color::srgba`). True panel background blur needs either a custom post-process pass sampling the view texture while the overlay is open or rendering the scene to a texture and sampling it from a `UiMaterial` — deferred.
   Tabs: `Keys`, `Camera`, `Render`, `Sculpt`, `Extensions`; the Keys tab draws the QWERTY keyboard with per-key function labels and mouse caps (LUDIFEX keyboard rows reuse skiff's layout idea, not its JS). Tab buttons, arrows and Tab key switch tabs; Esc/`?` close.
2. **`:` is the command console and config/debug command interface.** `ludifex-bevy::console` parses text lines into operations on `World`, `LudifexCamera`, `SculptTool`, `LudifexRenderSettings`, `LudifexConsole` and `LudifexInputCapture`:
   - selection/debug: `select chunk <x> <z>`, `select tree <id>`, `select node <tree> <node>`, `select clear`, `inspect`, `journal [n]`, `dirty`;
   - config: `camera mode|eye`, `tool mode|radius|strength`, `sun`, `ambient`, `fog`, `ui help [tab]`, `ui tab`, `ui close`, `ext`;
   - edits: `sculpt <mode> <x> <z> <radius> <strength>` goes through `Command::SculptTerrain` (journaled).
   The same commands are used by config-tab buttons; no second mutation path. `LudifexInputCapture` stops player movement/sculpt input while a UI surface owns keyboard/pointer, and the cursor is released while the overlay/console is open. `inspect` reports selection details; debug selection lives in `LudifexConsole.selected`.
3. **Logic extension carriers: Wasm + induction-shaped resident stdio child.** Besides `LogicHost` (wasmtime, built-in sandbox with fuel budget), `ludifex-logic::ProcessLogicHost` spawns a declared executable once, performs `initialize`/`hello` and exchanges one JSON-line `call`/`result` tick frame per tick (`snapshot` as hex bytes, `commands` as hex postcard envelopes). The child is resident (keeps its own state across ticks), is killed on failure/drop, and runs in the same `Emit` stage as Wasm; both only read the snapshot and emit envelopes, which `Apply` subjects to the same authority check. This is the induction/skiff shape restricted to the tick exchange; it does not yet use the tokio `induction-host` crate, has no fuel/timeout budget, and one call is synchronous. `LudifexPlugin::with_process_logic` installs it; `LUDIFEX_CHILD_EXT=/path` lets the app load one.

## Consequences

- A stalled child guest blocks the tick until stdout answers; a timeout/fuel budget and switching to `induction-host` remain follow-up work.
- UI text uses the embedded default font (`default_font`, ASCII FiraMono subset); UI labels stay English to avoid missing-glyph tofu.
- Command console tests live in `crates/ludifex-bevy/tests/console.rs`; child host tests in `crates/ludifex-logic/tests/process.rs`; Bevy chain tests in `crates/ludifex-bevy/tests/plugin.rs`.
- The extension carrier split (`wasm` / `induction child` / `kernel extension` / `content pack`) is recorded in the design wiki; the earlier "Wasm or scripts" line is made explicit rather than a separate decision.
