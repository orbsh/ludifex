# 0035 — Combat teleport: momentum-preserving beacon teleport and presentation

Status: Accepted 2027-01-01 (design ruling; implementation pending)

## Context

Teleport as a combat action raises three problems. Teleporting mid-action (for example during a flying kick) either loses the momentum or breaks the transition. The existing light-cylinder teleport channel is a fixed vertical volume that cannot contain an inclined body, so limbs clip through the effect. Teleporting to fixed points or on collision lacks the counterplay a duel needs.

## Decision

1. **Teleport preserves the teleported character's state.** The state during the transit is fixed — for a flying kick, its momentum — and continues after arrival. A long-range flying kick can teleport behind the target and come out kicking.
2. **Teleport targets may be moving objects.** A fixed destination point is not enough: the mechanism must allow targeting a moving object (another character).
3. **The main combat teleport is a beacon anchor (flying-raijin shape).** Launch a beacon, then teleport onto the beacon. The beacon sticks to walls and ground and can stick directly to a moving enemy, so a landed throw replaces air-precision aiming. The Flying Thunder God restriction applies: a mark exists only where the caster has touched it with a hand, and the mark can be placed on a projectile and launched — throwing the beacon is that projectile. Counterplay: slow flight and limited range, the beacon can be shot down, and a 0.3 s deployment windup with an audible hit warning keeps the throw–intercept–detonate decision readable.
4. **Arrival smoke and explosion with a shrinking reaction time.** On arrival at the destination the character appears with a smoke and explosion effect, so the opponent can dodge by rolling. The reaction time before the hit lands must not be too long, and it shrinks as the skill level rises.
5. **Manual trigger and perfect window.** After the throw, pressing teleport again while the beacon is in flight teleports immediately. A trigger within ±0.15 s of the beacon hitting an enemy or a wall is a perfect teleport with a short invulnerability window or speed bonus. Collision-triggered automatic teleport is rejected as the core mechanism (see Why not).
6. **Keep momentum magnitude, remap momentum direction.** On arrival the character's facing and velocity vector align to the target's current position (or the beacon's preset facing), so a teleport that began with a frontal kick does not emerge behind the target flying away.
7. **Arrival facing follows the target lock.** The arrival orientation uses the melee target lock (ADR-0030) so the character emerges facing the target it teleported onto.
8. **Presentation follows the body, not the ground.** The light effect is a capsule envelope bound to the pelvis/torso axis and tilts with the body instead of a fixed vertical light cylinder (which clips inclined flying-kick limbs). The alternative is a Doctor Strange-style portal: a local space-ripple plane perpendicular to the velocity in front of or behind the character, through which the body squeezes without a full-body wrap.
9. **Spatial-element skill.** Combat teleport is a spatial-element skill. The existing marker and array teleport can only go to fixed points marked in advance; combat teleport is much more flexible.
10. **Prototype positioning.** Fixed-point/moving-object teleport: an auxiliary or control positional skill (medium control difficulty; wall-stuck and camera-jump risk). Doctor Strange two-gate teleport: a non-combat or ultimate strategic skill (high control difficulty; clipping and camera problems). Beacon anchor: the main combat teleport for high-mobility assassin or melee-core gameplay. Collision teleport (人间大炮): a basic dash skill at most, not a complex teleport.

## Why not

- *Keep the vertical light cylinder*: a fixed vertical volume cannot contain a fast inclined or horizontally extended pose; limbs clip through the effect.
- *Doctor Strange two-gate portal as the core combat teleport*: it needs both ends positioned, control difficulty is high, and clipping and camera problems are hard to handle.
- *Collision-triggered automatic teleport (人间大炮)*: it removes the second-stage re-direction surprise — it is aiming and launching the person, a basic dash rather than a teleport mechanic.
- *Keep the full world-space velocity direction*: teleporting from a frontal kick to behind the target would leave the character facing away and flying off; keeping the magnitude and remapping the direction fixes it.
- *Fixed destination points only*: the tactical core is pre-reading movement and teleporting onto a moving target; fixed points fit an auxiliary or control skill, not the main combat teleport.
- *Arrival with no readable cue*: the opponent gets no window to react, which removes the roll-dodge counterplay; smoke and explosion give the cue while a short, skill-scaled reaction time keeps it from becoming a giveaway.

## Consequences

- A design ruling only; the existing marker and array teleport (ADR-0034) is unchanged, including its stationary-during-teleport rule, until the combat teleport work lands.
- Implementation needs: a beacon entity with stick-to-surface and stick-to-character attachment, hand-touched mark placement via thrown projectile, flight speed and range limits, destructible hit points, a 0.3 s windup and hit alert sound, a manual re-press trigger plus a ±0.15 s perfect window with invulnerability or speed bonus, target-lock orientation remap with momentum carry, arrival smoke and explosion effects, a reaction time that scales with skill level, and the capsule or portal presentation.
- The spatial-element skill roster and the skill-level reaction-time curve are content data to be defined with the skill system.
