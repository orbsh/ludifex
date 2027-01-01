# 0030 — Melee lock and qi track duel

Status: Accepted 2026-12-31 (design ruling; gameplay implementation pending)

## Context

In 3D melee combat the two sides are often not on the same line, so attacks from both sides whiff. A duel needs a mechanism that pulls both fighters onto one shared line without removing the defender's ability to break away.

## Decision

1. **The challenger initiates a lock action.** The result depends on whether the challenger stands inside the target's field of view: inside the target's view is a frontal challenge lock; outside the target's view (behind or to the rear side) is a backstab judgement.
2. **A frontal lock aligns both fighters onto one track.** Once the challenge lock succeeds, the target's view is pulled to align with the challenger, and both sides are locked onto the same track for the fight. A backstab judgement builds no track and does not turn the target's view; it directly resolves a high-damage, high-poise backstab hit.
3. **The locked side can break the lock by twisting its view.** During the track lock, a large deliberate view twist is judged as avoiding the fight: it costs the locked side double its unfilled qi, and the qi removed is added to the challenger.

## Why not

- *Leave 3D facing free:* both fighters stay off-axis and keep whiffing; the lock action gives a readable, aligned engagement.
- *Let the locked side escape for free:* a free escape makes the lock meaningless; charging qi and transferring it to the challenger prices the escape and compensates the side that took the lock.

## Consequences

- The combat gameplay module needs a lock action with field-of-view classification, a forced view turn for the locked target, shared track alignment for both fighters, and a view-rotation escape path.
- Qi is a transferred resource on lock break: the locked side loses it and the other side gains it.
