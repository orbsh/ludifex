# 0027 — Tree design: canopy layers, leaf layers and tier floors

Status: Accepted 2026-12-31

## Context

Trees are both scenery and traversable vertical terrain. The earlier canopy
notes grew piecemeal (ADR-0026 collected platform mechanics, panel styles,
seasons and occlusion), mixing the silhouette, the leaf style and the rules
for moving inside the tree. The design needs one consolidated ruling. Players
must be able to enter the canopy, climb tiers and cross it, but doing so should
not be a flat, frictionless highway: floor boards are uneven, gaps need jumps
and large random holes can drop a walker to a lower tier.

## Decision

1. **Two layers: canopy silhouette and leaf layer.**
   - *Canopy layer* (树冠层) is the multi-layer silhouette. Broadleaf is a
     cotton-ball shape: 3–5 connected random layers of 6-foot cube cells.
     Conifer is a tower: regular square rings in half-cube coordinates whose
     radius shrinks by half a cube per layer (constant `CONIFER_SLOPE_HALF`,
     default 0.5 cube), ending in a single-cell top. Palm has no voxel
     silhouette; its leaf layer itself forms the tiers.
   - *Leaf layer* (树叶层) is generated on that surface and is species-specific:
     broadleaf uses asymmetric BSP cuts instead of a regular grid — each cut
     picks one of {0.33, 0.40, 0.60, 0.67}, 1–4 cuts per face/region, at most 6
     pieces per region, minimum region dimension 0.24 m, stopping by area;
     12–14% small pieces are randomly omitted, gaps are 0.05 m, plank thickness
     is 0.15 m, vertical panels get a wider normal stagger of −0.45..+0.45 m,
     and the cut axis prefers the tangent direction (65%) for tall narrow
     strips around 1:3. Adjacent same-plane cells merge with 20% probability
     into a width-doubled region before cutting, producing large colour blocks
     crossing voxel boundaries. Conifer fills its ring cells with randomly
     staggered 1/2-foot square vertical sticks at random density (at least one
     per cell in detailed mode); palm uses only horizontal narrow strips
     (1.2 × 0.3 m) in 2–3 stacked tiers and never vertical panels.
2. **Every multi-layer tier is a floor layer.** Horizontal separations are
   mandatory and may not be omitted, including those hidden inside the canopy
   between stacked layers. Every layer cell gets discrete horizontal boards on
   its top face: asymmetric BSP cuts in detailed mode (adjacent cells may
   merge with 20% probability before cutting, at most 6 pieces per region,
   varied large/small boards, random omissions/gaps, at least one board per
   cell; no regular 2×2 or 3×3 grid). Conifer tier floors span the whole square
   tier footprint (including cells inside the stick ring), not just the ring;
   broadleaf floors span every occupied cell of the layer.
3. **Tier floors are deliberately uneven and can have big holes.**
   - Board tops are staggered in 0.15 m steps over −0.30..+0.30 m, so adjacent
     boards differ by up to 0.60 m and some steps require a jump. Boards are
     flat plates at their own height, not a single planar sheet per layer.
   - Leaf generation includes a random big-hole rule. With probability 0.32
     per floor layer (`FLOOR_HOLE_CHANCE`) one cell is chosen and all floor
     boards in cells within a one-cube Chebyshev radius (up to 3 × 3 cells) are
     omitted. A hole never deletes the whole layer (at least one solid floor
     cell remains).
   - These rules exist to slow rapid movement inside the tree: a walker must
     jump on uneven boards, detour around or risk falling through big holes to
     a lower tier or the ground. They are an intended gameplay constraint, not
     a defect to smooth away.
4. **Passability and collision.** Tier floor boards are one-way platforms:
   solid from above, passable upward from below. Vertical panels and conifer
   sticks are passable in all directions and only occlude sight. Trunks are
   square prisms reaching from the ground into the canopy interior and are
   fully collidable. Detailed trees (within 48 m of the clearing) carry the
   collision platforms; LOD trees are visual only.
5. **Sun, light and seasons.** The sun is fixed at a 45° elevation and only
   classifies faces into lit/shadow; passability and collision never depend on
   the sun. Canopy materials are unlit and the shadow palette is only slightly
   darker than the lit palette (about 86–88%) instead of going black. Spring is
   lighter green, summer green, autumn yellow. In winter non-conifer plants are
   leafless: all face and outline-hull meshes are hidden (pure transparent)
   and only the dark border edge lines remain; pines stay evergreen green all
   year. The same winter rule applies to all understory plants because every
   map plant now uses the block layout and the same material system. Ground
   receives the same seasonal tint. Console `set season 1|2|3|4` switches it.
6. **Overlap is not resolved.** Canopies are drawn as generated and may
   interpenetrate; there is no cross-tree carving, global ordering or
   consistency requirement.
7. **LOD keeps each species idiom without cube silhouettes.** Near trees
   (within 48 m) use detailed leaf geometry and floor boards. Middle-distance
   trees reduce every leaf plank to a single zero-thickness face (both-sided
   material, no outline hull). Trees beyond 90 m show only the first random
   silhouette layer with single-face planks. There is no blob-crown fallback.
8. **Camera line-of-sight transparency.** When a tree canopy, trunk, built
   structure or non-protagonist animal lies between the camera and the
   protagonist, it switches to a translucent material (shared for canopy parts,
   cached clones for character/animal materials). This affects presentation
   only, never collision or world state, and restores opacity when the sight
   line clears.

## Why not

- *Solid continuous slabs per tier:* fast and safe, but remove the jump/fall
  gameplay and make internal traversal a trivial highway; big holes and uneven
  boards are the point.
- *Omitting hidden internal horizontal separations:* saves geometry but makes a
  multi-layer canopy a hollow vertical shaft instead of stacked floors, so the
  player cannot treat tiers as walkable levels.
- *Fixed 2×2 / 3×3 grids:* uniform sub-panels read as a mechanical square
  grid, missing the Mondrian-like tension of mixed large/small pieces; BSP
  plus cross-cell merging keeps the piece-count budget while producing both
  dominant platforms and narrow strips.
- *Rotating vertical boards in geometry:* vertical boards do not collide, but
  rotation would complicate AABB overlap rejection, single-face LOD and
  outline/border meshes; polarized BSP aspect ratios plus wider normal stagger
  remove the rigidity while keeping the axis-aligned pipeline.
- *Making every floor a single flat plane:* simple, but contradicts the intent
  that boards are discrete, uneven and occasionally missing; some gaps should
  require a jump or a fall.
- *Making conifer tier floors only the outer ring:* a ring with a hollow centre
  is not a floor; the interior hidden inside the tower needs boards too.
- *Using PBR lighting for the fake lit/shadow split:* double shading turns
  shadow faces black; deterministic unlit palettes give the desired slight
  difference.
- *Per-tree detailed geometry everywhere:* hundreds of extra boards per tree
  over ~1700 trees make startup impractical; species-idiom far LOD keeps the
  visual language at bounded cost.

## Consequences

- `crates/ludifex-app/src/canopy.rs`: `push_floor_panels` generates uneven
  discrete tier boards; `make_big_hole` implements the 32% clustered big-hole
  rule; `generate_broadleaf`, `generate_conifer` and `generate_palm` implement
  the three leaf idioms; supports are derived from horizontal floor boards so
  each board is its own one-way platform and holes are real gaps.
- Regression tests cover layer connectivity, species leaf styles, mandatory
  horizontal floors on both detailed and far layouts, and clustered big holes
  that always leave part of the layer solid (app 36 tests, bevy plugin 35).
- ADR-0026 remains the platform-mechanics ruling (one-way support,
  non-colliding vertical boards); this ADR is the consolidated tree-design
  ruling and takes precedence where they overlap.
- Known limits: no ground-reachability guarantee for every board, no
  line-of-sight AI; building fade currently treats all built structures as one
  mesh group.
