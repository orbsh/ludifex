# 0042 — Combat hit detection: ECS sensors observe contacts, stream operators judge hits

Status: Accepted 2027-01-03 (design ruling; implementation pending)

## Context

The stream currently contains only the combat action state machine (`CombatActionOperator`: FlyingKick/SpinKick state, remaining ticks, wheel combo window). Melee hit judgement has a pure rule function `resolve_leg_clash` in `ludifex-bevy/src/action.rs` (`LegContact`, `ClashOutcome`), but no production caller: no sensor produces `LegContact` and no operator consumes it. Shooting has only mode/camera/cursor presentation (`AuxMode::Aim`, crosshair, sniper fog reveal); there is no projectile, ray hit, damage or cooldown judgement. The app has one geometric-ish rule, `TeleportState::attack_blocked_from` (the teleport curtain blocks horizontal attacks). To keep ADR-0039's one-way ECS bridge and single gameplay authority, the split between geometry observation and gameplay judgement must be fixed before hit detection is implemented.

## Decision

1. **Boundary: ECS sensors observe geometry, stream operators judge gameplay.**
   - Fixed-tick ECS source systems compute geometric facts only and emit tick-stamped source observations into the stream inbox: leg/body-part contact candidates (`LegContactObserved { attacker, defender, spin_direction, hits_effective_part, legs_collide }` or the existing `LegContact` shape), aim rays/hitscan hits (`RayHit`), projectile contact/sweep hits (`ProjectileContact`), terrain/obstacle blocking facts, and teleport curtain contact facts.
   - Source systems never decide damage, effective frames, cancel/bounce, invulnerability, cooldowns, qi/attribute cost or death; ECS never writes health/damage state.
2. **Stream operators own the judgement.**
   - Keyed operators consume the observation events together with the keyed combat state (action state and remaining ticks / active-frame windows, facing and spin direction, effective body part of the defender's current action, invulnerability frames, cooldowns, attributes/qi, teleport recovery gate). The pure rule function `resolve_leg_clash` stays pure and is called from the melee clash operator, not from ECS or the app.
   - Melee: the clash operator turns `LegContactObserved` events plus both actors' action state into `Miss | Cancel | Bounce | Hit { attacker, victim }`; a `Hit` emits a domain event (e.g. `DamageApplied` / `HitReceived`) to the sink, which applies damage/stat changes through the command bus and stat deltas.
   - Shooting: the stream owns the projectile/ray lifecycle. Hitscan uses the source `RayHit` observation; travelling projectiles keep their keyed flight state (spawn tick, velocity, remaining lifetime, owner) inside a stream operator and judge hit validity on contact observations (same-tick hit resolution with deterministic precedence when several targets overlap). Spawn/despawn, cooldown, ammo/energy cost, iframes, phase/team validity and damage are stream decisions; muzzle flash, tracers, recoil and hit reactions are presentation read from mirrors and domain messages.
   - Mode-dependent gates read the per-tick `StreamEnv` snapshot only (no mode events); teleport curtain blocking and teleport arrival recovery move into stream rules when the teleport operator lands (ADR-0041), replacing the app-side `attack_blocked_from` check.
3. **Determinism and test shape.**
   - Observations are tick-stamped events; operators are deterministic functions of (state, events, tick, env); tests feed golden observation traces (contact/ray events across ticks) and assert outcome/state events. Pure geometry unit tests stay with the sensors; pure rule tests stay with functions like `resolve_leg_clash`.
   - Hit outcomes exit only as domain events/mirrors/command-bus mutations; presentation never feeds hit results back.
4. **Current status.** Nothing is wired yet: `resolve_leg_clash` is an unused pure rule, shooting judgement does not exist, and `TeleportState::attack_blocked_from` remains the only app-side blocking check. This ADR records the target split for the implementation.

## Why not

- *Judge hits in ECS and write health/damage directly*: that creates a second gameplay authority and a second mutation path, makes ordering non-deterministic and breaks replay/trace tests (ADR-0039 items 5 and 9).
- *Run raycasts/collision queries inside stream operators*: the stream core is engine-neutral (ADR-0039 item 13); geometry belongs to frontend physics/sensor adapters that push observations, not to the engine-neutral operators.
- *Call `resolve_leg_clash` from the sensor or app*: the rule needs keyed gameplay state (action window, effective part, iframes) and must run inside the deterministic tick with the other operators; keeping it as a pure function called by the operator preserves testability on both sides.

## Consequences

- New vocabulary: source observation events for leg/body contact, ray hits and projectile contacts; domain events for hit outcomes/damage; keyed operators for melee clash and projectile/ray hit judgement; sink bridge for damage/health/knockback through the command bus.
- `resolve_leg_clash` stays where it is in `ludifex-bevy/src/action.rs` as the pure melee rule and gains a stream operator caller; `LegContact` gets a source-observation producer in the Bevy adapter.
- Shooting gets its first gameplay slice: aim-ray observation + hitscan judgement (and/or projectile keyed state), cooldown/energy cost and damage domain events; presentation stays on mirrors/messages.
- The app-side `attack_blocked_from` check is removed once the stream teleport operator owns gating (ADR-0041).
