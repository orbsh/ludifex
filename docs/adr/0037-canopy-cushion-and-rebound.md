# 0037 — Canopy cushion and rebound

Status: Accepted 2027-01-02 (design ruling; implementation pending)

## Context

Tree canopy platforms were one-way: tier floors could be passed upward from below, vertical leaf panels and conifer sticks had no movement collision at all (ADR-0026, ADR-0027). That made the canopy a passive climbing surface — you can jump through it in either direction and it never answers the jump. The canopy is the main vertical terrain of the map, so its surface can carry a movement mechanic instead of only standing.

## Decision

1. **Canopy surfaces cushion and rebound.** A character hitting a canopy surface is cushioned and bounced back off it rather than stopped or passed through.
2. **Chained rebounds rise higher.** A single bounce off the canopy is low; consecutive rebounds (chained bounces) go higher each time.
3. **Lateral rebound.** Hitting a canopy surface sideways rebounds horizontally, so vertical leaf panels and conifer sticks can be used to bounce off a side as well as floors from above.
4. **The canopy cannot be penetrated.** Neither tier floors nor vertical panels are pass-through in any direction; the canopy is a solid bounce surface from all sides. This supersedes the one-way passability and non-colliding vertical boards of ADR-0026 and ADR-0027.
5. **Rebound math is game-feel, not strict physics.** The rebound may use its own tuned computation — prescribed bounce velocities, fixed step growth for chained rebounds, direct velocity/position setting — rather than physical restitution, energy conservation or momentum reflection. Like the bomb launch in Zelda: Breath of the Wild / Tears of the Kingdom, readability and feel win when physics and gameplay disagree.

## Why not

- *Keep one-way pass-through:* passing through from below and through vertical boards removes the surface as a rebound face; the mechanic needs the canopy to answer the move instead of ignoring it.
- *Stop the jump dead on contact:* a cushion that only absorbs turns the canopy into an ordinary platform; the rebound (higher when chained) is what makes the canopy a traversal tool.

## Consequences

- `CanopyPlatform` one-way semantics and the non-colliding `CanopyBoard` (ADR-0026/0027) are replaced by solid bounce surfaces covering both tier floors and vertical panels.
- Traversal/action code needs a bounce state carried on the character: chained bounce count or ascent, single-bounce low ceiling, lateral reflection, and the cushion response on contact.
- Canopy collision is no longer direction-limited; LOD can still drop collision past the detailed radius as before.
- Rebound heights, chained-bounce growth and touch tolerance are content data; the formula may be non-physical (see decision 5).
