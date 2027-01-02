# 0027 — Tree design: canopy layers, leaf layers and tier floors

> Scope note: this layered canopy generation is now the selectable **directional defensive tree** kind per ADR-0031; the default tree is omni-directional without vertical faces.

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
     Conifer is a tall, slim tower: 21 short-stick tiers (7 six-foot layers,
     each holding 3 two-foot sub-tiers), square footprint half-side shrinking
     linearly from 2.10 m at the bottom to 0.15 m at the top; every upper tier
     sits inside the previous tier's footprint. Total height is about 3× the
     bottom width (the old 5 six-foot layers with ~3.6 m bottom radius were
     squat). Palm has no voxel
     silhouette; its leaf layer itself forms the tiers.
   - *Leaf layer* (树叶层) is generated on that surface and is species-specific:
     broadleaf uses asymmetric BSP cuts instead of a regular grid — each cut
     picks one of {0.33, 0.40, 0.60, 0.67} (a repair cut may use 0.5), starts
     with 0–1 random cuts and keeps cutting while any board exceeds a bound;
     at most 24 pieces per region (a safety cap; typical regions stay under
     10), the cut axis is random and a repair cuts along the long axis.
     12–14% small pieces are randomly omitted, plank thickness is 0.15 m, and
     vertical panels get a normal stagger of −0.45..+0.45 m. Visible-board
     bounds (measured after gap inset): minimum side 0.44 m, maximum side
     2.10 m, target aspect ratio ≤ 1.60 — no huge
     blocks and no long narrow strips such as 1:3; elongated pieces are
     randomly cut across the long axis and offset. The base edge gap is
     0.20 m via `DEFAULT_LEAF_GAP`, tunable through `LUDIFEX_CANOPY_LEAF_GAP`;
     each BSP region widens its gap randomly by 1–2× (0.20–0.40 m) so board
     spacing varies instead of being uniform. Adjacent same-plane cells merge
     with 50% probability per axis before cutting — floors into 1×2 or 2×2
     cell blocks, vertical faces along the tangent strip up to 3 cells
     (3 × 6 ft) — producing large boards and colour blocks crossing voxel
     boundaries. Conifer places 0.05 m diameter short vertical sticks (one third of the old
     0.15 m) around each tier's square perimeter: detailed LOD uses 0.15 m
     spacing (double density), keep chance 0.78, in one ring (the two-ring
     trial was too dense); sticks are 0.40 m tall — one third of the old ~1.2 m
     sticks — centred between tier floors; mid/far LOD keeps one coarser ring
     to control geometry cost; palm uses only horizontal narrow strips
     (1.2 × 0.3 m) in 2–3 stacked tiers and never vertical panels.
2. **Every multi-layer tier is a floor layer.** Horizontal separations are
   mandatory and may not be omitted, including those hidden inside the canopy
   between stacked layers. Every layer cell gets discrete horizontal boards on
   its top face: asymmetric BSP cuts in detailed mode (adjacent cells merge
   with 50% probability per axis into 1×2 or 2×2 cell blocks before cutting,
   at most 24 pieces per region,
   varied large/small boards under the same visible bounds: min side 0.44 m,
   max side 2.10 m, aspect ratio ≤ 1.60, random omissions/gaps, at least one
   board per cell; no regular 2×2 or 3×3 grid). Conifer has an independent floor for
   every 2-foot sub-tier, 0.05 m thick (same as the stick diameter), with board
   edges strictly inside the stick ring (board half-extent = tier radius −
   stick diameter); other species keep 0.15 m thick horizontal boards; broadleaf floors span every
   occupied cell of the layer.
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
4. **Passability and collision.** Canopy surfaces are solid bounce faces, not one-way platforms: tier floor boards, vertical panels and conifer sticks all cushion and rebound the character and cannot be penetrated (ADR-0037). Trunks are octagonal prisms by default, thinned to realistic proportions
   (~0.20–0.34 m diameter at scale 1; the old 0.52–0.72 m square columns were
   too thick), reaching from the ground into the canopy interior and are fully
   collidable; trunks also get an inverted-hull outline. Grass, ferns, flowers,
   reeds and every other plant draw outlines too; tiny vertical pillars use a
   margin of 0.8× their thickness so 1-inch grass pillars still show a visible
   dark border. Detailed trees (within 48 m of the clearing) carry the
   collision platforms; LOD trees are visual only. Vertical leaf boards and
   horizontal floor boards keep at least one foot (1 尺, default
   `DEFAULT_TIER_CLEARANCE = 0.30 m`, tunable via
   `LUDIFEX_CANOPY_TIER_CLEARANCE`) of vertical empty space above and below:
   the vertical board region is inset so visible boards sit about one foot
   from both the upper and lower tier planes; conifer short-stick tiers use 2-foot (0.60 m) spacing with 0.40 m sticks,
   leaving 0.10 m clearance top and bottom. From below, an observer can see the
   feet of someone standing near a tier edge through the open band, and the
   tree reads as separate layers from outside.
5. **Sun, light and seasons.** The sun is fixed at a 45° elevation and only
   classifies faces into lit/shadow; passability and collision never depend on
   the sun. Canopy materials are unlit and the shadow palette is only slightly
   darker than the lit palette (about 86–88%) instead of going black. Spring is
   lighter green, summer green, autumn yellow. In winter non-conifer plants are
   leafless: they render normally (normal inverted-hull silhouette outline) but
   the green leaf faces are replaced with a white semi-transparent
   material (alpha 0.10). An invisible opaque depth material supplies depth, so
   the normal outline hull draws only the silhouette stroke against the
   background instead of dark back faces filling the whole tree. Horizontal
   floor boards keep an opaque white surface (alpha 1.0) in default snow
   weather and keep their opaque outline shell; clear/rain winter turns horizontal
   floor boards into hollow contour shells; pines stay evergreen green all year. The same winter rule applies to all understory plants because every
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
8. **Broadleaf canopy height zones.** Most broadleaf canopies sit high (canopy
   bottom about 4 m above ground); a low grove adjacent to the camp (12 m
   radius centred 9 m outside the clearing on the gate side) lets its broadleaf
   canopies reach the ground.
9. **Camera line-of-sight transparency.** When a tree canopy, trunk, built
   structure or non-protagonist animal lies between the camera and the
   protagonist, it switches to a translucent material (shared for canopy parts,
   cached clones for character/animal materials). This affects presentation
   only, never collision or world state, and restores opacity when the sight
   line clears.
10. **Horizontal floor boards and season opacity.** Canopy horizontal floor
    boards live in separate meshes and are unaffected by camera line-of-sight
    fade. Outside winter they use opaque material (`AlphaMode::Opaque`, alpha
    1). In winter snow (default) snow boards use near-opaque white (alpha 0.90);
    in winter clear/rain they render as a near-transparent white haze
    (`winter_floor` + `winter_leaf` StandardMaterial) with the normal silhouette
    outline (`outline_winter`) backed by invisible `WinterDepthMaterial`. A player deep inside a tree cannot look down
    through the floor at players below, avoiding a one-sided fight where the
    lower player is only hit without a way to strike back; from inside, the
    sequence of opaque platforms reads clearly.
11. **Weather.** A `Weather` resource has `Clear`, `Rain` and `Snow`, defaulting
    to `Snow` (overridable with `LUDIFEX_WEATHER`). The console command
    `weather clear|rain|snow` (also `set weather ...`, with `晴`/`雨`/`雪`
    aliases) switches it. Weather combines with season for winter appearance:
    winter snow keeps opaque white horizontal boards (alpha 1.0); winter
    clear or rain renders horizontal boards with the near-transparent white
    haze and normal outline silhouette; vertical
    leaves of non-conifers render normally (outline hull) with near-transparent
    white faces (alpha 0.10) in winter regardless of weather; horizontal floor
    boards keep an outline in snow too. Season and weather are
    closed enums, not extension traits: external extension is not needed, only
    the combination rules change often, so visibility lives in one pure policy
    `canopy_look(season, weather, kind) -> CanopyLook` shared by `spawn_canopy`
    and `apply_canopy_season`. Winter leaf faces use a plain white semi-transparent StandardMaterial (alpha
    0.10, Blend, no depth write) plus an invisible opaque `WinterDepthMaterial`
    (`winter_depth.wgsl`, color write mask empty, opaque-phase depth write) and a
    transparent-phase alpha=1 `outline_winter`; snow floors use opaque white `floor_snow`
    (alpha 1.0) with the regular opaque `outline` shell; clear/rain floors use the `winter_floor` haze
    mesh and `outline_winter`.

## Why not

- *Solid continuous slabs per tier:* fast and safe, but remove the jump/fall
  gameplay and make internal traversal a trivial highway; big holes and uneven
  boards are the point.
- *Omitting hidden internal horizontal separations:* saves geometry but makes a
  multi-layer canopy a hollow vertical shaft instead of stacked floors, so the
  player cannot treat tiers as walkable levels.
- *Fixed 2×2 / 3×3 grids:* uniform sub-panels read as a mechanical square
  grid, missing the Mondrian-like tension of mixed large/small pieces; BSP
  plus cross-cell merging keeps the piece-count budget while producing
  varied boards.
- *Keeping oversized blocks or 1:3+ narrow strips:* huge boards block sight
  lines, and narrow strips look like fence bars; visible bounds (max side
  2.10 m, target aspect ≤ 1.60, min side 0.44 m) plus repair cuts along the
  long axis (prefer 0.5 when valid) constrain both; the bounds are doubled
  from the earlier 0.22/1.05 m so boards read twice as large under the
  doubled layer height; regression allows a worst
  observed aspect ≤ 2.5.
- *Rotating vertical boards in geometry:* vertical boards do not collide, but
  rotation would complicate AABB overlap rejection, single-face LOD and
  outline/border meshes; polarized BSP aspect ratios plus wider normal stagger
  remove the rigidity while keeping the axis-aligned pipeline.
- *Making every floor a single flat plane:* simple, but contradicts the intent
  that boards are discrete, uneven and occasionally missing; some gaps should
  require a jump or a fall.
- *Letting conifer floor boards extend past the stick ring:* boards now stay
  strictly inside the stick ring; overhanging platforms looked too wide from
  below.
- *Using PBR lighting for the fake lit/shadow split:* double shading turns
  shadow faces black; deterministic unlit palettes give the desired slight
  difference.
- *Per-tree detailed geometry everywhere:* hundreds of extra boards per tree
  over ~1700 trees make startup impractical; species-idiom far LOD keeps the
  visual language at bounded cost.

## Consequences

- `crates/ludifex-app/src/canopy.rs`: `bsp_rects` implements constrained
  asymmetric splitting (ratios, bounds, repair cuts, at most 24 pieces);
  `merge_floor_cells` implements per-axis 50% cross-cell merging into 1×2 /
  2×2 floor blocks (vertical faces merge up to 3 tangent cells); `region_gap`
  widens each region's gap randomly 1–2×; `push_floor_panels`
  generates uneven discrete tier boards; `make_big_hole` implements the 32%
  clustered big-hole rule; `generate_broadleaf`, `generate_conifer` and
  `generate_palm` implement the three leaf idioms; `leaf_gap()` and
  `tier_clearance()` read `LUDIFEX_CANOPY_LEAF_GAP` and
  `LUDIFEX_CANOPY_TIER_CLEARANCE`; supports are derived from horizontal floor
  boards so each board is its own bounce surface and holes are real gaps.
- Regression tests cover layer connectivity, species leaf styles, mandatory
  horizontal floors on both detailed and far layouts, clustered big holes that
  always leave part of the layer solid, BSP size/aspect bounds, one-foot
  vertical edge clearance, doubled default gap and opaque floor materials
  (app 52 tests, bevy plugin 35).
- ADR-0026 remains the platform-mechanics ruling; canopy collision is a solid bounce surface in all directions (ADR-0037), and this ADR is the consolidated tree-design ruling, taking precedence where they overlap.
- Known limits: no ground-reachability guarantee for every board, no
  line-of-sight AI; building fade currently treats all built structures as one
  mesh group.
