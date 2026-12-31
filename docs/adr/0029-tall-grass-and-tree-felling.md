# 0029 — Tall hiding grass and tree felling destruction

Status: Accepted 2026-12-31

## Context

Trees were both too dense and indestructible: the vegetation scatter packed
about 1739 trees onto the 128 m dev map, and there was no way for chopping or
a shockwave to remove a tree. The existing grass was short (0.18–0.44 m), so it
could not conceal a standing character. Tree destruction needs both collision
cleanup and a readable presentation: the trunk should fly away or vanish and
the layered canopy should break into small blocks that dissipate.

## Decision

1. **Tall grass is its own vegetation kind.** `VegetationKind::TallGrass`
   uses the same 1-inch square pillars as `GrassTuft`, but a denser, wider
   cluster (22×22 jittered grid, ~0.05 m spacing, heights 1.95–2.50 m before
   instance scale) so a 1.75 m character can step inside and be hidden
   physically by the opaque pillars and outlines. Sides stay pass-through and
   the top is a one-way support, matching ordinary grass. A few clumps are
   guaranteed around the clearing; map scatter adds occasional clumps (a
   separate sparse gate keeps the larger meshes from flooding the scene).
2. **Trees are thinned independently of understory.** `scatter_vegetation`
   uses separate rolls for kind selection and density, applies an extra tree
   gate, and leaves Reed/Fern/Flower/Grass/TallGrass untouched. On the dev map
   seed 2026 this yields about 569 trees (down from about 1739) while keeping
   the understory varied; the result stays deterministic.
3. **Felling is a first-class request.** `TreeRequests` queues
   `Chop { origin, direction, range }` and `Shockwave { origin, radius }`.
   Every tree scene records its trunk collision box and detailed canopy
   platforms in `TreeCollisions`; felling marks the record dead and rebuilds
   `LudifexObstacles.static_boxes` / `canopy_platforms` from the alive records,
   so a felled tree leaves no phantom trunk or platforms even when trees
   overlap. The console provides `tree chop [range]` and
   `tree shockwave [radius]` for verification; future melee and shockwave
   gameplay queue the same requests.
4. **Trunk outcome depends on the cause.** Chopping makes the trunk disappear
   and turns it into timber: two grounded log pieces lie at the tree base on
   the ground. A strong shockwave launches the trunk away from the blast along
   the radial force through its centre of mass, adds upward velocity, spins it
   and lets gravity carry it on a parabolic arc (about 3.2 s). The canopy root
   and its children are despawned after the debris burst is spawned.
5. **Canopy decomposes into small cubes.** Debris samples the canopy piece
   volume (volume-weighted, bounded to 24–140 cubes per tree, 0.16–0.32 m
   edge) and emits leaf-palette cubes that fly radially outward and up, spin,
   drift, and shrink to nothing over 0.9–1.8 s. This uses the shared centred
   cube mesh and existing season leaf materials instead of one bespoke
   disintegration mesh per tree.

## Why not

- *Keep the old tree density and only delete a few:* the user experience was
  already a wall of canopies; a separate tree gate keeps understory rules
  intact while making the forest readable.
- *Hide the tree visually but leave its collision:* walking into invisible
  trunks or standing on vanished platforms is a bug; per-tree collision
  records make removal exact.
- *Dissolve the whole canopy mesh with an alpha shader:* the canopy is already
  a set of small planks/sticks; sampling them into cubes reads as physical
  decomposition and reuses existing materials without a new material system.
- *One fixed trunk outcome for both causes:* chopping converts the trunk into
  timber placed on the ground while a strong shockwave launches the trunk on a
  parabolic trajectory along its impact force; both behaviors are available
  through the cause.

## Consequences

- New `crates/ludifex-app/src/tree_lifecycle.rs` owns tree lifecycle
  components, request queue, collision rebuild, debris sampling/animation and
  flying trunks. `grass.rs` adds `GrassCluster::generate_tall`; `heightmap.rs`
  adds `VegetationKind::TallGrass` and the sparse tree scatter.
- App tests cover tall clump dimensions/density, deterministic debris bounds,
  chop/shockwave collision cleanup and chunk-free debris spawns; the window app
  starts with the new vegetation.
