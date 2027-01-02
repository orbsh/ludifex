# PLAN

[中文版](PLAN.zh-CN.md)

Status: pre-alpha. Phase 0a and phases 0–8 are landed (`ludifex-ext`, `ludifex-op`, `ludifex-kernel`, `ludifex-eval`, `ludifex-store`, `ludifex-world`, `ludifex-bevy`, `ludifex-blender`); Phases 9a–9f, Phase 10 (performance route, ADR-0007), Phase 11 (chunk content and streaming), Phase 12 (vertical slice), Phase 13 (terrain generation), Phase 14 (keyboard/mouse input and voxel picking) and Phase 15 (window application) and Phase 16 (mesh heightfield terrain, sculpt tools, roaming camera and showcase map), Phase 17 (help overlay, config tabs and command console) and Phase 18 (induction-shaped child logic extensions) , Phase 19 (protagonist models, RPG/RTS modes and camera locks) Phase 20 (RTS mouse click and box selection) and Phase 21 (F lock hotkeys, god/game rules and lock HUD) , Phase 22 (wheel zoom, free viewport, compact crosshair HUD) , Phase 23 (movable render-to-texture viewport frame) and Phase 24 (procedural low-poly models) Phase 25 (terrain visibility) Phase 26 (CC0 wooden mannequin glTF characters) Phase 27 (algorithm-generated symmetric humanoid companions) Phase 28 (algorithm-generated wooden mannequin comparison) Phase 29 (data-driven creature spec generator: mannequin + deer) Phase 30 (humanoid on creature spec with triangle budget) and Phase 31 (modal operation modes + virtual-keyboard HUD) are landed. Every document has an English primary file and a `.zh-CN.md` Chinese twin. The design discussion lives in the wiki (`game-design-logic.md`, section 「分层可扩展引擎：参考驱动的增量建模」); rulings live in [adr/](adr/README.md). This file is the work order: phases in dependency order, each with its tasks, tests and gate. A phase does not start until the previous gate is green.

## Territory

| Crate | Responsibility | Depends on |
|---|---|---|
| `ludifex-op` | op IR, operator DAG, subtree hashes, anchors | — |
| `ludifex-kernel` | geometry backend trait, mocks, boolmesh mesh backend, mesh authoring ops (9f, feature-gated) | `ludifex-op` |
| `ludifex-eval` | evaluator, cache (subtree hash × kernel version), call accounting, preview tolerance | `ludifex-op`, `ludifex-kernel` |
| `ludifex-store` | forest rows, chunk deltas, checkpoints in okm | `ludifex-op` |
| `ludifex-world` | trees, root origins, authority, references, commands, chunk state, command envelope, scoped rule sources, reaction table, write domains | `ludifex-op`, `ludifex-eval`, `ludifex-store` |
| `ludifex-ext` | module manifests, selection resolution, kernel schedule sets, command outbox and snapshot handles, content pack contract, tick counter | Bevy |
| `ludifex-bevy` | Bevy plugin: components, async evaluation, mesh and collider swap, authoritative tick chain, preview entities | `ludifex-op`, `ludifex-kernel`, `ludifex-eval`, `ludifex-world`, `ludifex-ext`, Bevy, avian3d |
| `ludifex-blender` | glTF import with anchor extras, publish semantics | `ludifex-world` |
| `ludifex-logic` | Wasm logic extension host: snapshot in, batched command envelopes out, fuel budget | `ludifex-world`, `ludifex-ext`, wasmtime |

Conventions taken from the sibling workspaces: edition 2024, rust-version 1.97 (Bevy 0.20.1 needs 1.97.1), `unsafe_code = "forbid"`, `clippy::all = "warn"`, `thiserror` for errors, one gate script at `scripts/gate.nu`.

## Facts pinned before coding (2026-12-16)

- okm is the storage engine; dependency form `okm-core = { git = "https://github.com/orbsh/okm", branch = "main", features = ["fjall", "schema-serde"] }`. Key fields are fixed width; open names resolve through registry tables (see krystallizer's `mem-core` for the pattern).
- Kernel candidates and licences are in ADR-0005. First mesh backend: boolmesh 0.2.3 (MPL-2.0, manifold input). First authoring backend (later): brepkit or monstertruck per the licence decision.
- Bevy 0.20.1 (`default-features = false`, feature `std`) is pinned at Phase 0a; avian3d 0.8.0 declares `bevy ^0.20`, so the pair is recorded now (ADR-0006).

## Phase 0a — module extension architecture on Bevy (`crates/ludifex-ext`) — landed 2026-12-19

Taken ahead of P0 by the 2026-12-19 ruling (ADR-0006). Files: `Cargo.toml`, `crates/ludifex-ext/{Cargo.toml,src/{lib,manifest,registry,schedule}.rs}`, `crates/ludifex-ext/tests/{modules,schedule}.rs`, `scripts/gate.nu`.

- [x] 0a.1 Workspace manifest with `ludifex-ext`, edition 2024, rust-version 1.97, lints, `bevy 0.20.1` and `thiserror 2`; gate script `scripts/gate.nu` (tests, then clippy `-D warnings`).
- [x] 0a.2 `ModuleManifest { id, version, requires }`, `ModuleId`, and the `Module` trait (manifest + `build(&self, app)`).
- [x] 0a.3 `ModuleRegistry` / `ModuleSet` / `resolve` / `apply`: closure over `requires`, dependency-first order with lexical tie-break, unknown module / missing requirement / cycle refused before install, duplicate id refused.
- [x] 0a.4 Kernel schedule contract: `LudifexSet::{Emit, Apply, Publish}` chained in `FixedUpdate`, `CommandOut<C>` outbox, `Snapshot<S>` read handle.
- [x] 0a.5 Tests: 7 registry tests (selection, dependency order, order independence, unknown module, missing requirement, cycle, duplicate) and 3 schedule tests (command applied and published in the tick, set order, reader sees published snapshot).

Gate: `cargo test -p ludifex-ext` (10 passed).
Commit: `feat(ext): module manifests, selection resolution and kernel schedule sets`.

## Phase 0 — workspace and gate — landed 2026-12-28

Files: `Cargo.toml`, `crates/ludifex-{op,kernel,eval,store,world}/{Cargo.toml,src/lib.rs}`, `scripts/gate.nu`.

- [x] 0.1 Workspace manifest: add the five P0 crate stubs as members beside `ludifex-ext`, `workspace.package.version = "0.0.0"`, `edition = "2024"`, `rust-version = "1.97"`, lints `unsafe_code = "forbid"`, `clippy::all = "warn"`; `[workspace.dependencies]` already carries `bevy = "0.20.1"` and `thiserror = "2"`; add `serde = { version = "1", features = ["derive"] }` and `blake3 = "1"` when the first crate uses them (`blake3 = "1"` added at Phase 1; `serde` not yet used).
- [x] 0.2 Five crate stubs. Each `lib.rs` opens with one sentence stating the crate's responsibility from Territory (no empty placeholder docs).
- [x] 0.3 `scripts/gate.nu`: run `cargo test --workspace`, then `cargo clippy --workspace --all-targets -- -D warnings`; print `all gates passed` at the end and fail on the first red.

Gate: `nu scripts/gate.nu` exits 0 with `all gates passed`.
Commit: `chore: workspace skeleton, five crates, gate script`.

## Phase 1 — op IR and the operator DAG (`crates/ludifex-op`) — landed 2026-12-28

Files: `src/id.rs`, `src/op.rs`, `src/dag.rs`, `tests/dag.rs`.

- [x] 1.1 `NodeId(pub u64)`, `SubtreeHash(pub [u8; 32])`; canonical hash: blake3 over op tag, parameters as little-endian `f64::to_bits`, then input hashes in order.
- [x] 1.2 `Op` with the first slice of the kernel vocabulary:

```rust
pub enum Primitive { Box { size: [f64; 3] }, Cylinder { radius: f64, height: f64 }, Sphere { radius: f64 } }
pub enum BoolOp { Union, Cut, Intersect }
pub enum Op {
    Primitive(Primitive),
    Boolean { op: BoolOp, a: NodeId, b: NodeId },
    Extrude { base: NodeId, distance: f64 },
    Revolve { profile: NodeId, axis: Axis, angle: f64 },
    Sweep { profile: NodeId, path: NodeId },
    Loft { sections: Vec<NodeId> },
    Shell { solid: NodeId, thickness: f64, open: Vec<String> },
    Offset { solid: NodeId, distance: f64 },
    Section { solid: NodeId, plane: Plane },
    Decor(Decor),
}
```
Pipe and helix are path constructors on `Sweep` (helix generated from axis/pitch/turns), not new variants. Fillet, chamfer and draft do not exist in this enum (ADR-0005).
- [x] 1.3 `Dag`:

```rust
impl Dag {
    pub fn append(&mut self, op: Op) -> Result<NodeId, OpError>;
    pub fn edit(&mut self, id: NodeId, op: Op) -> Result<(), OpError>;
    pub fn node(&self, id: NodeId) -> Option<&Node>;
    pub fn hash(&self, id: NodeId) -> SubtreeHash;
    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId>; // excludes id, topological order
    pub fn parents(&self, id: NodeId) -> &[NodeId];
}
```
`Dag` carries a reverse index (`child → parents`) updated on append and edit. A decoration node is never accepted as a shape input; any op naming a missing node is refused.
- [x] 1.4 Tests (`tests/dag.rs`):
  - `an_op_that_names_a_missing_node_is_refused`
  - `a_hash_changes_when_any_parameter_in_the_subtree_changes`
  - `appending_a_leaf_leaves_every_existing_hash_unchanged`
  - `a_two_input_op_hashes_both_inputs_in_order`
  - `an_edit_reaches_each_ancestor_once_and_no_unrelated_node`
  - `a_decoration_is_not_a_shape_input`
  - `an_edit_that_would_form_a_cycle_is_refused` (added with the implementation; `edit` refuses an input that is the node itself or one of its ancestors)

Gate: `cargo test -p ludifex-op` (7 passed).
Commit: `feat(op): op IR and the operator DAG with subtree hashes`.

## Phase 2 — kernel seam, mock backend, first mesh backend (`crates/ludifex-kernel`) — landed 2026-12-28

Files: `src/backend.rs`, `src/shape.rs`, `src/testing.rs`, `src/mesh.rs`, `tests/backend.rs`.

- [x] 2.1 Data types: `KernelVersion(pub String)`, `Measure { bounds: Bounds, volume: f64, area: f64, centroid: [f64; 3] }`, `Mesh { positions: Vec<[f32; 3]>, indices: Vec<[u32; 3]> }`, `Profile2D`, `KernelError` (`thiserror`), with explicit variants for `NonManifoldInput` and `BackendUnavailable`.
- [x] 2.2 The seam (one method per kept op, nothing for fillet/chamfer/draft):

```rust
pub trait GeometryBackend: Send + Sync {
    type Shape: Clone + Send + Sync;
    fn version(&self) -> KernelVersion;
    fn primitive(&self, p: &Primitive) -> Result<Self::Shape, KernelError>;
    fn boolean(&self, op: BoolOp, a: &Self::Shape, b: &Self::Shape) -> Result<Self::Shape, KernelError>;
    fn extrude(&self, base: &Self::Shape, distance: f64) -> Result<Self::Shape, KernelError>;
    fn revolve(&self, profile: &Self::Shape, axis: &Axis, angle: f64) -> Result<Self::Shape, KernelError>;
    fn sweep(&self, profile: &Self::Shape, path: &Self::Shape) -> Result<Self::Shape, KernelError>;
    fn loft(&self, sections: &[Self::Shape]) -> Result<Self::Shape, KernelError>;
    fn shell(&self, solid: &Self::Shape, thickness: f64, open: &[String]) -> Result<Self::Shape, KernelError>;
    fn offset(&self, solid: &Self::Shape, distance: f64) -> Result<Self::Shape, KernelError>;
    fn section(&self, solid: &Self::Shape, plane: &Plane) -> Result<Profile2D, KernelError>;
    fn measure(&self, shape: &Self::Shape) -> Measure;
    fn tessellate(&self, shape: &Self::Shape, tolerance: f64) -> Result<Mesh, KernelError>;
}
```
The associated `Shape` keeps backend handles opaque and keeps the IR free of backend types.
- [x] 2.3 `MockBackend` in `src/testing.rs`: shapes are tags; every call appends a `Call { op: &'static str }` to a shared log so evaluation counts are assertable. A `fail_next` switch produces a `KernelError` once. `measure` and `tessellate` are logged too; only the `Result`-returning calls can fail.
- [x] 2.4 Tests: `the_mock_backend_records_one_call_per_primitive`; `a_failing_mock_call_returns_the_backend_error_without_panicking`.

Gate: `cargo test -p ludifex-kernel` (2 passed).
Commit: `feat(kernel): GeometryBackend seam and mock backend`.

## Phase 2.5 — boolmesh adapter (`crates/ludifex-kernel`, feature `mesh-backend`) — landed 2026-12-28

- [x] 2.5.1 `MeshBackend` behind `#[cfg(feature = "mesh-backend")]`; dependency `boolmesh` (MPL-2.0). Primitives tessellated; `boolean` maps Union/Cut/Intersect; non-manifold input returns `KernelError::NonManifoldInput` by name; `version()` is `"mesh-backend/boolmesh-<ver>"`.
- [x] 2.5.2 Tests: `a_box_cut_by_a_cylinder_reduces_volume_by_the_expected_fraction` (compare `measure().volume` against `a*b*c − π r² h` with a tolerance, on a through-cut), `a_non_manifold_input_is_refused_by_name`.
- [x] 2.5.3 Any unsupported op (loft, shell, revolve) answers `KernelError::BackendUnavailable` with its op name; that is the gate for adding a second backend. (Extrude, sweep, offset and section answer the same way; all seven are covered by `an_unsupported_op_is_refused_by_name`.)

Gate: `cargo test -p ludifex-kernel --features mesh-backend` (5 passed).
Commit: `feat(kernel): boolmesh adapter behind the mesh-backend feature`.

## Phase 3 — evaluator (`crates/ludifex-eval`) — landed 2026-12-28

Files: `src/lib.rs`, `tests/eval.rs`.

- [x] 3.1 `CacheKey { subtree: SubtreeHash, kernel: KernelVersion }`; `Evaluator<B: GeometryBackend>` owns `HashMap<CacheKey, Arc<B::Shape>>` plus a capacity and oldest-first eviction.
- [x] 3.2 `pub fn eval(&mut self, dag: &Dag, root: NodeId) -> Result<EvalOutput<B::Shape>, EvalError>`: resolve inputs recursively, hash the node, hit the cache by (hash, version), else call the backend once and insert. `EvalOutput` is `Shape(Arc<B::Shape>) | Profile(Profile2D) | Decor(Decor)`: decorations never reach the backend, and a section yields a `Profile2D` (not cached yet, and feeding one to a shape op is `EvalError::NotAShape`).
- [x] 3.3 Invalidation is by hash: an edit changes the edited node's hash and every ancestor's, so stale keys become unreachable; no explicit invalidate call exists. Eviction bounds memory.
- [x] 3.4 Tests, counting MockBackend calls (`MockBackend::set_version` added for the version test):
  - `appending_a_leaf_evaluates_only_the_leaf` (1 new call regardless of depth)
  - `editing_a_leaf_re_evaluates_the_leaf_and_every_ancestor_once` (call count == depth)
  - `two_roots_sharing_a_subtree_evaluate_it_once`
  - `a_kernel_version_change_misses_the_whole_cache`
  - `a_decoration_node_never_calls_the_backend`
  - `eviction_drops_records_without_changing_answers`

Gate: `cargo test -p ludifex-eval` (6 passed).
Commit: `feat(eval): evaluator keyed by subtree hash and kernel version`.

## Phase 4 — forest store in okm (`crates/ludifex-store`) — landed 2026-12-28

Files: `src/lib.rs`, `src/rows.rs`, `src/store.rs`, `tests/store.rs`.

- [x] 4.1 Rows via okm derive: `NodeRow` keyed `(tree: u64, node: u64)` with payload = op bytes + params + anchors; `TreeRow` keyed `tree: u64` with `kind: TreeKind`; `ChunkDeltaRow` keyed `(chunk: u64, seq: u64)`; `CheckpointRow` keyed `chunk: u64`. No `String` in keys (fixed width only); names live in payloads or registry tables. (Namespaces 60–64; payloads are `okm_core::Bytes`; `TreeKind` stores as a `u8` code because okm derives have no enum field type; `JournalRow` keyed by a minted `seq`.)
- [x] 4.2 `pub struct OkmStore` opened over fjall at a path; `load_tree(tree) -> Vec<NodeRow>`, `append_node(tree, node)`, `append_chunk_delta(chunk, delta)`, `fold_checkpoint(chunk, checkpoint)`, `journal()` for command rows. (Also `put_tree` / `tree_kind`, `node_count` via a key-set scan, `chunk_deltas`, `checkpoint`, and `append_command` which mints the journal seq; `fold_checkpoint` stages the checkpoint and the delta purges in one `Batch`.)
- [x] 4.3 Tests on tempdir:
  - `a_tree_round_trips_through_the_store`
  - `appending_a_node_writes_exactly_one_row` (row count from a key-set scan)
  - `folding_a_chunk_replaces_its_deltas_with_one_checkpoint`
  - `the_journal_keeps_every_command_across_a_fold`

Gate: `cargo test -p ludifex-store` (4 passed).
Commit: `feat(store): forest, chunk delta and checkpoint rows in okm`.

## Phase 5 — world: trees, roots, references, command bus (`crates/ludifex-world`) — landed 2026-12-28

Files: `src/tree.rs`, `src/root.rs`, `src/conduit.rs`, `src/command.rs`, `src/world.rs`, `tests/world.rs`.

- [x] 5.1 `TreeId(u64)`, `TreeKind { World, Item }`, `Forest { trees: BTreeMap<TreeId, Tree> }`, `Tree { kind: TreeKind, dag: Dag, origin: RootOrigin }`. (`TreeMode { Runtime, Author }` added to `Tree` for the 5.2 permission table; `origin` is `Option<RootOrigin>` until a root is spawned; `Transform` is a plain struct here — translation plus quaternion — so the crate stays free of Bevy.)
- [x] 5.2 Root origins and the permission table:

```rust
pub enum RootOrigin { WorldSeed, Recipe(BlueprintId), Author, Import }
pub enum SpawnRefusal { AuthorRootInWorld, RecipeRequired, MissingMaterial { short: f64 } }
pub fn spawn_root(world: &mut World, tree: TreeId, origin: RootOrigin, op: Op) -> Result<NodeId, SpawnRefusal>;
```
World tree accepts only `WorldSeed` (a seed is named by the world, e.g. a terrain chunk id or a harvested block); an item tree accepts `Recipe` (spends materials from the world inventory and requires the blueprint), `Author` and `Import` only when the tree's mode is author; `Author` inside the running world is `SpawnRefusal::AuthorRootInWorld`. (`SpawnRefusal` also carries `SeedRequired`, `UnknownTree` and `InvalidOp(OpError)`; recipes live in a `World` table `BlueprintId → Recipe { material, cost }`, materials in a `World` inventory keyed by `MaterialId`.)
- [x] 5.3 References and affordances:

```rust
pub struct TargetId(pub u64);
pub enum Affordance { Bearing, Walkable, Diggable, Attachable, Loftable, Sweepable, Shellable, Cuttable }
pub struct Offer { pub target: TargetId, pub kind: TargetKind, pub affords: Affordances } // bitflags
pub enum TargetKind { TerrainChunk, WallSegment, Feature { node: NodeId, name: String }, Anchor { node: NodeId, name: String } }
pub struct Reference { pub target: TargetId, pub affordance: Affordance }
```
Every op declares the affordances it consumes; a reference whose target does not offer the affordance is refused before evaluation. (`consumed_affordance(op)` maps Cut → Cuttable, Loft → Loftable, Sweep → Sweepable, Shell → Shellable; `Affordances` is a hand bitflags newtype; `World::check_reference` refuses before any DAG call.)
- [x] 5.4 Placement edge: `place_item(world, item: TreeId, at: TargetId, anchor: String, transform: Transform) -> Result<NodeId, WorldError>` appends one instance node to the world tree; `detach` removes it and leaves the item tree intact. (`Op::Instance { blueprint, anchor, translation, rotation }` added to `ludifex-op`; `Dag::remove` removes a node that nothing reads and refuses dependents; `place_item` and `detach` ride `apply`.)
- [x] 5.5 Command bus — the only mutation API:

```rust
pub enum Command {
    SpawnRoot { tree: TreeId, origin: RootOrigin, op: Op },
    EditNode { tree: TreeId, node: NodeId, op: Op },
    CutRegion { tree: TreeId, target: TargetId, region: Region }, // appends a negative node
    Attach { tree: TreeId, item: TreeId, target: TargetId, anchor: String, transform: Transform },
    Detach { tree: TreeId, node: NodeId },
    Decorate { tree: TreeId, target: TargetId, anchor: String, kind: DecorationKind },
}
pub fn apply(world: &mut World, cmd: Command) -> Result<CommandOutcome, WorldError>;
```
A snapshot is `&World`; no other function mutates the forest. (`Attach` gained `item: TreeId`; `Region` is a box size in the target's local frame; `CutRegion` appends a cutter box node plus the `Boolean Cut` node over the target's node; `Decorate` appends `Op::Decor` after checking the target's anchor name.)
- [x] 5.6 Tests:
  - `a_world_tree_refuses_an_author_root`
  - `a_workshop_root_spends_a_recipe_and_materials`
  - `a_workshop_root_without_a_recipe_is_refused`
  - `placing_an_item_adds_one_instance_node_with_transform_and_anchor`
  - `detaching_removes_the_instance_and_keeps_the_item_tree`
  - `a_reference_without_the_affordance_is_refused_before_evaluation`
  - `a_cut_appends_a_negative_node_and_keeps_the_parent`
  - `every_mutation_goes_through_apply` (module-private fields; a compile-fail doc test or a unit test asserting only `apply` touches the DAG) (compile-fail doc test on the crate root plus the unit test)

Gate: `cargo test -p ludifex-world` (8 passed + 1 compile-fail doc test).
Commit: `feat(world): trees, root origins, references and the command bus`.

## Phase 6 — chunk deltas, folding, reference strength, collider hook (`crates/ludifex-world/src/chunk.rs`) — landed 2026-12-28

- [x] 6.1 `ChunkId(u64)`, `ChunkState { base: Checkpoint, deltas: Vec<ChunkDelta> }`, `const FOLD_AFTER: usize = 32` (initial value; tuned by the numbers below). (`Checkpoint` is `{ folded: usize }` for now — baking the folded mesh lands with the evaluator wiring in Phase 7; `ChunkDelta` is `{ tree, node }`; `Offer` gained `chunk: ChunkId` because every target lives in a chunk.)
- [x] 6.2 `ColliderSink { fn rebuild(&mut self, chunk: ChunkId, mesh: &Mesh) }`; only chunks whose delta list changed call it. (`World::rebuild_dirty(sink, mesh_of) -> Vec<ChunkId>` drains the dirty set, asks `mesh_of` for each dirty chunk's mesh once and returns the chunks it rebuilt; the crate gained the `ludifex-kernel` dependency for `Mesh`.)
- [x] 6.3 Reference strength: `ReferenceStrength { Weak, Strong }`; a weak reference resolves to a resample (transform and anchor height re-read from the target) without re-evaluating the node; a strong reference invalidates the node and its ancestors. (`Command::Attach` gained `strength` (the `place_item` helper uses Strong); each placement is recorded as a `Placement { target, anchor, local, current, strength, chunk }`; `World::resolve_reference(target, anchor_position)` returns `Resolution::Resampled` (rewrites `current`, leaves the DAG hash and the chunk untouched) or `Resolution::Invalidated` (rewrites the instance node so its hash and its ancestors' hashes change, records a chunk delta); `World::journal()` keeps every applied `Command` and a fold never touches it.)
- [x] 6.4 Tests:
  - `a_cut_dirties_only_its_own_chunk`
  - `folding_happens_at_the_threshold_and_leaves_one_checkpoint`
  - `a_weak_reference_resamples_without_remeshing`
  - `only_dirty_chunks_call_the_collider_sink`
  - `the_journal_keeps_every_command_after_a_fold`
  - (plus `a_strong_reference_invalidates_and_dirties_its_chunk`)

Gate: `cargo test -p ludifex-world` (14 passed + 1 compile-fail doc test).
Commit: `feat(world): chunk deltas, folding, reference strength and collider sink`.

## Phase 7 — Bevy plugin (`crates/ludifex-bevy`) — landed 2026-12-28

- [x] 7.1 Use the pair pinned at Phase 0a (`bevy 0.20.1`, `avian3d 0.8.0`); re-read avian3d's release notes only if the lock moves, and record the pair in the commit message. (Features: bevy `bevy_log` + `bevy_asset` + `bevy_mesh` + `bevy_pbr` over the workspace `std`; avian3d `default-features = false` with `3d`, `parry-f32`, `collider-from-mesh`.)
- [x] 7.2 `LudifexPlugin`; components `LudifexTree { tree: TreeId }`, `LudifexNode { tree: TreeId, node: NodeId }`; an edit event spawns evaluation on `AsyncComputeTaskPool` and swaps `Mesh3d` + `MeshMaterial3d` when done; a `Collider::trimesh` is attached per chunk and rebuilt only for dirty chunks. (`LudifexPlugin<B: GeometryBackend + Clone>` owns a `LudifexWorld(World)` resource and a shared `Evaluator<B>`; `LudifexEdit { command, tree, node }` is the edit message — it applies the command through `ludifex_world::apply`, clones the tree's DAG (`Dag` gained `Clone`) and evaluates on `AsyncComputeTaskPool`, `poll_evaluations` watches `is_finished()` then `block_on`; the collider is `Collider::try_trimesh` built from the completed mesh for every chunk `rebuild_dirty` reports — chunk-level mesh evaluation is still the stand-in; `LudifexChunk { chunk }` marks a chunk entity; build calls `ludifex_ext::configure_kernel_schedule`.)
- [x] 7.3 Decorations spawn as child entities on anchor transforms and carry no collider by default. (A decoration node spawns `(ChildOf(node_entity), Transform::default())` — the anchor transform is the parent's — and gets no `Collider`.)
- [x] 7.4 Headless `App` tests: `an_edit_swaps_one_mesh_and_rebuilds_one_chunk_collider`; `a_decoration_child_has_no_collider`.

Gate: `cargo test -p ludifex-bevy` (2 passed).
Commit: `feat(bevy): plugin, async evaluation, chunk collider rebuild`.

## Phase 8 — Blender bridge (`crates/ludifex-blender`) — landed 2026-12-28

- [x] 8.1 glTF import (`gltf` crate): a node with `extras.ludifex.anchors` becomes an `Import`-origin tree with anchors; `extras.ludifex.role = "anchor"` names sockets. Fixture under `assets/`. (`import_gltf(world, bytes) -> Result<TreeId, ImportError>` creates a new author-mode Item tree; the anchors array entries are `{ name, translation?, rotation? }`; an anchor-role node contributes an anchor named by the node name with the node's decomposed transform; duplicate anchor names are refused. `ludifex-world` gained `Anchor { name, transform }` on `Tree` (`anchors()`, `anchor(name)`), `Dag::nodes()`, `Command::PublishAnchors { tree, anchors }` with `CommandOutcome::Published(PublishReport)` (outcome is no longer `Copy`), `WorldError::NotAuthorMode`, `Degradation::AnchorRemoved { tree, node, anchor }` and `PublishReport { kept, dropped }`; a publish refuses a non-item or non-author tree, sets origin `Import`, and drops instances whose anchor name disappeared through its placement and chunk delta. Fixtures: `crates/ludifex-blender/assets/vehicle.gltf`, `vehicle-v2.gltf`.)
- [x] 8.2 Publish: importing a new version reuses the tree, migrates instance nodes by anchor name, and drops instances whose anchor disappeared with a stated degradation record. (`republish_gltf(world, tree, bytes) -> Result<PublishReport, ImportError>` rides `Command::PublishAnchors`.)
- [x] 8.3 Tests: `a_gltf_import_creates_an_import_tree_with_its_anchors`; `a_republish_keeps_instances_whose_anchor_survived`; `a_removed_anchor_produces_a_degradation_record`; (plus `a_runtime_tree_refuses_a_publish`).

Gate: `cargo test -p ludifex-blender` (4 passed).
Commit: `feat(blender): glTF import with anchors and publish migration`.

## Phase 9 — rules, logic host, tick authority, preview, second backend (landed 9a–9f 2026-12-28)

Order: 9a → 9b → 9c → 9d → 9e; 9f is licence-gated and independent after 9b. Each sub-phase has its own gate and commit.

### Phase 9a — command envelope (`crates/ludifex-world/src/envelope.rs`) — landed 2026-12-28

- [x] 9a.1 `ClientId(pub u64)` and `Envelope { issuer: ClientId, command: Command }`; `serde` derives on the wire types (`Op`, `Primitive`, `BoolOp`, `Axis`, `Plane`, `Decor`, `Instance`, `Transform`, `Anchor`, `Region`, `DecorationKind`, `ReferenceStrength`, `Command`, plus the ids and `RootOrigin` they carry); workspace deps `serde = { version = "1", features = ["derive"] }` and `postcard = { version = "1", default-features = false, features = ["use-std"] }` (resolved 1.2.0).
- [x] 9a.2 `encode_envelope(&Envelope) -> Vec<u8>` / `decode_envelope(&[u8]) -> Result<Envelope, EnvelopeError>`: 4-byte magic `LDFX`, `u16` protocol version = 1, postcard payload; `EnvelopeError::{Malformed, UnknownVersion(u16)}`; enum variant order of the wire types is append-only (stated in the module doc). Decode refuses a short header, bad magic, any version other than 1, a truncated payload and trailing bytes.
- [x] 9a.3 The journal is stored and read as envelopes: `OkmStore::append_command` takes `&[u8]`; `World::journal()` yields `Envelope` records (issuer `ClientId::LOCAL` = `ClientId(0)` for local `apply`); replay decodes each row and re-applies in order. (`ludifex-world` gained dev-deps `ludifex-store` and `tempfile` for the journal row test.)
- [x] 9a.4 Tests: `every_command_variant_round_trips_through_the_envelope`; `an_unknown_envelope_version_is_refused`; `a_journal_row_decodes_back_to_the_applied_envelope`; `replaying_the_journal_reproduces_the_snapshot`.

Gate: `cargo test -p ludifex-world` (4 envelope + 14 world + 1 compile-fail; `ludifex-store` 4 passed with `&[u8]`).
Commit: `feat(world): versioned command envelope on the journal wire`.

### Phase 9b — field and tag queries, scoped rule sources, reaction table (`crates/ludifex-world/src/{scope.rs,reaction.rs}`) — landed 2026-12-28

- [x] 9b.1 `Tag(String)`, `Tags` (set), `ScopeId(pub u64)`, `ScopeKind { Plot, Domain }`, `Scope { kind, volume: Aabb, tags: Tags, modules: Vec<ModuleName> }`, `Aabb { min: [f64; 3], max: [f64; 3] }`; `ModuleName(pub String)` in world (ext's `ModuleId` converts at the boundary); commands `AddScope { scope }` → `CommandOutcome::ScopeAdded(ScopeId)`, `MoveScope { scope, offset: [f64; 3] }` → `ScopeMoved`, `RemoveScope { scope }` → `ScopeRemoved` (unknown id is `WorldError::UnknownScope`); `CommandOutcome` dropped `Eq` because `Acted` carries `f64` modifiers.
- [x] 9b.2 Field and tag query service: `World::scopes_at(point: [f64; 3]) -> Vec<ScopeId>`, `World::tags_at(point) -> Tags` (union of the scopes containing the point), `World::scope(id)`, plus `set_reaction_table` / `reaction_table` (content data loaded like recipes and offers).
- [x] 9b.3 Reaction table (data, loaded from a content pack): `Reaction { Allow, Deny, Modify { stat: String, delta: f64 }, Suppress { tag: Tag } }`, `EvaluationPoint { Actor, Target, Both }`, `Rule { action: Tag, source: Tag, at: EvaluationPoint, reaction: Reaction }`, `ReactionTable { rows: Vec<Rule> }`; counter rules are explicit `Suppress` rows (a suppressed `source` tag stops being a rule source — no hidden priority numbers); modifiers stack in table order. The stand-in `Act` samples one point, so every `EvaluationPoint` resolves to it; `Modify` rows produce `Modifier { stat, delta }` and `Verdict { modifiers }`.
- [x] 9b.4 One evaluation point in `apply`'s authority check: `Command::Act { at: [f64; 3], tags: Tags, module: ModuleName }` (stand-in for module commands until gameplay modules land) runs the module set of the scopes at the point (a scope with a non-empty module list refuses an action whose module is not listed: `WorldError::ModuleNotInScope { module }`), then reactions over every surviving scope tag — veto-first (any `Deny` wins over `Allow`/`Modify`, refused as `WorldError::ReactionDenied { action, scope_tag }`), otherwise `CommandOutcome::Acted(Verdict { modifiers: Vec<Modifier> })`. Suppress rows are collected first, then `Deny`/`Modify` rows are evaluated over the remaining tags; scopes have no anchor binding yet (a mobile domain is moved by `MoveScope`, which a content skill can issue).
- [x] 9b.5 Tests: `tags_at_is_the_union_of_scopes_at_the_point`; `an_anti_magic_scope_refuses_a_magic_action`; `veto_wins_over_a_granting_scope`; `a_suppress_rule_suppresses_the_denying_scope`; `modifiers_stack_in_table_order`; `a_scope_without_the_module_refuses_its_action`; `moving_a_scope_moves_its_refusal_boundary`; `a_plot_scope_uses_the_same_reaction_table`.

Gate: `cargo test -p ludifex-world` (8 rules + 4 envelope + 14 world + 1 compile-fail).
Commit: `feat(world): scoped rule sources, field queries and the reaction table`.

### Phase 9c — logic extension host (`crates/ludifex-logic`) and pack contract (`crates/ludifex-ext/src/pack.rs`) — landed 2026-12-28

- [x] 9c.1 Pack publish/version contract shared by content packs and logic extensions: `PackId(String)`, `PackVersion`, `VersionRange`, `PackManifest { id, version, source: String, compat: VersionRange }`, `PackRefusal { Incompatible { required, host }, Recalled, UnknownSource }`; `admit(&PackManifest, host: &PackVersion, recalled: bool) -> Result<Admitted, PackRefusal>` (recall is a registry flag, passed to `admit`; an empty source is `UnknownSource`).
- [x] 9c.2 `ludifex-logic` host on wasmtime 41.0.4 (declared 41.0.3, features `std`, `runtime`, `cranelift`, `wat`, `default-features = false`): loaded from validated Wasm via safe `Module::new` (WAT text accepted), NOT `Module::deserialize` — ruled 2026-12-28: `Module::deserialize` is `unsafe fn` and Wasmtime forbids it for untrusted input while logic extensions are player-published, so `unsafe_code = "forbid"` stays and the AOT test becomes `a_module_is_validated_before_it_loads`. The guest exports `memory` and `tick(i64)` and gets exactly two imports: `ludifex.snapshot(ptr, cap) -> i32` copies the tick's snapshot bytes into guest memory once per tick per extension (one shared `Arc<Vec<u8>>` per tick), and `ludifex.emit(ptr, len) -> i32` records a byte range in guest memory as the tick's batch of `[u32 LE len][envelope bytes]` frames (no copy: the host decodes frames in place from guest memory after the call); `TickReport.runs` records `RunStat { snapshot_reads, emit_calls }` so one call in and one batch out per extension per tick is asserted; decoded envelopes are returned to the caller, not applied by the host.
- [x] 9c.3 Limits and isolation: per-tick fuel budget (`Config::consume_fuel(true)`, `Store::set_fuel`, default 1_000_000, `with_fuel`), no epoch yet; a fuel-exhausted guest trap (`Trap::OutOfFuel`) becomes `LogicError::FuelExhausted` and the tick continues with the other extensions; another trap is `LogicError::Trap`; an import outside the two allowed ones fails the link at `add`; a malformed envelope frame is refused with `LogicError::MalformedCommand` and skipped; guest memory writes never reach world state (the host holds no world and the snapshot is copied in).
- [x] 9c.4 Tests (`crates/ludifex-logic/tests/logic.rs` builds the WAT fixtures inline): `a_tick_emits_its_commands_in_one_batch`; `a_fuel_exhausted_extension_does_not_stall_the_tick`; `an_extension_cannot_import_anything_beyond_snapshot_and_emit`; `a_malformed_command_from_an_extension_is_refused_not_trusted`; `an_extension_cannot_mutate_the_world_except_by_command`; `a_module_is_validated_before_it_loads`; `an_incompatible_pack_is_refused_at_load`; `a_recalled_pack_is_refused_at_load`; pack tests in `ludifex-ext/tests/pack.rs`: `an_incompatible_pack_version_is_refused`, `a_recalled_pack_is_refused_at_load`, `a_content_pack_and_a_logic_extension_share_the_same_manifest`, `a_pack_without_a_source_is_refused`.

Gate: `cargo test -p ludifex-logic` (8 passed) and `cargo test -p ludifex-ext` (14 passed).
Commit: `feat(logic): wasm extension host on the command bus with a shared pack contract`.

### Phase 9d — tick loop and world authority for multiplayer write domains (`crates/ludifex-ext`, `crates/ludifex-world/src/authority.rs`, `crates/ludifex-bevy`) — landed 2026-12-28

- [x] 9d.1 Tick loop: `Tick(pub u64)` advances once per kernel chain run in `LudifexSet::Apply` (installed by `configure_kernel_schedule`), and `Snapshot<S>` carries the tick number; `ludifex-bevy` installs the authoritative chain in `FixedUpdate` (Emit: the logic host ticks with the last published snapshot and pushes `CommandOut<Envelope>`; Apply: authority check and `apply_from`; Publish: replace the read-only `Snapshot<LudifexSnapshot>` the plugin exposes).
- [x] 9d.2 Write domains: `WriteDomainId(pub u64)`, `WriteDomain { owner: ClientId, trees: BTreeSet<TreeId> }`; `World::grant_write(domain)`; `apply_from(world, issuer, command)` checks the issuer owns every tree the command mutates and refuses with `WorldError::NotYourWriteDomain { issuer, tree }`; `apply(world, command)` is `apply_from(world, ClientId(0), command)` (the local issuer has full authority); envelopes keep the issuer so replay and remote clients share the path.
- [x] 9d.3 Tests: `the_tick_counter_advances_once_per_kernel_chain_run`; `a_client_cannot_mutate_a_tree_outside_its_write_domain`; `an_owner_writes_inside_its_domain`; `a_local_issuer_has_full_authority`; `an_extension_command_emitted_in_tick_n_lands_in_the_same_chain`.

Gate: `cargo test -p ludifex-world` (3 authority + 8 rules + 4 envelope + 14 world + 1 compile-fail), `cargo test -p ludifex-ext` (4 schedule + 7 modules + 4 pack), `cargo test -p ludifex-bevy` (3 passed). The plugin snapshot `LudifexSnapshot { trees, journal_len }` rides `Snapshot<LudifexSnapshot>` with the tick number and serializes through postcard as the logic-extensions snapshot bytes; `LudifexLogic` exposes the installed host (`with_logic`).
Commit: `feat(world): tick loop and write-domain authority per issuer`.

### Phase 9e — progressive preview resolution on drag (`crates/ludifex-eval`, `crates/ludifex-bevy`) — landed 2026-12-28

- [x] 9e.1 Evaluator preview policy: `Tessellation { Draft, Final(f64) }` (`Draft` uses `DRAFT_TOLERANCE = 0.25`; `Evaluator::mesh(dag, root, tessellation)` evaluates and tessellates in one call); draft evaluates against a cloned world and never writes a command, a chunk delta or a journal row. Final edit evaluation uses `Tessellation::Final(plugin tolerance)`.
- [x] 9e.2 Bevy: `LudifexPreview { tree, command, tolerance: Tessellation }` is both the message and the preview entity component: it spawns/replaces a preview entity (Mesh3d + material, no collider, no `LudifexNode`, not in the world) from a discarded `World` clone; a settled drag sends one `LudifexEdit` committing the command, `apply_edits` despawns the preview entity and the final mesh is swapped in on the node entity.
- [x] 9e.3 Tests: `a_preview_evaluates_and_writes_no_command_or_journal_row`; `a_settled_drag_commits_one_command_and_drops_the_preview`; `a_preview_entity_has_no_collider`.

Gate: `cargo test -p ludifex-eval` (8 passed) and `cargo test -p ludifex-bevy` (6 passed). `Tree`, `Forest` and `World` derive `Clone` for the preview copy; `LudifexPreview` is registered as a message and used as the preview component.
Commit: `feat(eval): draft preview tolerance and settle-to-commit in the plugin`.

### Phase 9f — mesh authoring backend and reference resolution helpers (`crates/ludifex-kernel`, `crates/ludifex-world/src/sampling.rs`) — landed 2026-12-28

- [x] 9f.1 Amend ADR-0005 (recorded 2026-12-28): the authoring backend is the mesh backend (`MeshBackend` on boolmesh, feature `mesh-backend`); no B-rep kernel or licence ruling is required. Blender glTF import stays mesh-native; B-rep backends (brepkit/monstertruck) are deferred until exact surfaces or CAD import are required. Ops the mesh backend cannot do answer `KernelError::BackendUnavailable` by name and are listed.
- [x] 9f.2 `MeshBackend` authoring ops behind `mesh-backend`: polygon profiles plus extrude/revolve/sweep/loft into closed triangle meshes; booleans stay on boolmesh; shell/offset by offsetting the mesh (angle-weighted vertex normals / least-squares incident-plane solve) and boolean cut/union for a cavity; section by plane-triangle intersection into `Profile2D`; measure from the mesh; `version()` names `mesh-backend/boolmesh-<version>`. Non-manifold inputs refuse by name (`NonManifoldInput`); unsupported ops refuse with `BackendUnavailable`.
- [x] 9f.3 Reference resolution helpers in world: `TargetSample { point: [f64; 3], normal: [f64; 3], tangent: [f64; 3] }`; `World::sample_target(target, at: [f64; 2]) -> Option<TargetSample>` for `TerrainChunk` and `WallSegment` targets (chunk/wall planes derived from the offer's chunk); `offset_2d(&TargetSample, offset: [f64; 2]) -> [f64; 3]` stays on the target plane; `WorldError::UnsampledTarget(TargetId)`.
- [x] 9f.4 Tests: kernel `an_extruded_box_measures_its_volume`; `a_shell_leaves_a_cavity_volume`; `the_backend_names_every_op_it_cannot_do`; world `a_sampled_wall_segment_gives_point_normal_tangent`; `a_two_d_offset_stays_on_the_target_plane`.

Gate: ADR-0005 amended; `cargo test -p ludifex-kernel --features mesh-backend` (9 passed: 5 core + 4 authoring ops — loft/sweep prism, revolve annulus, section loop, offset expansion; plus box cut, extruded box volume, shell cavity 37, non-manifold refusal, unavailable op names); `cargo test -p ludifex-world` (2 sampling + 3 authority + 8 rules + 4 envelope + 14 world + 1 compile-fail); `scripts/gate.nu` now also gates the mesh-backend feature (tests + clippy).
Commit: `feat(kernel): mesh authoring backend ops and reference sampling helpers`.

## Phase 10 — performance route: chunk visibility, LOD/HLOD, mesh sharing and simple colliders (ADR-0007) — landed 2026-12-28

- [x] 10.1 Capture the numbers first: the PLAN "Numbers to capture" table plus per-frame visible chunks, submitted draw calls, triangles, collider rebuilds and the cost of the chunk visibility pass; record them in this phase before any optimisation.
- [x] 10.2 Chunk-level visibility: CPU chunk visibility graph / flood-fill from the camera's chunk for regular voxel terrain; enable Bevy's `OcclusionCulling` on the camera with a `DepthPrepass` (disabled by default; incompatible with `DeferredPrepass`; enable only where measured); compose chunk-level CPU culling with per-mesh GPU culling.
- [x] 10.3 Distance culling and distant chunks: beyond a configurable distance chunks are not rendered; distant chunks merge into simplified proxy meshes (HLOD idea); repeated block patterns use greedy meshing; streaming/unload is a later step.
- [x] 10.4 Shared meshes and instancing: equal subtrees reuse one mesh asset through the existing `(subtree hash × kernel version)` cache; decoration nodes and vegetation are instanced (one mesh, many transforms) and carry no collider.
- [x] 10.5 Procedural geometry: distant DAG nodes bake simplified LOD meshes at a coarser `Tessellation` tolerance; invisible chunks skip collider rebuild; colliders keep `Collider::try_trimesh` as the fallback for now (simple-body selection is a later policy change); previews stay coarse (9e).
- [x] 10.6 Tests: a measured visibility pass skips hidden chunks without changing the journal; a culled chunk's collider is not rebuilt; greedy-meshed chunk triangle count is bounded by visible faces; a distant node LOD uses the coarse tolerance; equal subtrees share one mesh handle.

Gate: numbers recorded below and the 10.6 tests green; `cargo test -p ludifex-bevy` (10 passed: 6 prior + measured visibility, distance culling, culled collider, shared mesh handle), `cargo test -p ludifex-world` (3 voxel/visibility/HLOD + 2 sampling + 3 authority + 8 rules + 4 envelope + 14 world + 1 compile-fail), `cargo test -p ludifex-eval` (9 passed), `cargo test -p ludifex-kernel --features mesh-backend` (9 passed), `scripts/gate.nu` all green.
Commit: `feat(bevy): chunk visibility, LOD and shared mesh caching`.

Phase 10 measured numbers (2026-12-28, headless tests; GPU frame timings and draw-call counters are not measurable without the renderer and remain for the first profiled build):
- Chunk visibility pass: 2 chunk entities checked; wall of occluders at x=1 (z -2..2) hides chunk 2 while chunks 0 and 1 stay visible; journal writes 0.
- Distance culling: view distance 30, origin 0: chunks 0 and 1 visible, chunk 2 hidden (chunk centre distances 13.9 / 26.5 / 40.0).
- Greedy meshing: 4x4x4 solid chunk -> 6 merged quads, 12 triangles, 24 vertices (384 exposed voxel faces; raw faces would be 768 triangles).
- HLOD proxy: two chunk bounds merge into one 12-triangle box covering [0..4, 0..1, 0..1].
- Shared meshes: two equal subtrees -> 1 `BevyMesh` asset, identical handle.
- Culled collider: hidden chunk dirty after a cut -> 0 collider rebuilds; existing visible-chunk test still rebuilds one collider.
- LOD policy: distance 10 <= near 32 -> Final(0.01); distance 64 > 32 -> Draft tolerance 0.25.


## Phase 11 — terrain chunk names, chunk voxel content and streaming render pipeline — landed 2026-12-28

- [x] 11.1 ADR-0008 terrain chunk names: canonical `terrain/<x>/<z>` (signed 32-bit grid coordinates, no y because chunks are columns); `terrain_chunk_name` / `terrain_chunk_from_name` in `ludifex-world`, round-trip for positive/negative/edge chunk ids.
- [x] 11.2 World chunk voxel content: `World::set_chunk_voxels` (marks the chunk dirty, no journal write), `chunk_voxels`, `voxel_chunks`, `unload_chunk` (removes voxels, keeps deltas/journal), `VoxelChunk::bounds`.
- [x] 11.3 Bevy streaming: `ChunkStreaming { load_radius_chunks, lod_distance, unload_distance, voxel_size }`, `StreamedChunk { chunk, tier, version }`, `ChunkLodTier { Full, Proxy }`; streamed chunk entities carry `LudifexChunk` + greedy `Mesh3d`, swap to the merged `hlod_proxy_mesh` box beyond `lod_distance`, and despawn beyond `unload_distance`/load radius while world voxels stay; `sync_chunk_colliders` rebuilds colliders only for visible dirty voxel chunks; node evaluations do not steal voxel-chunk dirty flags.
- [x] 11.4 Tests: world `a_terrain_chunk_name_round_trips`, `chunk_voxels_are_world_content_and_unload_keeps_the_journal`; bevy `streaming_spawns_greedy_chunk_meshes_around_the_camera`, `a_far_chunk_switches_to_its_hlod_proxy`, `streaming_unloads_entities_outside_the_view_distance`, `a_hidden_voxel_chunk_skips_its_collider_rebuild`.

Gate: ADR-0008 accepted; `cargo test -p ludifex-world` (chunk_content 2 + voxel 3 + sampling 2 + authority 3 + rules 8 + envelope 4 + world 14 + compile-fail 1); `cargo test -p ludifex-bevy` (14 passed: 10 prior + 4 streaming); `cargo test -p ludifex-eval` (9 passed); `cargo test -p ludifex-kernel --features mesh-backend` (9 passed); `scripts/gate.nu` all green.
Commit: `feat(bevy): stream chunk voxel content and name terrain chunks`.


## Phase 12 — vertical slice: player controller, gameplay tools and journal replay — landed 2026-12-28

- [x] 12.1 Player controller: `LudifexPlayer { yaw, pitch, speed }`, `PlayerInput { move_axis, look_delta, delta_seconds }`, `drive_player` system updates a Bevy `Transform` (pitch clamped near 89 degrees, forward is local -Z) and keeps `ChunkVisibility.origin` on the player.
- [x] 12.2 Gameplay tools: `LudifexTool { Place, Cut, Voxel }` message + `apply_tools` system translates to world commands; Cut runs the async evaluation path and despawns previews on commit; Place writes the placement record and journal; Voxel dirties the chunk so streaming and colliders refresh.
- [x] 12.3 Voxel edit command: `Command::SetVoxel { chunk, at, solid }` appended to the command enum → `CommandOutcome::VoxelSet(ChunkId)`; `WorldError::UnknownVoxelChunk` and `VoxelOutOfBounds`; `set_chunk_voxels` marks the chunk dirty; `ChunkId` gains serde derives for envelopes.
- [x] 12.4 Persistence: `World::replay(envelopes)` applies saved envelopes through `apply_from`; the okm store journal (`append_command` / `journal`) round-trips `encode_envelope` bytes, decoded and replayed onto a fresh world seeded with the same chunk voxels.
- [x] 12.5 Tests: bevy `a_player_input_moves_the_camera_and_updates_the_chunk_view`, `a_voxel_tool_digs_a_voxel_and_refreshes_the_chunk`, `a_cut_tool_applies_a_cut_and_evaluates_the_cut_node`, `a_place_tool_attaches_an_item_at_an_anchor`; world `a_voxel_edit_command_digs_and_places_and_writes_the_journal`, `a_saved_journal_replays_onto_a_fresh_world_through_okm_store`.

Gate: `cargo test -p ludifex-world` (chunk_content 4 + voxel 3 + sampling 2 + authority 3 + rules 8 + envelope 4 + world 14 + compile-fail 1); `cargo test -p ludifex-bevy` (18 passed: 14 prior + 4 vertical slice); `cargo test -p ludifex-eval` (9 passed); `cargo test -p ludifex-kernel --features mesh-backend` (9 passed); `scripts/gate.nu` all green.
Commit: `feat(bevy): player controller, gameplay tools and journal replay`.


## Phase 13 — deterministic terrain generation and streaming integration — landed 2026-12-28

- [x] 13.1 `TerrainGenerator { seed, height, base_height, amplitude }` in `ludifex-world/src/terrain.rs`: seeded 2D value noise (integer hash lattice + smoothstep bilinear interpolation) sampled at world block coordinates with a 16-block feature scale; `height_at(world_x, world_z)` is continuous across chunk boundaries; `chunk(chunk)` fills a `[16, height, 16]` `VoxelChunk` with solid columns below the height (single solid material; no caves/biomes/water yet).
- [x] 13.2 `ensure_chunk` only generates a chunk with no voxel content (player digs/places survive), `ensure_around(origin_chunk, radius)` fills a Chebyshev radius and returns new chunk ids; terrain generation writes no journal.
- [x] 13.3 Bevy wiring: `WorldTerrain` resource + `LudifexPlugin::with_terrain(terrain)` + `generate_terrain_around_view` system before streaming; generated chunks flow into the existing greedy mesh / HLOD / collider pipeline; `sync_chunk_colliders` now remeshes only dirty voxel chunks instead of every chunk each frame.
- [x] 13.4 Tests: world `terrain_chunks_are_deterministic_continuous_and_seeded`, `ensuring_terrain_chunks_keeps_player_edits`; bevy `terrain_generation_streams_chunks_around_the_camera` (9 chunks around origin, mesh present, a dug voxel survives the next generation pass).

Gate: `cargo test -p ludifex-world` (chunk_content 4 + voxel 3 + sampling 2 + authority 3 + rules 8 + envelope 4 + terrain 2 + world 14 + compile-fail 1); `cargo test -p ludifex-bevy` (19 passed: 18 prior + terrain streaming); `cargo test -p ludifex-eval` (9 passed); `cargo test -p ludifex-kernel --features mesh-backend` (9 passed); `scripts/gate.nu` all green.
Commit: `feat(terrain): deterministic seeded heightmap generation and streaming`.


## Phase 14 — keyboard/mouse input and voxel picking — landed 2026-12-28

- [x] 14.1 World picking: `VoxelHit { chunk, at, world, point, normal }`, `World::voxel_location(world_cell)` and `World::raycast_voxel(origin, direction, max_distance)` in `ludifex-world/src/pick.rs`; DDA traversal crosses chunk boundaries using `CHUNK_SIZE`, reports local voxel coordinates and the hit face normal, and stops at `max_distance`.
- [x] 14.2 Bevy input: `ludifex-bevy` enables Bevy `keyboard`/`mouse` features; `LudifexInputMap` binds WASD + Space/Shift + mouse sensitivity/reach and left/right buttons; `read_keyboard_mouse` fills `PlayerInput` from `ButtonInput<KeyCode>` and `MouseMotion` messages (direct `PlayerInput` still works when no input resources exist); `MouseMotion` is registered by the plugin.
- [x] 14.3 Voxel picking system: `apply_voxel_picking` casts from the player `Transform` along -Z; left click digs the hit voxel (`SetVoxel solid=false`), right click places on the adjacent face (`SetVoxel solid=true`); both go through `apply` and the journal; dig and place refresh the streamed chunk through the dirty pipeline.
- [x] 14.4 Tests: world `a_ray_finds_the_first_solid_voxel_and_its_face`, `picking_crosses_chunk_boundaries`; bevy `keyboard_and_mouse_drive_the_player`, `mouse_click_digs_and_places_voxels`.

Gate: `cargo test -p ludifex-world` (chunk_content 4 + voxel 3 + sampling 2 + pick 2 + authority 3 + rules 8 + envelope 4 + terrain 2 + world 14 + compile-fail 1); `cargo test -p ludifex-bevy` (21 passed: 19 prior + input + picking); `cargo test -p ludifex-eval` (9 passed); `cargo test -p ludifex-kernel --features mesh-backend` (9 passed); `scripts/gate.nu` all green.
Commit: `feat(input): keyboard/mouse player input and voxel picking`.


## Phase 15 — window application — landed 2026-12-28

- [x] 15.1 New binary crate `crates/ludifex-app` (`ludifex` bin, workspace member): `DefaultPlugins` window at 1280×720, title shows the seed and control keys; `LudifexPlugin::new(MeshBackend::new()).with_terrain(TerrainGenerator::new(seed)).with_gpu_occlusion_culling(true)`.
- [x] 15.2 Scene startup: perspective `Camera3d` at the terrain spawn height with `LudifexPlayer` (yaw 0, pitch -0.35, speed 12), directional sunlight with shadow maps, `GlobalAmbientLight { brightness: 250 }`; `CursorOptions` locked/hidden on startup, Esc toggles lock/release.
- [x] 15.3 Seed from the first CLI argument (default 2026); chunk material is a matte terrain green; run with `cargo run -p ludifex-app --release -- [seed]`. Bevy features enable `bevy_winit`, `bevy_window`, `bevy_render`, `bevy_core_pipeline`, `wayland`, `x11`, and a direct `winit` dependency turns on `wayland-dlopen` so no `wayland-client` pkg-config is needed; `crates/ludifex-app/build.rs` adds Nix store library directories (wayland, libxkbcommon, libx11, vulkan-loader, `/run/opengl-driver/lib`) as RUNPATH entries for the dlopened libraries, with `WAYLAND_LIB_DIR`/`X11_LIB_DIR`/`XKBCOMMON_LIB_DIR`/`VULKAN_LIB_DIR` overrides.
- [x] 15.4 Builds: `cargo build -p ludifex-app` green; `scripts/gate.nu` still green (world 35 + bevy 21 + eval 9 + kernel feature 9). No window smoke test in headless CI (no display server in the agent shell).

- [x] 15.5 Stylised rendering and mesh attributes: every Bevy mesh carries NORMAL (area-weighted triangle normals) and UV_0 (the missing NORMAL caused the PBR error red/black slabs); terrain chunks use `to_bevy_mesh_stylized` with per-vertex colours by height and face direction (sand / grass / rock-top / earth-rock sides / dark bottom), a matte white StandardMaterial (vertex colours replace base colour; authored sRGB converted to linear so PBR does not wash out), `Tonemapping::KhronosPbrNeutral`, linear `DistanceFog` 64..160, sky-blue `ClearColor`, warm directional sun 6500 with sky-tinted ambient 120 (BOTW-like stylised palette, not MC pixel textures).

Gate: `cargo build -p ludifex-app`; `scripts/gate.nu` all green.
Commit: `feat(app): runnable window application over terrain`.


## Phase 16 — mesh heightfield terrain, sculpt tools, roaming camera and the default showcase map — landed 2026-12-28

- [x] 16.1 ADR-0009 mesh heightfield terrain + object-scoped tools: terrain is a shared-grid heightfield (128×128 cells, 1 unit cells, 8×8 chunks of 16) rendered as grid meshes with water quads; voxel chunks remain the block/structure path; terrain has sculpt-only tools and voxel chunks have dig/place; the tool-set principle is recorded in the design wiki.
- [x] 16.2 `HeightMap::dev(seed)` showcase map: rolling hills + mountain peaks; rivers carved by D8 downhill flow accumulation; moisture from BFS distance to river; sunlight from slope normal + heightfield hillshade ray march; deterministic jittered-grid vegetation scatter (`Reed`, `Willow`, `Broadleaf`, `Conifer`, `Fern`, `Flower`, `GrassTuft`) typed by moisture/sun/slope with no growth in river or steep slopes; ground pigment is grass/meadow/moss only (no sand or rock).
- [x] 16.3 Sculpt commands: `SculptMode { Raise, Lower, Smooth, Flatten }`, `Command::SculptTerrain { center, radius, strength, mode }` → `CommandOutcome::TerrainSculpted(Vec<ChunkId>)`, `WorldError::NoHeightmap`; `HeightMap::sculpt` updates heights/version and returns touched chunks; bevy `LudifexTool::Sculpt` + `apply_sculpt_picking` (LMB selected brush, RMB Lower, keys 1–4 select modes), `SculptTool` resource; `sync_heightmap_streaming` + `sync_heightmap_colliders` rebuild grid meshes/colliders and respect visibility.
- [x] 16.4 Roaming default camera: `LudifexCamera { mode: CameraMode::Roam, eye_height: 1.7 }`; Roam walks horizontally on the heightfield (clamped to map extent, `y = height + eye_height`), Fly keeps the free 3D fly (F toggles in the app); camera mode/eye height are resources.
- [x] 16.5 App scene: `HeightMap::dev(seed)` is installed at startup; camera spawns at eye height near the valley looking toward the mountains; low-poly stylised vegetation props (trunks/foliage cones & icospheres) are spawned from `scatter_vegetation`; sky/fog/warm sun lighting kept; window title documents walk / fly / sculpt keys.
- [x] 16.6 Tests: world heightmap 5 (`heightmap_chunk_mesh_is_a_grid_with_river_water`, `dev_map_has_mountains_rivers_moisture_and_sunlight`, `vegetation_follows_water_and_sunlight_rules_and_ground_is_grass`, `sculpt_modes_raise_lower_flatten_and_raycast`, `a_sculpt_command_journals_and_dirties_chunks`); bevy 24 (new `heightmap_terrain_streams_as_grid_meshes_with_colliders`, `roam_mode_clamps_the_camera_to_terrain_height`, `a_sculpt_tool_raises_terrain_and_refreshes_chunk_meshes`).

Gate: `scripts/gate.nu` all green (world 5 heightmap + existing suites, bevy 24, eval 9, kernel feature 9); `cargo build -p ludifex-app`.
Commit: `feat(terrain): mesh heightfield dev map, sculpt tools and roaming camera`.


## Phase 17 — help overlay, config tabs and command console — landed 2026-12-29

- [x] 17.1 Bevy UI enabled for the app (`bevy_ui`, `bevy_ui_render`, `bevy_ui_widgets`, `bevy_text`, `bevy_sprite`, `bevy_input_focus`, `bevy_picking`, `ui_picking`, `default_font`), `IsDefaultUiCamera` on the 3D camera. ADR-0010 records that Bevy UI 0.20 has `Node`/`BackgroundColor`/`BorderColor`/`BorderRadius`/`BoxShadow`/`Text`/`Button` but no `backdrop-filter`; translucent panels are used, true blur is a later post-process/UiMaterial item.
- [x] 17.2 `?` help overlay: translucent scrim + panel; tab bar `Keys | Camera | Render | Sculpt | Extensions`; Keys tab draws a QWERTY keyboard with per-key function labels and mouse caps (skiff's layout idea in Bevy UI); arrows/Tab switch tabs; Esc/`?` close; `LudifexInputCapture` blocks world input while open and releases the cursor.
- [x] 17.3 `:` command console (`LudifexConsole`, `crates/ludifex-bevy/src/console.rs`): `execute_console_line` runs on `World`, `LudifexCamera`, `SculptTool`, `LudifexRenderSettings`, `LudifexConsole`; commands `help`, `select chunk/tree/node/clear`, `inspect`, `camera mode|eye`, `tool mode|radius|strength`, `sculpt ...` (journaled `Command::SculptTerrain`), `sun`, `ambient`, `fog`, `journal [n]`, `dirty`, `ui help|tab|close`, `ext`, `clear`. Config tab buttons call the same commands; `sync_render_settings` applies sun/ambient/fog resources to the light/camera.
- [x] 17.4 Tests: bevy console 3 (`crates/ludifex-bevy/tests/console.rs`: select/inspect refusal, config commands, sculpt command journal); plugin 27 (new child-extension tick, input-capture and view-lock tests).
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `feat(ui): help overlay with config tabs and command console`.

## Phase 18 — induction-shaped resident child logic extensions — landed 2026-12-29

- [x] 18.1 `ludifex-logic::child`: `ChildSpec` + `ProcessLogicHost` (`crates/ludifex-logic/src/child.rs`), JSON-line frames `initialize`/`hello`/`call`/`result` with the induction/skiff vocabulary; resident child keeps state; snapshot and postcard envelopes are hex strings; failure kills the child and records `LogicError::{Spawn,Handshake,Io,Protocol,MalformedCommand}` without stalling other guests.
- [x] 18.2 Bevy wiring: `LudifexPlugin::with_process_logic(ProcessLogicHost)` installs `LudifexProcessLogic`; `tick_logic` ticks Wasm then child hosts in the same `Emit` stage; commands go through the same `Apply` authority check. App reads `LUDIFEX_CHILD_EXT=/path` (name `LUDIFEX_CHILD_NAME`, default `child`).
- [x] 18.3 Tests: `crates/ludifex-logic/tests/process.rs` 3 (resident state across ticks + emitted envelope round-trip, malformed command from one guest doesn't stall another, spawn/handshake failures returned); bevy plugin `a_child_logic_extension_command_lands_in_the_same_tick_chain`.
- [ ] 18.4 Follow-up (not landed): per-tick timeout/epoch budget and replacing the hand-written JSON-line subset with the async `induction-host` crate.
Gate: `nu scripts/gate.nu` all green (world 5 heightmap + existing, bevy 26 + console 3, logic wasm + process 3, eval 9, kernel feature 9).
Commit: `feat(logic): induction-shaped resident child extension host`.


## Phase 19 — protagonist models, RPG/RTS modes and camera locks — landed 2026-12-29

- [x] 19.1 Characters: four low-poly characters (`Hero` protagonist id 0 + `Mira`, `Bran`, `Tess`) built from cylinder body/arms, sphere head and cone hat; `CharacterActor` root, `SelectionRing` highlight disk; `LudifexCharacters` resource (`CharacterInfo { id, name, protagonist }`); model visibility hidden in first person.
- [x] 19.2 Separate logical focus and follow camera: `LudifexPlayer` focuses the move/clamp rig; `FollowCamera` entity (Camera3d) placed in PostUpdate before TransformSystems::Propagate at `focus - forward * view_distance` (default 4.5, 0 = first person).
- [x] 19.3 `ControlMode { Rpg, Rts }` on `LudifexCamera` + `LudifexConsole.selected_characters`: `mode rpg` fixes selection to the protagonist and turns viewport_lock on; `mode rts` frees viewport_lock and `select character <ids...>` / `select all` / `select clear` select any subset (deduplicated, validated); `inspect` describes the selection; Camera tab buttons mirror the commands.
- [x] 19.4 Configurable `viewport_lock` (protagonist anchor follows logical focus when true; stays put while camera moves when false) and `view_lock` (pin yaw/pitch to `locked_yaw`/`locked_pitch`, ignore mouse look); `camera lock yaw|pitch <deg>` and `camera distance <d>` commands + Camera tab buttons.
- [x] 19.5 Tests: app 2 (`console_ui_systems_have_no_query_conflicts`, `rig_locks_camera_to_protagonist_and_switches_to_free_viewport`); bevy console 5 (2 new RPG/RTS selection + lock config); bevy plugin 27 (new view_lock test); gate green.
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `feat(app): protagonist models, RPG/RTS selection modes and camera locks`.


## Phase 20 — RTS mouse click and box selection — landed 2026-12-29

- [x] 20.1 `LudifexSelectionPlugin` (`crates/ludifex-app/src/selection.rs`): active only in RTS + not captured; RPG click/box ignored and LMB stays terrain sculpt; in RTS cursor is released and visible.
- [x] 20.2 Click pick: `Camera::viewport_to_world` ray, torso-sphere pick (`pick_character`, nearest hit), Shift toggles, empty click clears; box drag beyond 6 px draws `SelectionBoxUi` rectangle and on release picks characters whose `world_to_viewport` torso point is inside (Shift adds).
- [x] 20.3 Mode defaults: `mode rts` sets `viewport_lock=false`, `view_lock=true`; `apply_sculpt_picking` skips left-button sculpt in RTS (right lower + console sculpt remain); selection updates `LudifexConsole.selected_characters` + revision so rings/help refresh.
- [x] 20.4 Tests: app 3 (`ray_pick_prefers_the_nearest_torso_and_misses_empty_space` new; rig + UI query tests); gate green.
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `feat(app): RTS click selection and box selection`.


## Phase 21 — F lock hotkeys, god/game rules and lock HUD — landed 2026-12-29

- [x] 21.1 Single-key chords in `handle_ui_keys` (ordered after `InputSystems`): F view lock, Alt+F viewport lock, Ctrl+F character lock, Ctrl+Shift+F flight/ground; accepted/refused replies logged + revision bumped.
- [x] 21.2 `ControlMode::God` (`mode god`, all toggles allowed; sets viewport/view/character locks off and Fly) + game rules in `toggle_lock`/`set_character_lock`/`set_flight_mode`: RTS refuses character lock; RPG toggles character lock; game flight requires every selected unit `can_fly` (ground return always allowed; God ignores ability); `CharacterInfo.can_fly`, `LudifexCamera.character_lock`; console `camera character_lock` / `camera flight|mode` use the same rules; `inspect` shows capability.
- [x] 21.3 Top-centre `LudifexLockHudPlugin` procedural SDF icons (ivory + dark halo, RGBA8 textures, 176 px): centre eye = view lock, square ring = viewport lock, circle ring = character lock, outermost wings = flight (3 horizontal bars per side, top long/bottom short inverted trapezoid, diagonal outer tips); visibility from `LudifexCamera`; `GlobalZIndex(120)`.
- [x] 21.4 Tests: bevy console 7 (new rule tests), app 6 (new HUD SDF/spawn/layer tests); gate green.
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `feat(app): unified F lock hotkeys, god/game rules and lock HUD`.


## Phase 22 — wheel zoom, free-viewport manipulation and compact crosshair HUD — landed 2026-12-29

- [x] 22.1 Wheel zoom (`apply_zoom`/`read_mouse_wheel`): scroll changes `view_distance` by 0.9/line clamped 0..24; blocked while `view_lock`; UI capture blocks; `MessageReader<MouseWheel>`.
- [x] 22.2 Free viewport (`viewport_lock=false`): cursor released/visible; thin inset border frame shown; left-drag in border band or middle-drag pans logical focus (`PlayerInput.pan_delta`, applied along camera right/forward scaled by view distance); right-drag rotates when view_lock is off; sculpt/voxel picking disabled in free viewport/RTS; RTS selection skips border presses.
- [x] 22.3 Character turns with view yaw in locked viewport; camera forward is the muzzle/aim direction; innermost HUD glyph is now a small crosshair reticle (four arms, gap + centre dot).
- [x] 22.4 Compact HUD (`lock_hud.rs`): display 58 px (~1/3 of 176), top 4 px, 128×128 texture over 256-unit SDF, ivory + dark halo at 72% alpha, layer spacing widened (crosshair 20, square half 42 stroke 5.6, circle 64 stroke 5.6, wings inner 78 rows 116/105/94).
- [x] 22.5 Tests: bevy console 9 (new zoom + border-zone tests), plugin 28 (new free-viewport pan test), app 7 (new crosshair/layer/border tests); gate green.
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `feat(app): wheel zoom, free viewport controls and compact crosshair HUD`.


## Phase 23 — movable/scalable/rotatable viewport frame — landed 2026-12-29

- [x] 23.1 3D `Camera3d` renders offscreen to `RenderTarget::Image` (order -1); new `Camera2d` UI camera (`IsDefaultUiCamera`, dark clear) composites the window; `ViewportNode::new(scene_camera)` draws the scene texture inside a UI rectangle sized by Bevy.
- [x] 23.2 `ViewportFrame { center, size, rotation }` + `ViewportFrameNode` + four corner handles + top rotation knob; locked pins to full window with hidden border/handles; unlocked shrinks to centred 80% frame and shows cursor/controls (unless UI capture).
- [x] 23.3 Left-drag border moves the frame (no camera pan), corner handles scale uniformly around centre (min 240×160, max 4×), top knob rotates; `screen_to_viewport_uv`/`ray_from_screen`/`world_to_frame_screen` map cursor and projections through the rotated frame; RTS picking/box selection skip frame controls/outside; wheel zoom (blocked by `view_lock`) and right-drag camera look kept, sculpt/voxel mouse picking off in unlocked viewport.
- [x] 23.4 Tests: app 8 (frame hit + rotated mapping tests plus prior HUD/rig/pick/frame tests); bevy console 8, plugin 27 (removed pan test); gate green.
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `feat(app): movable render-to-texture viewport frame`.


## Phase 24 — terrain winding fix and procedural low-poly models — landed 2026-12-29

- [x] 24.1 Fix `HeightMap::chunk_mesh` second terrain/water triangle winding (`[p1,p3,p2]`, `[base+1,base+3,base+2]`): all faces face +Y, no backface-culled half-transparent quads/cancelled normals; regression test `terrain_mesh_triangles_all_face_upward` (world heightmap 6).
- [x] 24.2 `lowpoly.rs`: flat-shaded `FlatMesh` (duplicated vertices, per-face outward normals), deterministic splitmix64 jitter; parameterized `LimbParams`/`TreeParams`; no regular primitive final shapes.
- [x] 24.3 Vegetation: trees trunk + crown (deformed low-poly blob clusters for broadleaf/willow, irregular stacked tiered cones for conifer), reeds/fern/flower/grass tuft procedural blades/stalks/petals; two seed variants per kind; bark/stem/crown materials; instances hash-pick variants and stand on ground with uniform scale.
- [x] 24.4 Characters: procedural low-poly body/arms/head/hat from the same generators; selection disk unchanged indicator.
- [x] 24.5 Tests: app 10 (`plant_variants_are_nonempty_flat_shaded_meshes`, `flat_mesh_orients_faces_by_hint_and_parameters_change_shape`), world heightmap 6, bevy console 8, plugin 27; gate green.
Gate: `nu scripts/gate.nu` all green; `cargo build -p ludifex-app`.
Commit: `fix(world): terrain winding; feat(app): procedural low-poly models`.


## Phase 25 — terrain visibility fix — landed 2026-12-29

- [x] 25.1 App `ChunkVisibility { radius_chunks: 16, max_distance: 1024 }` covers all 8×8 heightmap chunks (far mountains no longer hidden by default radius 2/128).
- [x] 25.2 App disables GPU occlusion culling (`with_gpu_occlusion_culling(false)`) for the 64-chunk map / offscreen viewport; heightmap terrain material `cull_mode: None` (double-sided) as defense-in-depth; DistanceFog + render defaults 80..320.
- [x] 25.3 Gate green (app 10, world heightmap 6, console 8, plugin 27).
- [x] 25.4 Root cause: triangle pairs shared different diagonals (gap + overlap per cell) in terrain and water; pair them on one diagonal (`[p0,p2,p1]` + `[p0,p3,p2]`, water `[base,base+2,base+1]` + `[base,base+3,base+2]`), add `terrain_and_water_triangle_pairs_tile_each_cell`; gate green (heightmap 7).
Gate: `nu scripts/gate.nu` all green.
Commit: `fix(app): full-map terrain visibility, double-sided terrain and lighter fog`.


## Phase 26 — CC0 wooden mannequin glTF characters — landed 2026-12-29

- [x] 26.1 Replace procedural low-poly characters with the CC0 Grab3D rigged mannequin GLB (`assets/wooden-mannequin/stylized-mannequin-rigged.glb`; subtle pale ash grain, walnut ball joints, brass pins, 24-joint skeleton, `walk`/`run` clips).
- [x] 26.2 Enable Bevy glTF animation features (`bevy_gltf`, `bevy_scene`, `bevy_animation`, `gltf_animation`, `jpeg`, `reflect_auto_register`), point `AssetPlugin.file_path` at the repo `assets/`; spawn `WorldAssetRoot` under each `CharacterActor` rotated π so it faces -Z.
- [x] 26.3 Start the looping `walk` clip per character and scale playback speed from root displacement (0.15 idle, up to 1.30 walking); delete procedural `character_*` generators/tests from `lowpoly.rs`.
- [x] 26.4 Asset source/license note in `assets/wooden-mannequin/README.md`; ADR-0018; gate green (app 10, heightmap 7, console 8, plugin 27); visual check of loaded model and animation.
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(app): replace procedural characters with rigged CC0 wooden mannequin GLB`.


## Phase 27 — algorithm-generated symmetric humanoid companions — landed 2026-12-29

- [x] 27.1 Add `humanoid.rs`: canonical ~1.75 m symmetric low-poly person from shared flat-mesh primitives (8-sided torso/hem, 6-sided limbs, blob head/hair/hands/feet/eyes), zero jitter and fixed ring phase; four colour-only palettes selected by character id.
- [x] 27.2 Keep vegetation randomness: `LimbParams.twist_phase: Option<f32>` (`None` for plants, `Some(0.0)` for the humanoid).
- [x] 27.3 Protagonist (`CharacterSpawn.protagonist`) spawns the CC0 wooden mannequin glTF; other characters spawn humanoid part meshes; selection ring shared in `main.rs`.
- [x] 27.4 Gate green (app 11 tests: symmetric bounds, unit flat normals, height/grounding, humanoid vertex cap <= 2,600).
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(app): algorithm-generated symmetric low-poly humanoid companions`.


## Phase 28 — algorithm-generated wooden mannequin comparison — landed 2026-12-29

- [x] 28.1 Add `wooden.rs`: symmetric ~1.8 m pale-wood mannequin with 8-sided limbs in 4 horizontal bands, walnut 20-triangle ball joints, egg head, zero jitter/random phase; 1,784 triangles (640 wood + 280 walnut), two material parts.
- [x] 28.2 `CharacterSpawn.model: CharacterModel { MannequinGlb, Humanoid, WoodenMannequin }`; protagonist keeps the CC0 GLB; new compare character id 4 `Ash` uses the procedural mannequin next to Hero; companions remain humanoid.
- [x] 28.3 Research recorded in ADR-0020: QEM/curvature simplification (libigl, Open3D, pymeshlab, Blender Decimate, meshopt) outputs triangles; quad remeshing tools Instant Meshes / QuadriFlow / AutoRemesher; CC0 animal packs Quaternius / Kenney / Poly Pizza, no mature Rust runtime procedural animal library.
- [x] 28.4 Gate green (app 12 tests; wooden symmetry, normals, grounding, height, 900–1700 triangle budget).
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(app): algorithm-generated wooden mannequin comparison model`.


## Phase 29 — data-driven creature spec generator (mannequin + deer) — landed 2026-12-29

- [x] 29.1 Add `creature.rs`: generic `CreatureSpec` -> flat-shaded symmetric meshes; bones carry parent/attach/offset/direction/length/Catmull-Rom radii/sides/bands/scales/material/optional joint/side Both; exact X-mirror copy for paired limbs.
- [x] 29.2 Rewrite `wooden.rs` as data: improved mannequin (egg head, visible waist/neck/shoulder/elbow/wrist/hip/knee/ankle joints, 8-sided 4-band limbs, 1,784 triangles); add DEER spec (torso/neck/head/ears/tail/4 two-segment legs/hooves, 832 triangles) spawned as id 5 `Doe`; Ash comparison and GLB Hero unchanged.
- [x] 29.3 Gate green (app 13 tests; mannequin/deer symmetry, unit flat normals, budgets 900–1400 / 650–1000 triangles, deer length/height).
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(app): data-driven creature spec generator for mannequin and deer`.


## Phase 30 — humanoid on creature spec + triangle budget — landed 2026-12-29

- [x] 30.1 Add `BlobSpec` decorations to `CreatureSpec` (nose/chin/hair/eyes/boot toes) and `triangle_budget: Option<usize>` with `generate_with_budget` (binary + plateau search scales `sides`/`bands`, never below base data).
- [x] 30.2 Rewrite `humanoid.rs` as `HUMAN_BONES` + `HUMAN_BLOBS` + four 5-material palettes; remove the old hardcoded builder; default 5,000 triangle budget; `LUDIFEX_FACE_BUDGET` startup override.
- [x] 30.3 Gate green (app 14 tests; 5k lands 4,500–5,500 triangles, symmetry, unit normals, height/grounding; 2.5k/5k/8k budgets ordered).
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(app): humanoid on creature spec with triangle budget`.



## Phase 31 — modal operation modes + virtual-keyboard HUD — landed 2026-12-30

- [x] 31.1 `ludifex-bevy::modes`: `MainMode { Shoot, Rpg, Rts, Build, Moba }`, `AuxMode { Melee, Shoot }`, `ModePreset`, `LudifexModes` (default mode, disabled modes, aux list, revision) and `apply_mode_preset` (locks/camera derived from mode).
- [x] 31.2 Console `mode` commands (`shoot|rpg|rts|build|moba`, `default`, `disable|enable`, `aux`); Esc returns to default mode, Tab cycles enabled modes; F lock hotkeys + lock config buttons removed.
- [x] 31.3 Build mode is a main mode; radial center buttons removed; app `hud_keys.rs` bottom-centre virtual keyboard lists only valid keys with keycaps and short descriptions for every mode/build stage.
- [x] 31.4 Gate green (app 26 tests, bevy 33+8+3 tests).
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(modes): modal operation modes with virtual-keyboard HUD`.


## Phase 32 — Red Deer Stag + Low Poly animal showcase — landed 2026-12-30

- [x] 32.1 Add `assets/red-deer-stag/{red-deer-stag-high,red-deer-stag-light}.glb`: Grab3D CC0 rigged GLB (300,000 tris, 48 joints, 5 clips) welded/smoothed/decimated by ratios 0.09 and 0.009 → 27,000 / 2,700 triangles, 0 unweighted vertices; replace procedural Doe/Buck spawns as Stag 27k / Stag 2.7k.
- [x] 32.2 Add `assets/low-poly-animals/*.glb` (26 Grab3D CC0 Low Poly animals, 1,990–5,994 tris) with `animals.rs::LOW_POLY_ANIMALS` table; display in a ring outside the fence scaled to max dimension 1.7 m, nameplates show name + triangle count.
- [x] 32.3 Enable Bevy `png` feature for palette-texture GLBs; gate green and window launch has zero asset-load errors.
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(assets): add Red Deer Stag tiers and low-poly animal showcase`.


## Phase 33 — asset management main mode (god-only) + amiibo drop — landed 2026-12-31

- [x] 33.1 Add `MainMode::God` (free-fly editor) and `MainMode::Assets` (scene-wide asset management); Assets is gated behind God in `LudifexModes::set_main`.
- [x] 33.2 Add `asset_mode.rs`: semi-transparent right panel with Characters / Animals / Extensions tabs (Hero/Stag tiers, 26 Low Poly animals, extension inventory/status), Blender-style 3D ground cursor, clickable asset catalog, queued drops.
- [x] 33.3 Amiibo-style drop: egg shell falls from 8 m, rotates, shatters into 12 brief shards on landing; asset GLB spawns at cursor with nameplate and collision cylinder (no chest).
- [x] 33.4 Gate green (app 27 tests, bevy console tests updated); `LUDIFEX_START_MODE=assets` smoke launch has no runtime errors.
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(assets): god-only asset management mode with amiibo drop cursor`.


## Phase 34 — tree canopy plank platforms — landed 2026-12-31

- [x] 34.1 `ludifex-bevy`: `CanopyPlatform` / `CanopyBoard` one-way obstacles; lit tops support landing, backlit undersides pass; lit board side blocks, backlit side passes; tests for both.
- [x] 34.2 `canopy.rs`: deterministic 90-degree-grid generator (0.15 m plank thickness, base ring, descending staircase, upward satellites, sparse Willow elongated platforms, floating staggered vertical baffles), porous layout validator tests (no overlaps, gaps, reachability, outline/lit mesh split).
- [x] 34.3 Main wiring: per-tree canopy meshes with two-tone lit/shadow materials and outline hull, one showcase broadleaf tree inside the clearing, collision lists; `CanopySun` + 10-minute periodic sunlight check.
Gate: `nu scripts/gate.nu` all green.
Commit: `feat(canopy): interactive one-way tree canopy plank platforms`.

## Phase 35 — ARPG/MOBA mode consolidation, cameras and click-move — landed 2027-01-02

- [x] 35.1 Remove the 27k mannequin: delete `CharacterModel::MannequinGlb`, its comparison spawn, the "Hero 26.8k" asset entry and `assets/wooden-mannequin/stylized-mannequin-rigged.glb`; the 2.7k light GLB is the protagonist and walk-clip source.
- [x] 35.2 Drop the old lock axes: remove `viewport_lock` / `view_lock` / `character_lock` camera fields, `LockKind`/`toggle_lock`, `lock_hud.rs` and the top-centre lock UI; viewport frame is always full-window (no drag/resize/rotate handles).
- [x] 35.3 Main modes become `Arpg | Moba | God | Assets`: ARPG merges FPS+RPG (camera behind-above head; ranged auxiliary style moves it forward toward first person); MOBA has a manual viewport lock (`moba_lock`, `mode lock on|off`, hotkey `V`); `mode rts` = MOBA unlocked; Tab switches ARPG <-> MOBA; Esc returns to the default mode.
- [x] 35.4 Cameras per rig: ARPG third-person behind-above the head following the protagonist's view; MOBA 45° top-down with adjustable height (wheel in MOBA only) and pitch (right-drag); wheel is the leg action input in ARPG. Built-in world streaming center follows the top-down focus when unlocked.
- [x] 35.5 Click-to-move: MOBA locked clicks a target/ground for the protagonist; MOBA unlocked (RTS controls) selects characters / drags a selection box (Shift adds) and clicks ground to walk the selection there (`ClickMoveTarget` + `CharacterMoveOrders`).
- [x] 35.6 Build becomes the MOBA auxiliary mode (`AuxMode::Build`, `mode build` shorthand, B in MOBA only; Ctrl+B terrain edit; Esc exits). Brush tools no longer run in top-down modes.
- [x] 35.7 Gate green (`cargo test -p ludifex-bevy -p ludifex-app`: 58 + 9 + 8 + 36 tests); MOBA arena smoke screenshot shows the 45° top-down view, mode banner and key hints without the old lock HUD.
- [ ] 35.8 Spell aiming interaction modes (projectile/crosshair, ground direction wave, designated area) and combat teleport skill rules — design ruling in ADR-0038; implementation pending on the spell/skill system.

## Next directions (recorded 2026-12-30)

- Operation modes — priority now: deepen shooting mode, then per-mode flow.
- Shooting mode (射击模式).
- Vegetation.
- UI unification (context virtual keyboard already landed in Phase 31).
- Asset management.
- [x] Build stage model refactor landed 2026-12-31 (ADR-0028): dynamic `BuildRegistry` of `BuildKind` factories + `BuildPlan` trait objects; stages are enums carrying only their own data/rendering (wall Curve/Frame/Volume/Filled, house Outline/Frame/Hollow/Hollowed, select Empty/Box). `build_kind.rs` traits/registry, `build_wall.rs`/`build_house.rs`/`build_select.rs` kinds, `build.rs` generic pointer/mesh/wire/obstacle/handle/HUD orchestration; test-only `PingKind` proves extension without core edits.

## Numbers to capture (no optimisation before these exist)

| Where | What | Check |
|---|---|---|
| P3 | backend calls for one leaf append | `cargo test -p ludifex-eval -- --nocapture` prints counts |
| P3 | backend calls after editing a leaf at depth d | call count == d |
| P6 | chunks dirtied per cut, collider rebuilds per frame | test assertions above |
| P6 | folds per 1000 cuts at `FOLD_AFTER = 32` | 31 checkpoints + 8 deltas |
| P9 | wasm crossings per extension per tick | one call in and one batch out (test assertion) |
| P9 | a fuel-bounded dead loop's cost on the tick | the tick completes with the other extensions and `FuelExhausted` is recorded |

## Open items

- B-rep kernels are deferred: brepkit (AGPL-3.0-only or commercial) and monstertruck (Apache-2.0, no solid shell/offset in 0.4.3) are revisited only when exact curved surfaces or CAD import become a requirement; 9f uses the mesh backend.
- Reference naming scheme: anchor names are the stable ids across republish (P8, glTF extras); terrain chunk names are fixed as `terrain/<x>/<z>` (ADR-0008).
