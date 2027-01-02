# 0032 — Action system: state-derived flying kick, wheel steering and leg clash

Status: Accepted 2027-01-01 (first slice landed)

## Context

Locomotion (`MoveAction`) covers walking, running, jumping, sliding and climbing, but there is no combat action layer. The mouse wheel is currently only camera zoom, even though it is a first-class two-direction input (see wiki `mouse-wheel-input`). The existing mannequin GLB has only `run`/`walk` clips, so combat actions cannot rely on imported attack animations yet.

## Decision

1. **Separate action layer.** `ludifex_bevy::action::LudifexAction` tracks `Idle / FlyingKick / SpinKick`; locomotion remains authoritative for movement, while actions consume the attack edge and signed wheel steps.
2. **State-derived flying kick.** An attack press while airborne and in `MoveAction::Air` enters `FlyingKick` for `FLYING_KICK_TIME`; grounded or expired actions return to `Idle`.
3. **Wheel is first-class and steered to actions.** `PlayerInput.wheel_steps` carries signed scroll steps. While an action owns the wheel (`FlyingKick` / `SpinKick`), `read_mouse_wheel` does not zoom the camera; otherwise zoom remains unchanged.
4. **Spin kick prerequisite.** While in `FlyingKick` and still inside the effective window (`remaining > SPIN_KICK_ENTRY_MIN_REMAINING`), wheel direction enters `SpinKick` with spin direction ±1 and drives the spin angle. Wheel in idle does not start a spin kick.
5. **Leg clash resolution.** `resolve_leg_clash` compares spin directions when legs collide: opposite directions cancel and stop both actions, same direction bounces apart, otherwise a leg reaching an effective body part is a `Hit`; no contact is `Miss`.
6. **First-slice presentation gap.** Since no kick animation clips exist in the assets, the app shows the spin as procedural whole-actor rotation; action data stays in code constants and the presentation can later be replaced by clips without changing the action state contract.

## Why not

- *Put attacks inside `MoveAction`*: dissolves the movement/action boundary and makes locomotion tests depend on combat timers.
- *Keep the wheel as camera zoom only*: ignores a ubiquitous, two-direction input and conflicts with the established wheel-as-first-class principle.
- *Trigger spin kick directly from idle*: the ruling requires a prerequisite (flying kick state and its effective window); otherwise wheel becomes an unconditional attack button.
- *Block on missing attack animations*: the state rules and clash resolution are independent of animation assets; procedural rotation gives immediate feedback while clips are authored later.

## Consequences

- `ludifex-bevy` owns `action.rs`, `LudifexAction`, `LegContact`, `ClashOutcome`, `resolve_leg_clash`, and `PlayerInput::{attack_pressed, wheel_steps}`; `LudifexInputMap.attack` defaults to `F`.
- Wheel handling is shared: active actions consume it; idle keeps camera zoom; build thickness remains unchanged.
- Future work: real hit detection against actor effective-part volumes, attack animation clips or procedural limb poses, enemy actions/reactions and health. Hit detection follows ADR-0042: ECS sensors emit contact/ray observations, keyed stream operators judge outcomes and call the pure `resolve_leg_clash`.
