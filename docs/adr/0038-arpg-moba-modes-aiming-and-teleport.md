# 0038 — ARPG/MOBA play modes, per-spell aiming interaction and combat teleport

Status: Accepted 2027-01-02 (mode/camera/click-move/build-landed; aiming modes and combat teleport are design rulings, implementation pending)

## Context

The mode system grew to six main modes (FPS, RPG, RTS, MOBA, God, Assets) with FPS and RPG differing only by how far the camera sits from the head, and RTS and MOBA differing only by whether the viewport is locked. That split forces a mode switch for something that is really a weapon/view property. Earlier lock rulings (ADR-0024) also pushed the MOBA viewport lock into the mode preset as a non-negotiable, while play needs it toggled by hand. Magic (ADR-0036) has spells with different shapes (a straight projectile like a fighting-game fireball, a ground-travelling directional wave such as earth spikes, and a designated area such as a meteor), yet no mode-aware aiming contract exists. Teleport (ADR-0034/0035) is currently a god-mode privileged utility (markers and arrays placed in God mode), not a combat skill.

## Decision

1. **Two play modes: ARPG and MOBA** (God and Assets remain editor modes).
   - **ARPG** merges the old FPS and RPG modes: one mode, camera behind and above the head, single protagonist.
   - The camera's forward offset depends on the weapon type, not on a mode: a ranged/shooting weapon pulls the camera forward to a first-person-like framing; other weapons keep the third-person ARPG framing.
   - The mouse wheel is NOT a camera distance control (it is the leg action input, ADR-0032). Wheel stays the top-down camera height control in MOBA; ARPG does not zoom with it.
   - **MOBA** is the top-down mode. Its viewport lock is a manual toggle (`mode lock on|off`, hotkey `V`): locked follows the protagonist and locks selection (click-to-move); unlocked pans freely with WASD and selects any character (the former RTS behaviour).
   - `mode rts` is a console alias for MOBA with the viewport unlocked.
   - **Tab** quickly switches between the two play modes (ARPG <-> MOBA); this is the fast-switch loop that lets a spell of one aiming type be cast by switching, casting and switching back. `Esc` returns to the configurable default mode.
   - Build stays the MOBA auxiliary mode (only MOBA accepts `AuxMode::Build`).
2. **Mode provides interaction; spell rules decide availability.**
   - Every spell declares an aiming/interaction kind, and the active mode supplies the matching input:
     - **Projectile/crosshair** (fireball-like, a fighting-game projectile): ARPG with a ranged weapon aims at the crosshair; direction is the camera/character forward.
     - **Ground wave with direction** (earth-spike-like): the cursor picks the ground start and the direction; the wave travels along the ground.
     - **Designated area** (meteor-like): the cursor picks an area target on the ground; useful against moving or teleporting targets.
   - Availability is a rule, not a mode property: MOBA enables all spell aiming kinds by default; ARPG and other modes enable them per rule. The mode layer only owns how the cursor maps to a world target.
3. **Teleport becomes a normal combat skill (not a god-mode privilege).**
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
- 27k original mannequin removed (ADR-0034 amended): only the 2.7k playable tier and 1k comparison tier remain.
- Spell aiming kinds and the teleport skill rules are content data; implementation of the magic aiming modes, the MOBA teleport skill distance/time limits, view-set teleport in unlocked MOBA and constructed teleport arrays is pending on the spell/skill system.
