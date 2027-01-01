# 0030 — Melee lock and qi track duel

Status: Accepted 2026-12-31 (design ruling; gameplay implementation pending)

## Context

In 3D melee combat the two sides are often not on the same line, so attacks from both sides whiff. A duel needs a mechanism that pulls both fighters onto one shared line without removing the defender's ability to break away.

## Decision

1. **The challenger initiates a lock action.** The result depends on whether the target is inside the challenger's field of view: inside the view is a frontal lock; outside the view is a backstab lock.
2. **Locking aligns both fighters onto one track.** Once the lock succeeds, the target's view is twisted, and both sides are locked onto the same track for the fight.
3. **The locked side can break the lock by twisting its view.** Breaking lock costs qi (斗气) from the locked side, and the qi removed is added to the other side.

## Why not

- *Leave 3D facing free:* both fighters stay off-axis and keep whiffing; the lock action gives a readable, aligned engagement.
- *Let the locked side escape for free:* a free escape makes the lock meaningless; charging qi and transferring it to the challenger prices the escape and compensates the side that took the lock.

## Consequences

- The combat gameplay module needs a lock action with field-of-view classification, a forced view turn for the locked target, shared track alignment for both fighters, and a view-rotation escape path.
- Qi is a transferred resource on lock break: the locked side loses it and the other side gains it.
