# 0038 — ARPG/MOBA play modes, per-spell aiming interaction and combat teleport

Status: Accepted 2027-01-02 (mode/camera/click-move/build-landed; aiming modes and combat teleport are design rulings, implementation pending)

## Context

The mode system grew to six main modes (FPS, RPG, RTS, MOBA, God, Assets) with FPS and RPG differing only by how far the camera sits from the head, and RTS and MOBA differing only by whether the viewport is locked. That split forces a mode switch for something that is really a weapon/view property. Earlier lock rulings (ADR-0024) also pushed the MOBA viewport lock into the mode preset as a non-negotiable, while play needs it toggled by hand. Magic (ADR-0036) has spells with different shapes (a straight projectile like a fighting-game fireball, a ground-travelling directional wave such as earth spikes, and a designated area such as a meteor), yet no mode-aware aiming contract exists. Teleport (ADR-0034/0035) is currently a god-mode privileged utility (markers and arrays placed in God mode), not a combat skill.

## Decision

1. **Two play modes: Embodied and Observer** (God and Assets remain editor modes). Official terms: **Embodied (代入)** — internal alias ARPG; **Observer (旁观)** — internal alias MOBA; **Aim (瞄准)** — the ranged-weapon state inside Embodied (camera pulled forward, crosshair aiming); **Command (指挥)** — the unlocked top-down state inside Observer (free pan, selection, ground orders; former RTS); **Build (建造)** — the build sub-mode under Observer. Docs may use ARPG/MOBA/RTS as explanatory aliases; code identifiers are renamed to match: `MainMode::{Embodied, Observer}`, `ControlMode::{Embodied, Command}`, `AuxMode::Aim`.
   - **ARPG** merges the old FPS and RPG modes: one mode, camera behind and above the head, single protagonist.
   - The camera's forward offset depends on the weapon type, not on a mode: a ranged/shooting weapon pulls the camera forward to a first-person-like framing; other weapons keep the third-person ARPG framing.
   - ARPG third-person camera numbers: 4.5 m behind the head, 0.55 m above it at level view (head = eye height 1.7 m above the feet). Looking up swings the camera down; like a Zelda-style third-person camera, when the desired position would sink into the terrain the camera is pulled in along the ray from the head until it clears terrain + 0.35 m, so it never goes underground.
   - The mouse wheel is NOT a camera zoom control (it is the leg action input, ADR-0032); Observer zooms with Alt+wheel only, ARPG does not zoom with it.
   - **MOBA** is the top-down mode. Its viewport lock is a manual toggle (`mode lock on|off`, hotkey `V`): locked follows the protagonist and locks selection (click-to-move); unlocked pans freely with WASD and selects any character (the former RTS behaviour).
   - A click-to-move order survives the MOBA -> ARPG mode switch: the character keeps walking to the ordered point until arrival; only direct input (WASD, jump, attack) or a new order cancels it (mouse look only adjusts pitch while the order is active; it must not cancel, because changing the cursor grab emits synthetic motion deltas).
   - `mode rts` is a console alias for MOBA with the viewport unlocked.
   - **Tab** is the only key that switches main play modes (Embodied <-> Observer); this is the fast-switch loop that lets a spell of one aiming type be cast by switching, casting and switching back. `Esc` never switches main modes: it exits the active auxiliary mode (Build/Aim).
   - In the Observer view the character base ring carries a small triangle on its edge pointing along the character's facing direction (drawn on the same standing surface as the ring).
   - Observer camera controls use the Alt modifier so plain mouse/wheel stay gameplay or build input: **Alt+wheel** zooms the orbit distance (works also while the Build auxiliary mode is active), and **Alt+mouse** orbits the top-down view (horizontal motion = yaw around the focus, vertical = pitch clamped to 45–85°; the orbit distance is unchanged, so raising the pitch keeps the same distance to the hero instead of moving closer). Orbit distance is clamped to 8√2–40√2 m (the near view shows the hero at half the old closest size and the far view at twice the old farthest size; the old 4–80 m height range shrinks to this). The camera state lives in the module-local `LudifexCamera` resource and is not a stream event; while Alt is held the camera modifier input is kept out of the gameplay stream and build/selection editing pauses.
   - Build stays the MOBA auxiliary mode (only MOBA accepts `AuxMode::Build`).
   - Ground-projected cursors keep a constant on-screen size regardless of camera distance: the build ground cross (12 px arm) and the Observer teleport skill cursor (15 px circle radius, 14 px centre line) are world-sized from the current camera (`world_units_per_pixel`), so far zoom does not shrink them into invisibility.
2. **Aiming grammar is owned by the mode; spell availability is owned by rules.**
   - Each mode fixes its aim reference, so aiming kinds are split by mode:
     - **ARPG** aims along the camera/character forward line (crosshair at the screen centre, includes pitch; no free cursor). **Projectile** spells (fireball-like, a fighting-game projectile) are cast along that aim line; a directional ground wave is cast along the character's facing. A designated ground-area spell is not castable in ARPG because there is no cursor to pick the area (a rule may later substitute lock-on or auto-target).
     - **MOBA** aims with the cursor on the ground plane inside the visible area. A **directional ground wave** (earth-spike-like) takes the cursor start point and direction; a **designated area** (meteor-like, useful against moving or teleporting targets) takes the cursor area point; a projectile spell becomes a ground-plane skillshot from the character through the cursor (no pitch).
   - Every spell declares the aiming kinds it accepts; a mode supports a subset of kinds; castable = supported by the mode and enabled by rules. MOBA enables its supported kinds by default; ARPG enables its supported kinds per rule.
3. **Teleport becomes a normal combat skill (not a god-mode privilege).**
   - Implemented Observer teleport skill: default key `T` (`LudifexInputMap::teleport`) arms it in Observer mode (locked or unlocked, not while Build is active); a ground cursor appears under the mouse — a circle with a short vertical centre line (screen-vertical on the ground = camera forward direction) — and a left click starts the normal staged teleport (ADR-0034) to the clicked ground point; `T` again, `Esc`, right click, switching mode or entering Build cancels it. The distance/time/mana limits below remain design rulings.
   - In MOBA (locked or unlocked): teleport is an ordinary combat skill, restricted in distance and time; the distance limit is the MOBA visible area (the top-down view), and a time limit/cooldown applies.
   - In MOBA unlocked (RTS view): the player can switch the view quickly to set a teleport point; the cast is slower and the magic cost scales with distance.
   - Fixed teleport points: teleport arrays (传送阵) built as constructions; they have more restrictions than the mobile skill (build cost, activation/charge, fixed anchors).
   - The existing god-mode marker/array utility remains an editor tool only; play teleport is the skill above.
   - **Teleport is the main magic counter to melee, and its strength is asymmetric per mode's information field.** In ARPG (camera behind-above the head, narrow forward view) a teleport behind the player is hard to notice — an ambush, so melee must watch its back (sound/visual cue). In MOBA the top-down view shows the visible area, so a teleport behind has little effect; teleport there is a positional tool rather than a stealth opener. This asymmetry is intended, not a side effect.

## Why not

- *Keep FPS and RPG as separate modes:* they differ only by the camera's distance from the head, which is a weapon property; a mode switch for it makes ranged combat clumsy and doubles the presets.
- *Keep RTS as a third play mode:* RTS and MOBA differ only by whether the viewport is locked; a manual lock toggle covers both without a mode switch.
- *Wheel zoom in ARPG:* the wheel is the leg action input; stealing it for camera distance conflicts with the action system.
- *Hard-code "magic only in MOBA":* aiming needs differ per spell shape, not per mode; the mode should provide the cursor/interaction and rules enable spells per mode.
- *Keep teleport as a god-mode utility:* teleport is core combat mobility (positional skill, chase, escape); gating it in the editor makes it unavailable in play.

## Consequences

- `MainMode` = `Arpg | Moba | God | Assets`; `LudifexModes.moba_lock` (default true) toggles the MOBA viewport/selection lock; `camera_rig()` yields `FirstPerson` for ARPG + ranged auxiliary style, `ThirdPerson` otherwise, `TopDown` in MOBA.
- Click-to-move (MOBA locked) and select/box-select/click-ground-to-walk (MOBA unlocked) share the same ray/ground/character picking code.
- Click-move currently walks in a straight line with local obstacle sliding; there is no A*/navmesh pathfinding yet, so obstacles can block the walk (open task).
- 27k original mannequin removed (ADR-0034 amended): only the 2.7k playable tier and 1k comparison tier remain.
- The Observer teleport skill (T, ground cursor circle with a vertical centre line, click to teleport) is implemented; the remaining teleport skill rules (distance = visible area, time limit, mana cost scaling in unlocked MOBA, view-set teleport, built teleport arrays, spell aiming kinds) are content data pending on the spell/skill system.
- `LudifexInputMap::teleport` (default `KeyT`) is the teleport skill binding; `teleport_skill.rs` owns the arming state, the ground cursor mesh and the click-to-teleport action; `selection.rs` skips pointer observations while the skill holds the pointer.
