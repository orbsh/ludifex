# PLAN

Status: pre-alpha, docs only. No code exists yet; nothing below is checked. The design discussion lives in the wiki (`game-design-logic.md`, section 「分层可扩展引擎：参考驱动的增量建模」); rulings live in [adr/](adr/README.md). This file is the work order: phases in dependency order, each with its tasks, tests and gate. A phase does not start until the previous gate is green.

## Territory

| Crate | Responsibility | Depends on |
|---|---|---|
| `yggdrasil-op` | op IR, operator DAG, subtree hashes, anchors | — |
| `yggdrasil-kernel` | geometry backend trait, mocks, adapters | `yggdrasil-op` |
| `yggdrasil-eval` | evaluator, cache (subtree hash × kernel version), call accounting | `yggdrasil-op`, `yggdrasil-kernel` |
| `yggdrasil-store` | forest rows, chunk deltas, checkpoints in okm | `yggdrasil-op` |
| `yggdrasil-world` | trees, root origins, authority, references, commands, chunk state | `yggdrasil-op`, `yggdrasil-eval`, `yggdrasil-store` |
| `yggdrasil-bevy` (P7) | Bevy plugin: components, async evaluation, mesh and collider swap | `yggdrasil-world`, Bevy, avian3d |
| `yggdrasil-blender` (P8) | glTF import with anchor extras, publish semantics | `yggdrasil-world` |

Conventions taken from the sibling workspaces: edition 2024, `unsafe_code = "forbid"`, `clippy::all = "warn"`, `thiserror` for errors, one gate script at `scripts/gate.nu`.

## Facts pinned before coding (2026-12-16)

- okm is the storage engine; dependency form `okm-core = { git = "https://github.com/orbsh/okm", branch = "main", features = ["fjall", "schema-serde"] }`. Key fields are fixed width; open names resolve through registry tables (see krystallizer's `mem-core` for the pattern).
- Kernel candidates and licences are in ADR-0005. First mesh backend: boolmesh 0.2.3 (MPL-2.0, manifold input). First authoring backend (later): brepkit or monstertruck per the licence decision.
- Bevy version is pinned at the start of P7 after checking avian3d's supported Bevy release; do not pin earlier.

## Phase 0 — workspace and gate

Files: `Cargo.toml`, `crates/yggdrasil-{op,kernel,eval,store,world}/{Cargo.toml,src/lib.rs}`, `scripts/gate.nu`.

- [ ] 0.1 Workspace manifest: members as above, `workspace.package.version = "0.0.0"`, `edition = "2024"`, `rust-version = "1.90"`, lints `unsafe_code = "forbid"`, `clippy::all = "warn"`, `[workspace.dependencies]` for `thiserror = "2"`, `serde = { version = "1", features = ["derive"] }`, `blake3 = "1"`.
- [ ] 0.2 Five crate stubs. Each `lib.rs` opens with one sentence stating the crate's responsibility from Territory (no empty placeholder docs).
- [ ] 0.3 `scripts/gate.nu`: run `cargo test --workspace`, then `cargo clippy --workspace --all-targets -- -D warnings`; print `all gates passed` at the end and fail on the first red.

Gate: `nu scripts/gate.nu` exits 0 with `all gates passed`.
Commit: `chore: workspace skeleton, five crates, gate script`.

## Phase 1 — op IR and the operator DAG (`crates/yggdrasil-op`)

Files: `src/id.rs`, `src/op.rs`, `src/dag.rs`, `tests/dag.rs`.

- [ ] 1.1 `NodeId(pub u64)`, `SubtreeHash(pub [u8; 32])`; canonical hash: blake3 over op tag, parameters as little-endian `f64::to_bits`, then input hashes in order.
- [ ] 1.2 `Op` with the first slice of the kernel vocabulary:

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
- [ ] 1.3 `Dag`:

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
- [ ] 1.4 Tests (`tests/dag.rs`):
  - `an_op_that_names_a_missing_node_is_refused`
  - `a_hash_changes_when_any_parameter_in_the_subtree_changes`
  - `appending_a_leaf_leaves_every_existing_hash_unchanged`
  - `a_two_input_op_hashes_both_inputs_in_order`
  - `an_edit_reaches_each_ancestor_once_and_no_unrelated_node`
  - `a_decoration_is_not_a_shape_input`

Gate: `cargo test -p yggdrasil-op` (6 passed).
Commit: `feat(op): op IR and the operator DAG with subtree hashes`.

## Phase 2 — kernel seam, mock backend, first mesh backend (`crates/yggdrasil-kernel`)

Files: `src/backend.rs`, `src/shape.rs`, `src/testing.rs`, `src/mesh.rs`, `tests/backend.rs`.

- [ ] 2.1 Data types: `KernelVersion(pub String)`, `Measure { bounds: Bounds, volume: f64, area: f64, centroid: [f64; 3] }`, `Mesh { positions: Vec<[f32; 3]>, indices: Vec<[u32; 3]> }`, `Profile2D`, `KernelError` (`thiserror`), with explicit variants for `NonManifoldInput` and `BackendUnavailable`.
- [ ] 2.2 The seam (one method per kept op, nothing for fillet/chamfer/draft):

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
- [ ] 2.3 `MockBackend` in `src/testing.rs`: shapes are tags; every call appends a `Call { op: &'static str }` to a shared log so evaluation counts are assertable. A `fail_next` switch produces a `KernelError` once.
- [ ] 2.4 Tests: `the_mock_backend_records_one_call_per_primitive`; `a_failing_mock_call_returns_the_backend_error_without_panicking`.

Gate: `cargo test -p yggdrasil-kernel`.
Commit: `feat(kernel): GeometryBackend seam and mock backend`.

## Phase 2.5 — boolmesh adapter (`crates/yggdrasil-kernel`, feature `mesh-backend`)

- [ ] 2.5.1 `MeshBackend` behind `#[cfg(feature = "mesh-backend")]`; dependency `boolmesh` (MPL-2.0). Primitives tessellated; `boolean` maps Union/Cut/Intersect; non-manifold input returns `KernelError::NonManifoldInput` by name; `version()` is `"mesh-backend/boolmesh-<ver>"`.
- [ ] 2.5.2 Tests: `a_box_cut_by_a_cylinder_reduces_volume_by_the_expected_fraction` (compare `measure().volume` against `a*b*c − π r² h` with a tolerance, on a through-cut), `a_non_manifold_input_is_refused_by_name`.
- [ ] 2.5.3 Any unsupported op (loft, shell, revolve) answers `KernelError::BackendUnavailable` with its op name; that is the gate for adding a second backend.

Gate: `cargo test -p yggdrasil-kernel --features mesh-backend`.
Commit: `feat(kernel): boolmesh adapter behind the mesh-backend feature`.

## Phase 3 — evaluator (`crates/yggdrasil-eval`)

Files: `src/lib.rs`, `tests/eval.rs`.

- [ ] 3.1 `CacheKey { subtree: SubtreeHash, kernel: KernelVersion }`; `Evaluator<B: GeometryBackend>` owns `HashMap<CacheKey, Arc<B::Shape>>` plus a capacity and oldest-first eviction.
- [ ] 3.2 `pub fn eval(&mut self, dag: &Dag, root: NodeId) -> Result<Arc<B::Shape>, EvalError>`: resolve inputs recursively, hash the node, hit the cache by (hash, version), else call the backend once and insert. Decorations never reach the backend; they are returned as `EvalOutput::Decor`.
- [ ] 3.3 Invalidation is by hash: an edit changes the edited node's hash and every ancestor's, so stale keys become unreachable; no explicit invalidate call exists. Eviction bounds memory.
- [ ] 3.4 Tests, counting MockBackend calls:
  - `appending_a_leaf_evaluates_only_the_leaf` (1 new call regardless of depth)
  - `editing_a_leaf_re_evaluates_the_leaf_and_every_ancestor_once` (call count == depth)
  - `two_roots_sharing_a_subtree_evaluate_it_once`
  - `a_kernel_version_change_misses_the_whole_cache`
  - `a_decoration_node_never_calls_the_backend`
  - `eviction_drops_records_without_changing_answers`

Gate: `cargo test -p yggdrasil-eval` (6 passed).
Commit: `feat(eval): evaluator keyed by subtree hash and kernel version`.

## Phase 4 — forest store in okm (`crates/yggdrasil-store`)

Files: `src/lib.rs`, `src/rows.rs`, `src/store.rs`, `tests/store.rs`.

- [ ] 4.1 Rows via okm derive: `NodeRow` keyed `(tree: u64, node: u64)` with payload = op bytes + params + anchors; `TreeRow` keyed `tree: u64` with `kind: TreeKind`; `ChunkDeltaRow` keyed `(chunk: u64, seq: u64)`; `CheckpointRow` keyed `chunk: u64`. No `String` in keys (fixed width only); names live in payloads or registry tables.
- [ ] 4.2 `pub struct OkmStore` opened over fjall at a path; `load_tree(tree) -> Vec<NodeRow>`, `append_node(tree, node)`, `append_chunk_delta(chunk, delta)`, `fold_checkpoint(chunk, checkpoint)`, `journal()` for command rows.
- [ ] 4.3 Tests on tempdir:
  - `a_tree_round_trips_through_the_store`
  - `appending_a_node_writes_exactly_one_row` (row count from a key-set scan)
  - `folding_a_chunk_replaces_its_deltas_with_one_checkpoint`
  - `the_journal_keeps_every_command_across_a_fold`

Gate: `cargo test -p yggdrasil-store`.
Commit: `feat(store): forest, chunk delta and checkpoint rows in okm`.

## Phase 5 — world: trees, roots, references, command bus (`crates/yggdrasil-world`)

Files: `src/tree.rs`, `src/root.rs`, `src/conduit.rs`, `src/command.rs`, `src/world.rs`, `tests/world.rs`.

- [ ] 5.1 `TreeId(u64)`, `TreeKind { World, Item }`, `Forest { trees: BTreeMap<TreeId, Tree> }`, `Tree { kind: TreeKind, dag: Dag, origin: RootOrigin }`.
- [ ] 5.2 Root origins and the permission table:

```rust
pub enum RootOrigin { WorldSeed, Recipe(BlueprintId), Author, Import }
pub enum SpawnRefusal { AuthorRootInWorld, RecipeRequired, MissingMaterial { short: f64 } }
pub fn spawn_root(world: &mut World, tree: TreeId, origin: RootOrigin, op: Op) -> Result<NodeId, SpawnRefusal>;
```
World tree accepts only `WorldSeed` (a seed is named by the world, e.g. a terrain chunk id or a harvested block); an item tree accepts `Recipe` (spends materials from the world inventory and requires the blueprint), `Author` and `Import` only when the tree's mode is author; `Author` inside the running world is `SpawnRefusal::AuthorRootInWorld`.
- [ ] 5.3 References and affordances:

```rust
pub struct TargetId(pub u64);
pub enum Affordance { Bearing, Walkable, Diggable, Attachable, Loftable, Sweepable, Shellable, Cuttable }
pub struct Offer { pub target: TargetId, pub kind: TargetKind, pub affords: Affordances } // bitflags
pub enum TargetKind { TerrainChunk, WallSegment, Feature { node: NodeId, name: String }, Anchor { node: NodeId, name: String } }
pub struct Reference { pub target: TargetId, pub affordance: Affordance }
```
Every op declares the affordances it consumes; a reference whose target does not offer the affordance is refused before evaluation.
- [ ] 5.4 Placement edge: `place_item(world, item: TreeId, at: TargetId, anchor: String, transform: Transform) -> Result<NodeId, WorldError>` appends one instance node to the world tree; `detach` removes it and leaves the item tree intact.
- [ ] 5.5 Command bus — the only mutation API:

```rust
pub enum Command {
    SpawnRoot { tree: TreeId, origin: RootOrigin, op: Op },
    EditNode { tree: TreeId, node: NodeId, op: Op },
    CutRegion { tree: TreeId, target: TargetId, region: Region }, // appends a negative node
    Attach { tree: TreeId, target: TargetId, anchor: String, transform: Transform },
    Detach { tree: TreeId, node: NodeId },
    Decorate { tree: TreeId, target: TargetId, anchor: String, kind: DecorationKind },
}
pub fn apply(world: &mut World, cmd: Command) -> Result<CommandOutcome, WorldError>;
```
A snapshot is `&World`; no other function mutates the forest.
- [ ] 5.6 Tests:
  - `a_world_tree_refuses_an_author_root`
  - `a_workshop_root_spends_a_recipe_and_materials`
  - `a_workshop_root_without_a_recipe_is_refused`
  - `placing_an_item_adds_one_instance_node_with_transform_and_anchor`
  - `detaching_removes_the_instance_and_keeps_the_item_tree`
  - `a_reference_without_the_affordance_is_refused_before_evaluation`
  - `a_cut_appends_a_negative_node_and_keeps_the_parent`
  - `every_mutation_goes_through_apply` (module-private fields; a compile-fail doc test or a unit test asserting only `apply` touches the DAG)

Gate: `cargo test -p yggdrasil-world`.
Commit: `feat(world): trees, root origins, references and the command bus`.

## Phase 6 — chunk deltas, folding, reference strength, collider hook (`crates/yggdrasil-world/src/chunk.rs`)

- [ ] 6.1 `ChunkId(u64)`, `ChunkState { base: Checkpoint, deltas: Vec<ChunkDelta> }`, `const FOLD_AFTER: usize = 32` (initial value; tuned by the numbers below).
- [ ] 6.2 `ColliderSink { fn rebuild(&mut self, chunk: ChunkId, mesh: &Mesh) }`; only chunks whose delta list changed call it.
- [ ] 6.3 Reference strength: `ReferenceStrength { Weak, Strong }`; a weak reference resolves to a resample (transform and anchor height re-read from the target) without re-evaluating the node; a strong reference invalidates the node and its ancestors.
- [ ] 6.4 Tests:
  - `a_cut_dirties_only_its_own_chunk`
  - `folding_happens_at_the_threshold_and_leaves_one_checkpoint`
  - `a_weak_reference_resamples_without_remeshing`
  - `only_dirty_chunks_call_the_collider_sink`
  - `the_journal_keeps_every_command_after_a_fold`

Gate: `cargo test -p yggdrasil-world`.
Commit: `feat(world): chunk deltas, folding, reference strength and collider sink`.

## Phase 7 — Bevy plugin (`crates/yggdrasil-bevy`)

- [ ] 7.1 Pin `bevy` and `avian3d` in the workspace after reading avian3d's release notes for the supported Bevy version; record the chosen pair in the commit message.
- [ ] 7.2 `YggdrasilPlugin`; components `YggdrasilTree { tree: TreeId }`, `YggdrasilNode { tree: TreeId, node: NodeId }`; an edit event spawns evaluation on `AsyncComputeTaskPool` and swaps `Mesh3d` + `MeshMaterial3d` when done; a `Collider::trimesh` is attached per chunk and rebuilt only for dirty chunks.
- [ ] 7.3 Decorations spawn as child entities on anchor transforms and carry no collider by default.
- [ ] 7.4 Headless `App` tests: `an_edit_swaps_one_mesh_and_rebuilds_one_chunk_collider`; `a_decoration_child_has_no_collider`.

Gate: `cargo test -p yggdrasil-bevy`.
Commit: `feat(bevy): plugin, async evaluation, chunk collider rebuild`.

## Phase 8 — Blender bridge (`crates/yggdrasil-blender`)

- [ ] 8.1 glTF import (`gltf` crate): a node with `extras.yggdrasil.anchors` becomes an `Import`-origin tree with anchors; `extras.yggdrasil.role = "anchor"` names sockets. Fixture under `assets/`.
- [ ] 8.2 Publish: importing a new version reuses the tree, migrates instance nodes by anchor name, and drops instances whose anchor disappeared with a stated degradation record.
- [ ] 8.3 Tests: `a_gltf_import_creates_an_import_tree_with_its_anchors`; `a_republish_keeps_instances_whose_anchor_survived`; `a_removed_anchor_produces_a_degradation_record`.

Gate: `cargo test -p yggdrasil-blender`.
Commit: `feat(blender): glTF import with anchors and publish migration`.

## P9 — deferred (do not start before P8 is green)

- Logic extension host: Wasm/script runtime on the command bus.
- Field and tag query service plus the reaction table from ADR-0001.
- Tick loop and the world authority for multiplayer write domains.
- Second authoring backend (brepkit or monstertruck per the licence decision) and the reference resolution helpers (target sampling, 2D offsets).
- Progressive preview resolution on drag.

## Numbers to capture (no optimisation before these exist)

| Where | What | Check |
|---|---|---|
| P3 | backend calls for one leaf append | `cargo test -p yggdrasil-eval -- --nocapture` prints counts |
| P3 | backend calls after editing a leaf at depth d | call count == d |
| P6 | chunks dirtied per cut, collider rebuilds per frame | test assertions above |
| P6 | folds per 1000 cuts at `FOLD_AFTER = 32` | 31 checkpoints + 8 deltas |

## Open items

- Kernel licence: brepkit is AGPL-3.0-only (commercial licence available); monstertruck is Apache-2.0 but its 0.4.3 line has no solid shell/offset operator. Decide when P2.5's adapter is in place and the second (authoring) backend is scheduled.
- Bevy / avian3d pair to pin at P7.
- Command envelope encoding (in-process enum now; wire format when P9 needs one).
- Reference naming scheme (which ids are stable across republish): fixed when P8 lands anchors, revisited when terrain chunks enter P6.
