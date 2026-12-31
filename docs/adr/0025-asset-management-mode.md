# ADR-0025 — Asset management main mode (god-only) and amiibo drop cursor

Status: Accepted 2026-12-31

## Context

There are two different property concepts: the RPG backpack is a character's personal property (property management), while asset management is a scene-wide capability for the whole world, available only in god mode. Models and extensions need a library instead of ad-hoc spawning; placement needs a visible ground target and a way to avoid overlap when spawning assets.

## Decision

1. Add `MainMode::God` (free-fly editor preset) and `MainMode::Assets` (scene-wide asset management main mode). `Assets` can only be entered from `God` (`mode god` then `mode assets`); `Esc` still returns to the configured default mode. `LudifexModes::set_main` enforces the gate.
2. Asset management UI (`asset_mode.rs`): semi-transparent panel on the right with tabs Characters / Animals / Extensions. Characters lists Hero 26.8k, Hero 2.7k, Stag 27k, Stag 2.7k; Animals lists all 26 Low Poly animals; Extensions lists Wasm logic host, induction child host (status from `LUDIFEX_CHILD_EXT`), kernel extensions and content packs.
3. Blender-style 3D cursor: in Assets mode, left-clicking the ground places a bright crosshair cursor at the terrain hit point (initialized at the map centre); the cursor is visualised with XYZ bars and a centre dot. Clicking a catalog entry queues a drop at that cursor.
4. Amiibo-style drop: the asset is enclosed in an egg shell spawned 8 m above the cursor, falls under gravity, rotates down, and breaks on landing into 12 brief shell shards; the actual scene GLB appears at the landing point with a nameplate and a collision cylinder. The egg shell visualises immunity from fall damage; no chest and no unboxing step. Overlap is avoided by the chosen cursor drop point and collision volume.
5. Extensions are managed in the same panel (currently an inventory/status list; engine-side enable/disable hooks can follow).

## Why not

- Separate property management for assets: backpack contents belong to a character; scene assets belong to the world and to god-mode authoring.
- Spawning directly under the pointer with no cursor: objects overlap and there is no explicit drop point; a persistent ground cursor matches Blender's 3D cursor and gives a deterministic placement target.
- Chest/unboxing flow: adds a step with no value; the egg shell expresses the world's fall-immunity rule directly.

## Consequences

- `MainMode::ALL` now has 7 entries; `mode god` / `mode assets`; tests cover the god-only gate and presets.
- `crates/ludifex-app/src/asset_mode.rs` owns the panel, 3D cursor, drop queue, falling egg shells and shatter shards. `LUDIFEX_START_MODE` was added for launch smoke tests (e.g. `LUDIFEX_START_MODE=assets` starts in assets mode).
