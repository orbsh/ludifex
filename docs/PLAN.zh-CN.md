# PLAN

> **语言：** [English](PLAN.md)（主文档） · [中文](PLAN.zh-CN.md)

状态：pre-alpha。Phase 0a 与 Phase 0–8 已落地（`ludifex-ext`、`ludifex-op`、`ludifex-kernel`、`ludifex-eval`、`ludifex-store`、`ludifex-world`、`ludifex-bevy`、`ludifex-blender`）；Phase 9a–9f、Phase 10（性能路线，ADR-0007）、Phase 11（区块内容与流式渲染）、Phase 12（垂直切片）、Phase 13（地形生成）、Phase 14（键鼠输入与体素拾取）与 Phase 15（窗口应用）与 Phase 16（网格高度场地形、雕刻工具、默认漫游视角与演示地图）、Phase 17（帮助浮层、配置标签页与命令控制台）与 Phase 18（induction 形态子进程逻辑扩展）、Phase 19（主角模型、RPG/RTS 模式与相机锁定）、Phase 20（RTS 鼠标点选与框选）、Phase 21（F 键锁定热键、上帝/游戏规则与锁定 HUD）、Phase 22（滚轮缩放、自由视口、紧凑准星 HUD）、Phase 23（可拖动/缩放/旋转视口框）、Phase 24（程序化低多边体模型）、Phase 25（地形可见性）、Phase 26（CC0 木质人偶 glTF 角色）、Phase 27（算法生成的对称低多边体人形同伴）、Phase 28（算法生成木质人偶对比模型）、Phase 29（数据驱动生物规格生成器：人偶 + 鹿）Phase 30（普通人形并入生物规格 + 三角形预算）与 Phase 31（模态操作模式 + 虚拟键盘 HUD）已落地。每份文档都有英文主文档和一份 `.zh-CN.md` 中文孪生。设计讨论在 wiki（`game-design-logic.md`，小节「分层可扩展引擎：参考驱动的增量建模」）；裁决在 [adr/](adr/README.zh-CN.md)。本文件是工单：阶段按依赖顺序排列，每个阶段有自己的任务、测试和 gate。上一个阶段的 gate 不绿，下一阶段不开始。

## Territory

| Crate | 职责 | 依赖 |
|---|---|---|
| `ludifex-op` | op IR、算子 DAG、子树哈希、锚点 | — |
| `ludifex-kernel` | 几何后端 trait、mock、适配器、第二个作者后端（9f，feature 门控） | `ludifex-op` |
| `ludifex-eval` | 求值器、缓存（子树哈希 × 内核版本）、调用计数、预览公差 | `ludifex-op`、`ludifex-kernel` |
| `ludifex-store` | okm 里的森林行、区块差量、检查点 | `ludifex-op` |
| `ludifex-world` | 树、根起源、权限、参考、命令、区块状态、命令信封、带作用域的规则源、反应表、写域 | `ludifex-op`、`ludifex-eval`、`ludifex-store` |
| `ludifex-ext` | 模块清单、选择解析、内核 schedule 集合、命令发件箱与快照句柄、内容包契约、tick 计数 | Bevy |
| `ludifex-bevy` | Bevy 插件：component、异步求值、网格与 collider 切换、权威 tick 链、预览实体 | `ludifex-op`、`ludifex-kernel`、`ludifex-eval`、`ludifex-world`、`ludifex-ext`、Bevy、avian3d |
| `ludifex-blender` | 带锚点 extras 的 glTF 导入、发布语义 | `ludifex-world` |
| `ludifex-logic` | Wasm 逻辑扩展宿主：快照入、批量命令信封出、fuel 预算 | `ludifex-world`、`ludifex-ext`、wasmtime |

沿用兄弟 workspace 的约定：edition 2024，rust-version 1.97（Bevy 0.20.1 要求 1.97.1），`unsafe_code = "forbid"`，`clippy::all = "warn"`，错误用 `thiserror`，唯一的 gate 脚本在 `scripts/gate.nu`。

## 编码前钉住的事实（2026-12-16）

- okm 是存储引擎；依赖形式 `okm-core = { git = "https://github.com/orbsh/okm", branch = "main", features = ["fjall", "schema-serde"] }`。key 字段定宽；开放名通过注册表解析（模式见 krystallizer 的 `mem-core`）。
- 内核候选项与许可在 ADR-0005。第一个网格后端：boolmesh 0.2.3（MPL-2.0，要求流形输入）。第一个作者后端（日后）：按许可裁决选 brepkit 或 monstertruck。
- Bevy 0.20.1（`default-features = false`，启用 `std`）在 Phase 0a 钉住；avian3d 0.8.0 声明 `bevy ^0.20`，所以这一对现在就记下来（ADR-0006）。

## Phase 0a — 基于 Bevy 的模块扩展架构（`crates/ludifex-ext`）— 已落地 2026-12-19

由 2026-12-19 的裁决（ADR-0006）提前到 P0 之前。Files: `Cargo.toml`, `crates/ludifex-ext/{Cargo.toml,src/{lib,manifest,registry,schedule}.rs}`, `crates/ludifex-ext/tests/{modules,schedule}.rs`, `scripts/gate.nu`。

- [x] 0a.1 Workspace 清单：含 `ludifex-ext`，edition 2024，rust-version 1.97，lints，`bevy 0.20.1` 与 `thiserror 2`；gate 脚本 `scripts/gate.nu`（先测试，再 clippy `-D warnings`）。
- [x] 0a.2 `ModuleManifest { id, version, requires }`、`ModuleId` 与 `Module` trait（清单 + `build(&self, app)`）。
- [x] 0a.3 `ModuleRegistry` / `ModuleSet` / `resolve` / `apply`：对 `requires` 求闭包，依赖在前、同层字典序；选中的未知模块 / 缺失依赖 / 依赖成环都在安装前拒绝；重复 id 拒绝。
- [x] 0a.4 内核 schedule 契约：`LudifexSet::{Emit, Apply, Publish}` 在 `FixedUpdate` 中串链，`CommandOut<C>` 发件箱，`Snapshot<S>` 读句柄。
- [x] 0a.5 测试：7 个注册表测试（选择、依赖顺序、顺序无关、未知模块、缺失依赖、成环、重复）和 3 个 schedule 测试（命令在同一 tick 内被应用并发布、集合顺序、读者读到已发布快照）。

Gate: `cargo test -p ludifex-ext`（10 passed）。
Commit: `feat(ext): module manifests, selection resolution and kernel schedule sets`。

## Phase 0 — workspace 与 gate — 已落地 2026-12-28

Files: `Cargo.toml`, `crates/ludifex-{op,kernel,eval,store,world}/{Cargo.toml,src/lib.rs}`, `scripts/gate.nu`。

- [x] 0.1 Workspace 清单：把五个 P0 crate 桩与 `ludifex-ext` 一起列为 member，`workspace.package.version = "0.0.0"`，`edition = "2024"`，`rust-version = "1.97"`，lints `unsafe_code = "forbid"`，`clippy::all = "warn"`；`[workspace.dependencies]` 已有 `bevy = "0.20.1"` 与 `thiserror = "2"`；`serde = { version = "1", features = ["derive"] }` 与 `blake3 = "1"` 在第一个 crate 用到时再加（`blake3 = "1"` 在 Phase 1 加上；`serde` 尚未用到）。
- [x] 0.2 五个 crate 桩。每个 `lib.rs` 开头用一句话写清 Territory 里该 crate 的职责（不留空占位文档）。
- [x] 0.3 `scripts/gate.nu`：先 `cargo test --workspace`，再 `cargo clippy --workspace --all-targets -- -D warnings`；最后打印 `all gates passed`，遇到第一个失败就退出。

Gate: `nu scripts/gate.nu` 退出码 0 并打印 `all gates passed`。
Commit: `chore: workspace skeleton, five crates, gate script`。

## Phase 1 — op IR 与算子 DAG（`crates/ludifex-op`）— 已落地 2026-12-28

Files: `src/id.rs`, `src/op.rs`, `src/dag.rs`, `tests/dag.rs`。

- [x] 1.1 `NodeId(pub u64)`、`SubtreeHash(pub [u8; 32])`；规范哈希：blake3 依次覆盖 op 标签、参数的小端 `f64::to_bits`、按顺序的输入哈希。
- [x] 1.2 内核词汇的第一片 `Op`：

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
管与螺旋是 `Sweep` 上的路径构造器（螺旋由轴/螺距/圈数生成），不是新变体。倒圆、倒角、拔模不在这个 enum 里（ADR-0005）。
- [x] 1.3 `Dag`：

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
`Dag` 带反向索引（`child → parents`），在 append 与 edit 时更新。装饰节点绝不被接受为形状输入；任何点名不存在节点的 op 被拒绝。
- [x] 1.4 测试（`tests/dag.rs`）：
  - `an_op_that_names_a_missing_node_is_refused`
  - `a_hash_changes_when_any_parameter_in_the_subtree_changes`
  - `appending_a_leaf_leaves_every_existing_hash_unchanged`
  - `a_two_input_op_hashes_both_inputs_in_order`
  - `an_edit_reaches_each_ancestor_once_and_no_unrelated_node`
  - `a_decoration_is_not_a_shape_input`
  - `an_edit_that_would_form_a_cycle_is_refused`（随实现补上；`edit` 拒绝输入为节点自身或其祖先）

Gate: `cargo test -p ludifex-op`（7 passed）。
Commit: `feat(op): op IR and the operator DAG with subtree hashes`。

## Phase 2 — 内核缝、mock 后端、第一个网格后端（`crates/ludifex-kernel`）— 已落地 2026-12-28

Files: `src/backend.rs`, `src/shape.rs`, `src/testing.rs`, `src/mesh.rs`, `tests/backend.rs`。

- [x] 2.1 数据类型：`KernelVersion(pub String)`、`Measure { bounds: Bounds, volume: f64, area: f64, centroid: [f64; 3] }`、`Mesh { positions: Vec<[f32; 3]>, indices: Vec<[u32; 3]> }`、`Profile2D`、`KernelError`（`thiserror`），为 `NonManifoldInput` 和 `BackendUnavailable` 给显式变体。
- [x] 2.2 缝（每个保留 op 一个方法，不给倒圆/倒角/拔模）：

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
关联类型 `Shape` 让后端句柄保持不透明，也让 IR 不含后端类型。
- [x] 2.3 `src/testing.rs` 里的 `MockBackend`：形状是标签；每次调用向共享日志追加一条 `Call { op: &'static str }`，让求值次数可断言。`fail_next` 开关制造一次 `KernelError`。`measure` 与 `tessellate` 也记日志；只有返回 `Result` 的调用能失败。
- [x] 2.4 测试：`the_mock_backend_records_one_call_per_primitive`；`a_failing_mock_call_returns_the_backend_error_without_panicking`。

Gate: `cargo test -p ludifex-kernel`（2 passed）。
Commit: `feat(kernel): GeometryBackend seam and mock backend`。

## Phase 2.5 — boolmesh 适配器（`crates/ludifex-kernel`，feature `mesh-backend`）— 已落地 2026-12-28

- [x] 2.5.1 `MeshBackend` 放在 `#[cfg(feature = "mesh-backend")]` 后面；依赖 `boolmesh`（MPL-2.0）。图元网格化；`boolean` 映射 Union/Cut/Intersect；非流形输入按名返回 `KernelError::NonManifoldInput`；`version()` 是 `"mesh-backend/boolmesh-<ver>"`。
- [x] 2.5.2 测试：`a_box_cut_by_a_cylinder_reduces_volume_by_the_expected_fraction`（对贯穿切口，用容差比较 `measure().volume` 与 `a*b*c − π r² h`）、`a_non_manifold_input_is_refused_by_name`。
- [x] 2.5.3 任何不支持的 op（放样、shell、旋转）带 op 名答 `KernelError::BackendUnavailable`；这是加第二个后端的门槛。（extrude、sweep、offset、section 同样作答；七个都由 `an_unsupported_op_is_refused_by_name` 覆盖。）

Gate: `cargo test -p ludifex-kernel --features mesh-backend`（5 passed）。
Commit: `feat(kernel): boolmesh adapter behind the mesh-backend feature`。

## Phase 3 — 求值器（`crates/ludifex-eval`）— 已落地 2026-12-28

Files: `src/lib.rs`, `tests/eval.rs`。

- [x] 3.1 `CacheKey { subtree: SubtreeHash, kernel: KernelVersion }`；`Evaluator<B: GeometryBackend>` 拥有 `HashMap<CacheKey, Arc<B::Shape>>`，外加容量和最早优先淘汰。
- [x] 3.2 `pub fn eval(&mut self, dag: &Dag, root: NodeId) -> Result<EvalOutput<B::Shape>, EvalError>`：递归解析输入，对节点求哈希，按 (hash, version) 命中缓存，否则调用后端一次并插入。`EvalOutput` 是 `Shape(Arc<B::Shape>) | Profile(Profile2D) | Decor(Decor)`：装饰从不进后端；剖面节点产出 `Profile2D`（暂不缓存，把剖面喂给形状 op 会得到 `EvalError::NotAShape`）。
- [x] 3.3 失效按哈希发生：一次编辑改变被编辑节点和每个祖先的哈希，旧 key 变得不可达；不存在显式的 invalidate 调用。淘汰限制内存。
- [x] 3.4 测试（统计 MockBackend 调用数；版本变化测试用到新增的 `MockBackend::set_version`）：
  - `appending_a_leaf_evaluates_only_the_leaf`（无论深度，新增 1 次调用）
  - `editing_a_leaf_re_evaluates_the_leaf_and_every_ancestor_once`（调用数 == 深度）
  - `two_roots_sharing_a_subtree_evaluate_it_once`
  - `a_kernel_version_change_misses_the_whole_cache`
  - `a_decoration_node_never_calls_the_backend`
  - `eviction_drops_records_without_changing_answers`

Gate: `cargo test -p ludifex-eval`（6 passed）。
Commit: `feat(eval): evaluator keyed by subtree hash and kernel version`。

## Phase 4 — okm 里的森林存储（`crates/ludifex-store`）— 已落地 2026-12-28

Files: `src/lib.rs`, `src/rows.rs`, `src/store.rs`, `tests/store.rs`。

- [x] 4.1 通过 okm derive 定义行：`NodeRow` 键 `(tree: u64, node: u64)`，payload = op 字节 + 参数 + 锚点；`TreeRow` 键 `tree: u64`，`kind: TreeKind`；`ChunkDeltaRow` 键 `(chunk: u64, seq: u64)`；`CheckpointRow` 键 `chunk: u64`。键里没有 `String`（只定宽）；名字活在 payload 或注册表里。（命名空间 60–64；payload 用 `okm_core::Bytes`；`TreeKind` 以 `u8` 码存储，因为 okm derive 没有 enum 字段类型；`JournalRow` 键是分配的 `seq`。）
- [x] 4.2 `pub struct OkmStore` 在某个路径上以 fjall 打开；`load_tree(tree) -> Vec<NodeRow>`、`append_node(tree, node)`、`append_chunk_delta(chunk, delta)`、`fold_checkpoint(chunk, checkpoint)`、`journal()` 取命令行。（另有 `put_tree` / `tree_kind`、按键集扫描的 `node_count`、`chunk_deltas`、`checkpoint`，以及分配 seq 的 `append_command`；`fold_checkpoint` 把 checkpoint 写入与 delta 清除放进一个 `Batch`。）
- [x] 4.3 在临时目录上的测试：
  - `a_tree_round_trips_through_the_store`
  - `appending_a_node_writes_exactly_one_row`（通过键集扫描数行）
  - `folding_a_chunk_replaces_its_deltas_with_one_checkpoint`
  - `the_journal_keeps_every_command_across_a_fold`

Gate: `cargo test -p ludifex-store`（4 passed）。
Commit: `feat(store): forest, chunk delta and checkpoint rows in okm`。

## Phase 5 — world：树、根、参考、命令总线（`crates/ludifex-world`）— 已落地 2026-12-28

Files: `src/tree.rs`, `src/root.rs`, `src/conduit.rs`, `src/command.rs`, `src/world.rs`, `tests/world.rs`。

- [x] 5.1 `TreeId(u64)`、`TreeKind { World, Item }`、`Forest { trees: BTreeMap<TreeId, Tree> }`、`Tree { kind: TreeKind, dag: Dag, origin: RootOrigin }`。（为 5.2 的权限表给 `Tree` 加了 `TreeMode { Runtime, Author }`；`origin` 在根落地前是 `Option<RootOrigin>`；`Transform` 是本 crate 的普通结构（平移加四元数），crate 不依赖 Bevy。）
- [x] 5.2 根起源与权限表：

```rust
pub enum RootOrigin { WorldSeed, Recipe(BlueprintId), Author, Import }
pub enum SpawnRefusal { AuthorRootInWorld, RecipeRequired, MissingMaterial { short: f64 } }
pub fn spawn_root(world: &mut World, tree: TreeId, origin: RootOrigin, op: Op) -> Result<NodeId, SpawnRefusal>;
```
世界树只接受 `WorldSeed`（种子由世界命名，例如地形区块 id 或采下的方块）；物品树接受 `Recipe`（从世界库存扣材料并要求蓝图），`Author` 与 `Import` 只在树处于作者模式时接受；运行中的世界里出现 `Author` 是 `SpawnRefusal::AuthorRootInWorld`。（`SpawnRefusal` 另有 `SeedRequired`、`UnknownTree`、`InvalidOp(OpError)`；配方存在 `World` 的表 `BlueprintId → Recipe { material, cost }` 里，材料存在按 `MaterialId` 索引的 `World` 库存里。）
- [x] 5.3 参考与 affordance：

```rust
pub struct TargetId(pub u64);
pub enum Affordance { Bearing, Walkable, Diggable, Attachable, Loftable, Sweepable, Shellable, Cuttable }
pub struct Offer { pub target: TargetId, pub kind: TargetKind, pub affords: Affordances } // bitflags
pub enum TargetKind { TerrainChunk, WallSegment, Feature { node: NodeId, name: String }, Anchor { node: NodeId, name: String } }
pub struct Reference { pub target: TargetId, pub affordance: Affordance }
```
每个 op 声明它消费的 affordance；参考的目标不提供该 affordance 时，在求值前拒绝。（`consumed_affordance(op)` 把 Cut 映到 Cuttable、Loft 到 Loftable、Sweep 到 Sweepable、Shell 到 Shellable；`Affordances` 是手写 bitflags newtype；`World::check_reference` 在动 DAG 之前拒绝。）
- [x] 5.4 摆放边：`place_item(world, item: TreeId, at: TargetId, anchor: String, transform: Transform) -> Result<NodeId, WorldError>` 向世界树追加一个实例节点；`detach` 移除它并保持物品树完整。（`ludifex-op` 新增 `Op::Instance { blueprint, anchor, translation, rotation }`；`Dag::remove` 只移除无人引用的节点，被引用时拒绝；`place_item` 与 `detach` 走 `apply`。）
- [x] 5.5 命令总线——唯一的修改 API：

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
快照是 `&World`；没有别的函数修改森林。（`Attach` 加了 `item: TreeId`；`Region` 是目标局部坐标系里的盒尺寸；`CutRegion` 追加一个切盒节点再加覆盖目标节点的 `Boolean Cut` 节点；`Decorate` 先核对目标锚点名再追加 `Op::Decor`。）
- [x] 5.6 测试：
  - `a_world_tree_refuses_an_author_root`
  - `a_workshop_root_spends_a_recipe_and_materials`
  - `a_workshop_root_without_a_recipe_is_refused`
  - `placing_an_item_adds_one_instance_node_with_transform_and_anchor`
  - `detaching_removes_the_instance_and_keeps_the_item_tree`
  - `a_reference_without_the_affordance_is_refused_before_evaluation`
  - `a_cut_appends_a_negative_node_and_keeps_the_parent`
  - `every_mutation_goes_through_apply`（模块私有字段；一个 compile-fail doctest 或断言只有 `apply` 碰 DAG 的单元测试）（crate 根的 compile-fail doctest 加单元测试）

Gate: `cargo test -p ludifex-world`（8 passed + 1 compile-fail doctest）。
Commit: `feat(world): trees, root origins, references and the command bus`。

## Phase 6 — 区块差量、折叠、参考强度、collider 钩子（`crates/ludifex-world/src/chunk.rs`）— 已落地 2026-12-28

- [x] 6.1 `ChunkId(u64)`、`ChunkState { base: Checkpoint, deltas: Vec<ChunkDelta> }`、`const FOLD_AFTER: usize = 32`（初值；由下面的数字调）。（`Checkpoint` 目前是 `{ folded: usize }`——折叠后的网格烘焙等 Phase 7 接上求值器；`ChunkDelta` 是 `{ tree, node }`；`Offer` 加了 `chunk: ChunkId`，因为每个目标都位于一个区块里。）
- [x] 6.2 `ColliderSink { fn rebuild(&mut self, chunk: ChunkId, mesh: &Mesh) }`；只有差量表变了的区块才调用它。（`World::rebuild_dirty(sink, mesh_of) -> Vec<ChunkId>` 清空 dirty 集，对每个脏区块向 `mesh_of` 要一次网格并返回重建的区块列表；本 crate 为 `Mesh` 加了 `ludifex-kernel` 依赖。）
- [x] 6.3 参考强度：`ReferenceStrength { Weak, Strong }`；弱参考解析为重采样（从目标重读变换和锚点高度），不求值节点；强参考使节点及其祖先失效。（`Command::Attach` 加了 `strength`（`place_item` 助手用 Strong）；每个摆放记为 `Placement { target, anchor, local, current, strength, chunk }`；`World::resolve_reference(target, anchor_position)` 返回 `Resolution::Resampled`（重写 `current`，DAG 哈希与区块不动）或 `Resolution::Invalidated`（重写实例节点，使节点与祖先哈希改变，并记一条区块差量）；`World::journal()` 保存每条已执行 `Command`，折叠不碰它。）
- [x] 6.4 测试：
  - `a_cut_dirties_only_its_own_chunk`
  - `folding_happens_at_the_threshold_and_leaves_one_checkpoint`
  - `a_weak_reference_resamples_without_remeshing`
  - `only_dirty_chunks_call_the_collider_sink`
  - `the_journal_keeps_every_command_after_a_fold`
  - （另加 `a_strong_reference_invalidates_and_dirties_its_chunk`）

Gate: `cargo test -p ludifex-world`（14 passed + 1 compile-fail doctest）。
Commit: `feat(world): chunk deltas, folding, reference strength and collider sink`。

## Phase 7 — Bevy 插件（`crates/ludifex-bevy`）— 已落地 2026-12-28

- [x] 7.1 使用 Phase 0a 钉住的一对（`bevy 0.20.1`、`avian3d 0.8.0`）；只有 lock 移动时才重读 avian3d 的 release notes，并在提交信息里记下这一对。（Feature：bevy 在 workspace `std` 之上加 `bevy_log` + `bevy_asset` + `bevy_mesh` + `bevy_pbr`；avian3d `default-features = false`，带 `3d`、`parry-f32`、`collider-from-mesh`。）
- [x] 7.2 `LudifexPlugin`；component `LudifexTree { tree: TreeId }`、`LudifexNode { tree: TreeId, node: NodeId }`；一次编辑事件在 `AsyncComputeTaskPool` 上发起求值，完成后切换 `Mesh3d` + `MeshMaterial3d`；每个区块挂一个 `Collider::trimesh`，只为变脏的区块重建。（`LudifexPlugin<B: GeometryBackend + Clone>` 持有 `LudifexWorld(World)` 资源与共享 `Evaluator<B>`；`LudifexEdit { command, tree, node }` 是编辑消息——经 `ludifex_world::apply` 应用命令，克隆该树的 DAG（`Dag` 加了 `Clone`）在 `AsyncComputeTaskPool` 上求值，`poll_evaluations` 看 `is_finished()` 后 `block_on`；collider 用 `Collider::try_trimesh` 从完成的网格为 `rebuild_dirty` 报的每个区块构建——区块级网格求值仍是替身；`LudifexChunk { chunk }` 标记区块实体；build 里调用 `ludifex_ext::configure_kernel_schedule`。）
- [x] 7.3 装饰作为子实体生成在锚点变换上，默认不带 collider。（装饰节点生成 `(ChildOf(node_entity), Transform::default())`——锚点变换是父实体的——不带 `Collider`。）
- [x] 7.4 无头 `App` 测试：`an_edit_swaps_one_mesh_and_rebuilds_one_chunk_collider`；`a_decoration_child_has_no_collider`。

Gate: `cargo test -p ludifex-bevy`（2 passed）。
Commit: `feat(bevy): plugin, async evaluation, chunk collider rebuild`。

## Phase 8 — Blender 桥（`crates/ludifex-blender`）— 已落地 2026-12-28

- [x] 8.1 glTF 导入（`gltf` crate）：带 `extras.ludifex.anchors` 的节点成为带锚点的 `Import` 起源树；`extras.ludifex.role = "anchor"` 命名插槽。夹具放在 `assets/`。（`import_gltf(world, bytes) -> Result<TreeId, ImportError>` 新建一棵作者模式 Item 树；anchors 数组条目是 `{ name, translation?, rotation? }`；anchor-role 节点按节点名与节点分解后的 transform 贡献一个锚点；重名锚点被拒。`ludifex-world` 在 `Tree` 上加了 `Anchor { name, transform }`（`anchors()`、`anchor(name)`）、`Dag::nodes()`、`Command::PublishAnchors { tree, anchors }` 与 `CommandOutcome::Published(PublishReport)`（outcome 不再 `Copy`）、`WorldError::NotAuthorMode`、`Degradation::AnchorRemoved { tree, node, anchor }` 与 `PublishReport { kept, dropped }`；publish 拒绝非 Item 或非作者模式树，置 origin 为 `Import`，锚点名消失的实例连同 placement 与区块差量一并移除。夹具：`crates/ludifex-blender/assets/vehicle.gltf`、`vehicle-v2.gltf`。）
- [x] 8.2 发布：导入新版本复用该树，按锚点名迁移实例节点，锚点消失的实例被丢弃并留下写明的退化记录。（`republish_gltf(world, tree, bytes) -> Result<PublishReport, ImportError>` 走 `Command::PublishAnchors`。）
- [x] 8.3 测试：`a_gltf_import_creates_an_import_tree_with_its_anchors`；`a_republish_keeps_instances_whose_anchor_survived`；`a_removed_anchor_produces_a_degradation_record`；（另加 `a_runtime_tree_refuses_a_publish`）。

Gate: `cargo test -p ludifex-blender`（4 passed）。
Commit: `feat(blender): glTF import with anchors and publish migration`。

## Phase 9 — 规则源、逻辑宿主、tick 权限、预览、第二后端（9a–9f 已于 2026-12-28 落地）

顺序：9a → 9b → 9c → 9d → 9e；9f 受许可裁决约束，9b 之后可独立做。每个子阶段有自己的 gate 与 commit。

### Phase 9a — 命令信封（`crates/ludifex-world/src/envelope.rs`）— 已落地 2026-12-28

- [x] 9a.1 `ClientId(pub u64)` 与 `Envelope { issuer: ClientId, command: Command }`；线上类型（`Op`、`Primitive`、`BoolOp`、`Axis`、`Plane`、`Decor`、`Instance`、`Transform`、`Anchor`、`Region`、`DecorationKind`、`ReferenceStrength`、`Command`，以及它们携带的 id 与 `RootOrigin`）加 `serde` derive；workspace 依赖 `serde = { version = "1", features = ["derive"] }` 与 `postcard = { version = "1", default-features = false, features = ["use-std"] }`（解析到 1.2.0）。
- [x] 9a.2 `encode_envelope(&Envelope) -> Vec<u8>` / `decode_envelope(&[u8]) -> Result<Envelope, EnvelopeError>`：4 字节 magic `LDFX`、`u16` 协议版本 = 1、postcard 载荷；`EnvelopeError::{Malformed, UnknownVersion(u16)}`；线上类型的 enum 变体顺序只许追加（模块文档写明）。解码拒绝过短头、bad magic、非 1 版本、截断载荷与尾随字节。
- [x] 9a.3 日志按信封存取：`OkmStore::append_command` 收 `&[u8]`；`World::journal()` 产出 `Envelope` 记录（本地 `apply` 的 issuer 为 `ClientId::LOCAL` 即 `ClientId(0)`）；回放逐行解码并按序重放。（`ludifex-world` 为 journal 行测试加 dev 依赖 `ludifex-store` 与 `tempfile`。）
- [x] 9a.4 测试：`every_command_variant_round_trips_through_the_envelope`；`an_unknown_envelope_version_is_refused`；`a_journal_row_decodes_back_to_the_applied_envelope`；`replaying_the_journal_reproduces_the_snapshot`。

Gate: `cargo test -p ludifex-world`（4 envelope + 14 world + 1 compile-fail；`ludifex-store` 改 `&[u8]` 后 4 passed）。
Commit: `feat(world): versioned command envelope on the journal wire`。

### Phase 9b — 场与标签查询、带作用域的规则源、反应表（`crates/ludifex-world/src/{scope.rs,reaction.rs}`）— 已落地 2026-12-28

- [x] 9b.1 `Tag(String)`、`Tags`（集合）、`ScopeId(pub u64)`、`ScopeKind { Plot, Domain }`、`Scope { kind, volume: Aabb, tags: Tags, modules: Vec<ModuleName> }`、`Aabb { min: [f64; 3], max: [f64; 3] }`；world 里的 `ModuleName(pub String)`（ext 的 `ModuleId` 在边界转换）；命令 `AddScope { scope }` → `CommandOutcome::ScopeAdded(ScopeId)`、`MoveScope { scope, offset: [f64; 3] }` → `ScopeMoved`、`RemoveScope { scope }` → `ScopeRemoved`（未知 id 报 `WorldError::UnknownScope`）；`CommandOutcome` 去掉 `Eq`（`Acted` 带 `f64` 修正）。
- [x] 9b.2 场与标签查询服务：`World::scopes_at(point: [f64; 3]) -> Vec<ScopeId>`、`World::tags_at(point) -> Tags`（包含该点的作用域标签并集）、`World::scope(id)`，以及 `set_reaction_table` / `reaction_table`（内容数据，像 recipes 与 offers 一样载入）。
- [x] 9b.3 反应表（数据，从内容包载入）：`Reaction { Allow, Deny, Modify { stat: String, delta: f64 }, Suppress { tag: Tag } }`、`EvaluationPoint { Actor, Target, Both }`、`Rule { action: Tag, source: Tag, at: EvaluationPoint, reaction: Reaction }`、`ReactionTable { rows: Vec<Rule> }`；反制写成显式 `Suppress` 行（被压制的 `source` 标签不再作为规则源——不用隐藏优先级数字）；数值修正按表序叠加。替身 `Act` 只采一个点，因此每个 `EvaluationPoint` 都落到该点；`Modify` 行产生 `Modifier { stat, delta }` 与 `Verdict { modifiers }`。
- [x] 9b.4 判定点收在 `apply` 的 authority check：`Command::Act { at: [f64; 3], tags: Tags, module: ModuleName }`（玩法模块落地前作为模块命令的替身）先查该点各作用域的模块集（模块列表非空且不含该动作模块时拒绝：`WorldError::ModuleNotInScope { module }`），再对每个存活的作用域标签求反应——否决优先（任一 `Deny` 压过 `Allow`/`Modify`，拒绝为 `WorldError::ReactionDenied { action, scope_tag }`），否则 `CommandOutcome::Acted(Verdict { modifiers: Vec<Modifier> })`。先收集 `Suppress` 行，再对剩余标签求 `Deny`/`Modify`；作用域尚无锚点绑定（移动领域靠 `MoveScope`，内容技能可发此命令）。
- [x] 9b.5 测试：`tags_at_is_the_union_of_scopes_at_the_point`；`an_anti_magic_scope_refuses_a_magic_action`；`veto_wins_over_a_granting_scope`；`a_suppress_rule_suppresses_the_denying_scope`；`modifiers_stack_in_table_order`；`a_scope_without_the_module_refuses_its_action`；`moving_a_scope_moves_its_refusal_boundary`；`a_plot_scope_uses_the_same_reaction_table`。

Gate: `cargo test -p ludifex-world`（8 rules + 4 envelope + 14 world + 1 compile-fail）。
Commit: `feat(world): scoped rule sources, field queries and the reaction table`。

### Phase 9c — 逻辑扩展宿主（`crates/ludifex-logic`）与包契约（`crates/ludifex-ext/src/pack.rs`）— 已落地 2026-12-28

- [x] 9c.1 内容包与逻辑扩展共用的发布/版本契约：`PackId(String)`、`PackVersion`、`VersionRange`、`PackManifest { id, version, source: String, compat: VersionRange }`、`PackRefusal { Incompatible { required, host }, Recalled, UnknownSource }`；`admit(&PackManifest, host: &PackVersion, recalled: bool) -> Result<Admitted, PackRefusal>`（撤回是注册表标志，作为参数传给 `admit`；空 source 报 `UnknownSource`）。
- [x] 9c.2 基于 wasmtime 41.0.4（声明 41.0.3，features `std`、`runtime`、`cranelift`、`wat`，`default-features = false`）的 `ludifex-logic` 宿主：经安全的 `Module::new` 从校验过的 Wasm 加载（接受 WAT 文本），不用 `Module::deserialize`——2026-12-28 裁决：`Module::deserialize` 是 `unsafe fn`，wasmtime 禁止对它喂不可信输入，而逻辑扩展是玩家发布内容，所以保持 `unsafe_code = "forbid"`，AOT 测试改为 `a_module_is_validated_before_it_loads`。guest 导出 `memory` 与 `tick(i64)`，只有两个 import：`ludifex.snapshot(ptr, cap) -> i32` 每个扩展每 tick 把快照字节拷进 guest 内存一次（每 tick 一份共享 `Arc<Vec<u8>>`）；`ludifex.emit(ptr, len) -> i32` 记录 guest 内存中的一个字节区间作为本 tick 的 `[u32 LE len][envelope bytes]` 帧批（不拷贝：调用返回后宿主直接对 guest 内存切片就地解码）；`TickReport.runs` 的 `RunStat { snapshot_reads, emit_calls }` 断言每扩展每 tick 一次入、一批出；解码后的信封交回调用方，宿主不自己应用。
- [x] 9c.3 限额与隔离：每 tick fuel 预算（`Config::consume_fuel(true)`、`Store::set_fuel`，默认 1_000_000，`with_fuel`），暂无 epoch；fuel 耗尽的 guest trap（`Trap::OutOfFuel`）变成 `LogicError::FuelExhausted`，本 tick 其他扩展照常跑；其他 trap 为 `LogicError::Trap`；两个允许 import 之外的 import 在 `add` 时链接失败；畸形信封帧记为 `LogicError::MalformedCommand` 并跳过；guest 内存写入到不了世界状态（宿主不持有世界，快照是拷进去的）。
- [x] 9c.4 测试（`crates/ludifex-logic/tests/logic.rs` 内联构造 WAT 夹具）：`a_tick_emits_its_commands_in_one_batch`；`a_fuel_exhausted_extension_does_not_stall_the_tick`；`an_extension_cannot_import_anything_beyond_snapshot_and_emit`；`a_malformed_command_from_an_extension_is_refused_not_trusted`；`an_extension_cannot_mutate_the_world_except_by_command`；`a_module_is_validated_before_it_loads`；`an_incompatible_pack_is_refused_at_load`；`a_recalled_pack_is_refused_at_load`；`ludifex-ext/tests/pack.rs` 的包测试：`an_incompatible_pack_version_is_refused`、`a_recalled_pack_is_refused_at_load`、`a_content_pack_and_a_logic_extension_share_the_same_manifest`、`a_pack_without_a_source_is_refused`。

Gate: `cargo test -p ludifex-logic`（8 passed）与 `cargo test -p ludifex-ext`（14 passed）。
Commit: `feat(logic): wasm extension host on the command bus with a shared pack contract`。

### Phase 9d — tick 循环与多人写域的世界权限（`crates/ludifex-ext`、`crates/ludifex-world/src/authority.rs`、`crates/ludifex-bevy`）— 已落地 2026-12-28

- [x] 9d.1 tick 循环：`Tick(pub u64)` 每次内核链运行于 `LudifexSet::Apply` 时加一（由 `configure_kernel_schedule` 安装），`Snapshot<S>` 携带 tick 号；`ludifex-bevy` 在 `FixedUpdate` 装权威链（Emit：逻辑宿主读上次发布的快照 tick 并推 `CommandOut<Envelope>`；Apply：authority check 与 `apply_from`；Publish：替换插件暴露的只读 `Snapshot<LudifexSnapshot>`）。
- [x] 9d.2 写域：`WriteDomainId(pub u64)`、`WriteDomain { owner: ClientId, trees: BTreeSet<TreeId> }`；`World::grant_write(domain)`；`apply_from(world, issuer, command)` 检查命令改动的每棵树都归 issuer 所有，否则 `WorldError::NotYourWriteDomain { issuer, tree }`；`apply(world, command)` 即 `apply_from(world, ClientId(0), command)`（本地 issuer 有全权）；信封保留 issuer，回放与远端客户端走同一条路。
- [x] 9d.3 测试：`the_tick_counter_advances_once_per_kernel_chain_run`；`a_client_cannot_mutate_a_tree_outside_its_write_domain`；`an_owner_writes_inside_its_domain`；`a_local_issuer_has_full_authority`；`an_extension_command_emitted_in_tick_n_lands_in_the_same_chain`。

Gate: `cargo test -p ludifex-world`（3 authority + 8 rules + 4 envelope + 14 world + 1 compile-fail）、`cargo test -p ludifex-ext`（4 schedule + 7 modules + 4 pack）、`cargo test -p ludifex-bevy`（3 passed）。插件快照 `LudifexSnapshot { trees, journal_len }` 随 `Snapshot<LudifexSnapshot>` 携带 tick 号，经 postcard 序列化为逻辑扩展可读的快照字节；`LudifexLogic` 暴露已安装宿主（`with_logic`）。
Commit: `feat(world): tick loop and write-domain authority per issuer`。

### Phase 9e — 拖拽时的渐进预览精度（`crates/ludifex-eval`、`crates/ludifex-bevy`）— 已落地 2026-12-28

- [x] 9e.1 求值器的预览策略：`Tessellation { Draft, Final(f64) }`（`Draft` 用 `DRAFT_TOLERANCE = 0.25`；`Evaluator::mesh(dag, root, tessellation)` 一次完成求值与三角化）；draft 在克隆的世界上求值，绝不写命令、区块差量或日志行。最终编辑求值用 `Tessellation::Final(插件公差)`。
- [x] 9e.2 Bevy：`LudifexPreview { tree, command, tolerance: Tessellation }` 同时是消息和预览实体组件：它从丢弃的 `World` 克隆生成/替换预览实体（Mesh3d 加材质，无 collider、无 `LudifexNode`、不进世界）；拖拽结束发一条 `LudifexEdit` 提交命令，`apply_edits` 把预览实体 despawn，节点实体上换上最终网格。
- [x] 9e.3 测试：`a_preview_evaluates_and_writes_no_command_or_journal_row`；`a_settled_drag_commits_one_command_and_drops_the_preview`；`a_preview_entity_has_no_collider`。

Gate: `cargo test -p ludifex-eval`（8 passed）与 `cargo test -p ludifex-bevy`（6 passed）。`Tree`、`Forest`、`World` 派生 `Clone` 供预览拷贝；`LudifexPreview` 注册为消息并兼作预览组件。
Commit: `feat(eval): draft preview tolerance and settle-to-commit in the plugin`。

### Phase 9f —— mesh authoring 后端与参考解析辅助（`crates/ludifex-kernel`、`crates/ludifex-world/src/sampling.rs`）— 已落地 2026-12-28

- [x] 9f.1 修订 ADR-0005（2026-12-28 已记）：authoring 后端是 mesh 后端（boolmesh 上的 `MeshBackend`，feature `mesh-backend`）；不需要 B-rep 内核或许可裁决。Blender 的 glTF 导入保持网格原生；B-rep 后端（brepkit/monstertruck）等出现精确曲面或 CAD 导入需求时再议。mesh 后端做不到的算子按名返回 `KernelError::BackendUnavailable` 并列出。
- [x] 9f.2 `mesh-backend` 下的 `MeshBackend` authoring 算子：多边形 profile 加 extrude/revolve/sweep/loft 生成封闭三角网格；布尔继续用 boolmesh；shell/offset 用网格偏移（角度加权顶点法线或对相邻面法线做最小二乘解）加布尔切/并形成空腔；section 用平面截三角形得到 `Profile2D`；measure 从网格算；`version()` 报 `mesh-backend/boolmesh-<版本>`。非流形输入按名拒收（`NonManifoldInput`）；不支持的算子返回 `BackendUnavailable`。
- [x] 9f.3 world 里的参考解析辅助：`TargetSample { point: [f64; 3], normal: [f64; 3], tangent: [f64; 3] }`；`World::sample_target(target, at: [f64; 2]) -> Option<TargetSample>` 支持 `TerrainChunk` 与 `WallSegment` 目标（chunk/墙平面由 offer 的 chunk 推出）；`offset_2d(&TargetSample, offset: [f64; 2]) -> [f64; 3]` 留在目标平面上；`WorldError::UnsampledTarget(TargetId)`。
- [x] 9f.4 测试：kernel `an_extruded_box_measures_its_volume`；`a_shell_leaves_a_cavity_volume`；`the_backend_names_every_op_it_cannot_do`；world `a_sampled_wall_segment_gives_point_normal_tangent`；`a_two_d_offset_stays_on_the_target_plane`。

Gate: ADR-0005 已修订；`cargo test -p ludifex-kernel --features mesh-backend`（9 passed：5 个核心 + 4 个 authoring 算子——loft/sweep 棱柱、revolve 环体、section 截面环、offset 外扩；以及方块切圆柱、挤出方块体积、壳体空腔体积 37、非流形拒收、不可用算子按名）；`cargo test -p ludifex-world`（2 sampling + 3 authority + 8 rules + 4 envelope + 14 world + 1 compile-fail）；`scripts/gate.nu` 现在也门控 mesh-backend feature（测试 + clippy）。
Commit: `feat(kernel): mesh authoring backend ops and reference sampling helpers`。

## Phase 10 —— 性能路线：区块可见性、LOD/HLOD、网格共享与简单 collider（ADR-0007）— 已落地 2026-12-28

- [x] 10.1 先采集数字：PLAN 的「要采集的数字」表，加上每帧可见 chunk 数、提交的 draw call 数、三角形数、collider 重建数以及 chunk 可见性计算本身的耗时；优化之前先记进本阶段。
- [x] 10.2 区块级可见性：规则体素地形在 CPU 上从相机所在 chunk 做 flood-fill / 区块可见性图；相机加 Bevy 的 `OcclusionCulling` 组件并配 `DepthPrepass`（默认关闭，与 `DeferredPrepass` 不兼容，实测有收益才开）；chunk 级 CPU 剔除与逐网格 GPU 剔除叠加。
- [x] 10.3 距离剔除与远景区块：超出可配置距离的区块不渲染；远景区块合并成简化代理网格（HLOD 思路）；重复方块模式用贪心网格合并；流式加载/卸载留到后续。
- [x] 10.4 网格共享与实例化：相同子树通过已有的 `(子树哈希 × 内核版本)` 缓存复用同一网格资产；装饰节点和植被实例化（一份网格、多个变换），不带 collider。
- [x] 10.5 程序化几何：远处 DAG 节点用更粗的 `Tessellation` 公差烘焙简化 LOD 网格；不可见 chunk 不重建 collider；collider 暂时继续用 `Collider::try_trimesh` 作后备（简单碰撞体选择留作后续策略改动）；预览继续用粗公差（9e）。
- [x] 10.6 测试：可见性计算跳过隐藏 chunk 且不改日志；被剔除的 chunk 不重建 collider；贪心合并后的区块三角形数以可见面数为界；远处节点 LOD 使用粗公差；相同子树共享同一网格句柄。

Gate: 下方数字已记录且 10.6 测试全绿；`cargo test -p ludifex-bevy`（10 passed：原有 6 + 可见性测量、距离剔除、被剔除 collider 不重建、共享网格句柄）、`cargo test -p ludifex-world`（3 voxel/visibility/HLOD + 2 sampling + 3 authority + 8 rules + 4 envelope + 14 world + 1 compile-fail）、`cargo test -p ludifex-eval`（9 passed）、`cargo test -p ludifex-kernel --features mesh-backend`（9 passed）、`scripts/gate.nu` 全绿。
Commit: `feat(bevy): chunk visibility, LOD and shared mesh caching`。

Phase 10 实测数字（2026-12-28，无头测试；GPU 帧耗时与 draw call 计数没有渲染器测不了，留给首次带 profiler 的构建）：
- 区块可见性：检查 2 个 chunk 实体；x=1（z -2..2）一排遮挡体让 chunk 2 隐藏，chunk 0、1 可见；journal 写入 0。
- 距离剔除：视距 30、原点 0：chunk 0、1 可见，chunk 2 隐藏（chunk 中心距离 13.9 / 26.5 / 40.0）。
- 贪心网格：4x4x4 实心 chunk → 6 个合并四边形、12 个三角形、24 个顶点（暴露体素面 384；未合并会是 768 个三角形）。
- HLOD 代理：两个 chunk 包围盒合并成一个 12 三角形盒子，范围 [0..4, 0..1, 0..1]。
- 共享网格：两棵相同子树 → 1 个 `BevyMesh` 资产、相同句柄。
- 被剔除 collider：切割弄脏的隐藏 chunk → 0 次 collider 重建；原有可见 chunk 测试仍重建 1 个 collider。
- LOD 策略：距离 10 <= near 32 → Final(0.01)；距离 64 > 32 → Draft 公差 0.25。

## Phase 11 —— 地形区块命名、区块体素内容与流式渲染管线 — 已落地 2026-12-28

- [x] 11.1 ADR-0008 地形区块名称：规范名 `terrain/<x>/<z>`（有符号 32 位网格坐标，区块是柱故省略 y）；`ludifex-world` 的 `terrain_chunk_name` / `terrain_chunk_from_name`，正数/负数/边界 chunk id 往返测试。
- [x] 11.2 World 区块体素内容：`World::set_chunk_voxels`（标脏、不写 journal）、`chunk_voxels`、`voxel_chunks`、`unload_chunk`（移除体素，保留 delta/journal）、`VoxelChunk::bounds`。
- [x] 11.3 Bevy 流式：`ChunkStreaming { load_radius_chunks, lod_distance, unload_distance, voxel_size }`、`StreamedChunk { chunk, tier, version }`、`ChunkLodTier { Full, Proxy }`；流式区块实体带 `LudifexChunk` + 贪心 `Mesh3d`，超过 `lod_distance` 换成合并 `hlod_proxy_mesh` 盒，超出 `unload_distance`/加载半径则 despawn 而保留世界体素；`sync_chunk_colliders` 只为可见且脏的体素区块重建 collider；节点求值不再抢占体素区块的脏标记。
- [x] 11.4 测试：world `a_terrain_chunk_name_round_trips`、`chunk_voxels_are_world_content_and_unload_keeps_the_journal`；bevy `streaming_spawns_greedy_chunk_meshes_around_the_camera`、`a_far_chunk_switches_to_its_hlod_proxy`、`streaming_unloads_entities_outside_the_view_distance`、`a_hidden_voxel_chunk_skips_its_collider_rebuild`。

Gate: ADR-0008 已接受；`scripts/gate.nu` 全绿。
Commit: `feat(bevy): stream chunk voxel content and name terrain chunks`。

## Phase 12 —— 垂直切片：玩家控制器、玩法工具与日志回放 — 已落地 2026-12-28

- [x] 12.1 玩家控制器：`LudifexPlayer { yaw, pitch, speed }`、`PlayerInput { move_axis, look_delta, delta_seconds }`、`drive_player` 系统更新 Bevy `Transform`（俯仰限制在 89 度内，前方为局部 -Z），并让 `ChunkVisibility.origin` 跟随玩家。
- [x] 12.2 玩法工具：`LudifexTool { Place, Cut, Voxel }` 消息 + `apply_tools` 系统转换为 world 命令；Cut 走异步求值路径并在提交时清除预览；Place 写放置记录与 journal；Voxel 标脏区块使流式网格与 collider 更新。
- [x] 12.3 体素编辑命令：`Command::SetVoxel { chunk, at, solid }` 追加到命令枚举 → `CommandOutcome::VoxelSet(ChunkId)`；`WorldError::UnknownVoxelChunk` 与 `VoxelOutOfBounds`；`ChunkId` 增加 serde 派生。
- [x] 12.4 持久化：`World::replay(envelopes)` 通过 `apply_from` 应用已存信封；okm store journal 往返 `encode_envelope` 字节，解码后回放到用同样区块体素播种的新世界。
- [x] 12.5 测试：bevy 4 个（玩家输入、体素挖掘刷新、切割工具、放置工具）；world 2 个（体素编辑命令、journal 回放）。

Gate: `scripts/gate.nu` 全绿。
Commit: `feat(bevy): player controller, gameplay tools and journal replay`。

## Phase 13 —— 确定性地形生成与流式接入 — 已落地 2026-12-28

- [x] 13.1 `ludifex-world/src/terrain.rs` 的 `TerrainGenerator { seed, height, base_height, amplitude }`：按世界方块坐标采样带种子的 2D value noise（整数哈希格点 + smoothstep 双线性插值，特征尺度 16 格）；`height_at` 跨区块连续；`chunk` 生成 `[16, height, 16]` 的实心列。
- [x] 13.2 `ensure_chunk` 只生成不存在的区块（挖/放不被覆盖）；`ensure_around` 补齐 Chebyshev 半径；生成不写 journal。
- [x] 13.3 Bevy 接线：`WorldTerrain` + `LudifexPlugin::with_terrain` + 流式前的 `generate_terrain_around_view`；`sync_chunk_colliders` 只对脏体素区块重建网格。
- [x] 13.4 测试：world 2 个地形测试；bevy `terrain_generation_streams_chunks_around_the_camera`。

Gate: `scripts/gate.nu` 全绿。
Commit: `feat(terrain): deterministic seeded heightmap generation and streaming`。

## Phase 14 —— 键盘鼠标输入与体素拾取 — 已落地 2026-12-28

- [x] 14.1 world 拾取：`pick.rs` 的 `VoxelHit`、`World::voxel_location`、`World::raycast_voxel`（DDA 跨区块、面法线、max_distance）。
- [x] 14.2 Bevy 输入：`LudifexInputMap`、`read_keyboard_mouse`（`ButtonInput<KeyCode>` + `MouseMotion` → `PlayerInput`；无输入资源时不覆盖手写输入）。
- [x] 14.3 拾取系统：`apply_voxel_picking` 从玩家 `Transform` 沿 -Z 发射，左键挖、右键相邻面放置，经 `SetVoxel` 写 journal 并刷新流式网格。
- [x] 14.4 测试：world pick 2；bevy `keyboard_and_mouse_drive_the_player`、`mouse_click_digs_and_places_voxels`。

Gate: `scripts/gate.nu` 全绿。
Commit: `feat(input): keyboard/mouse player input and voxel picking`。

## Phase 15 —— 窗口应用 — 已落地 2026-12-28

- [x] 15.1 新增二进制 crate `crates/ludifex-app`（`ludifex` 可执行文件）：`DefaultPlugins` 1280×720 窗口，标题显示 seed 与按键说明。
- [x] 15.2 启动场景：`Camera3d` + `LudifexPlayer`、带阴影贴图的平行日光、`GlobalAmbientLight`；启动锁定鼠标，Esc 切换。
- [x] 15.3 第一个参数作 seed（默认 2026）；Bevy feature 启用 `wayland` + `x11`，直接依赖 `winit` 打开 `wayland-dlopen`；`build.rs` 把 Nix store 库目录写为 RUNPATH，可用 `*_LIB_DIR` 覆盖。
- [x] 15.4 构建：`cargo build -p ludifex-app` 与 `scripts/gate.nu` 全绿；无头环境不做窗口冒烟测试。
- [x] 15.5 风格化渲染与网格属性：所有 Bevy 网格带 NORMAL（面积加权三角形法线）和 UV_0（缺 NORMAL 导致 PBR 错误材质红/黑色块）；地形区块改用 `to_bevy_mesh_stylized` 按高度与面朝向给顶点色（沙 / 草 / 高处岩石 / 侧面土岩渐变 / 暗底），哑光白 StandardMaterial（顶点色替代 base_color；sRGB 顶点色先转线性避免 PBR 洗白），`Tonemapping::KhronosPbrNeutral`，线性 `DistanceFog` 64..160、天蓝 `ClearColor`、暖色平行日光 6500 与天光 ambient 120（旷野之息式风格化配色，不是 MC 像素贴图）。

Gate: `cargo build -p ludifex-app`；`scripts/gate.nu` 全绿。
Commit: `feat(app): runnable window application over terrain`。


## Phase 16 —— 网格高度场地形、雕刻工具、默认漫游视角与开发演示地图 — 已落地 2026-12-28

- [x] 16.1 ADR-0009 网格高度场地形 + 对象限定工具集：地形改为共享网格高度场（128×128 格、1 单位/格、8×8 个 16 单位区块），按网格渲染并带水面四边形；体素区块保留为方块/结构件路径；地形只给雕刻工具，体素只给挖/放；工具集原则写入设计 wiki。
- [x] 16.2 `HeightMap::dev(seed)` 演示地图：起伏丘陵 + 山峰；D8 下坡汇流累积冲刷河流；到河道的 BFS 距离算湿度；坡面法线 + 高度场 ray-march 山体遮蔽算日照；确定性抖动网格植被散布（Reed/Willow/Broadleaf/Conifer/Fern/Flower/GrassTuft）按湿度/日照/坡度定类型，河道与陡坡不长；地表只用草地/草甸/苔藓色（无沙地岩石）。
- [x] 16.3 雕刻命令：`SculptMode { Raise, Lower, Smooth, Flatten }`、`Command::SculptTerrain { center, radius, strength, mode }` → `CommandOutcome::TerrainSculpted(Vec<ChunkId>)`、`WorldError::NoHeightmap`；`HeightMap::sculpt` 改高度/递增版本并返回受影响区块；bevy `LudifexTool::Sculpt` + `apply_sculpt_picking`（左键当前笔刷、右键 Lower、1–4 切模式）、`SculptTool` 资源；`sync_heightmap_streaming` + `sync_heightmap_colliders` 重建网格/collider 并遵守可见性。
- [x] 16.4 默认漫游视角：`LudifexCamera { mode: CameraMode::Roam, eye_height: 1.7 }`；Roam 沿高度场水平行走（限制地图范围，`y = 高度 + eye_height`），Fly 保留自由三维飞行（应用里 F 切换）；模式与眼高是资源配置项。
- [x] 16.5 应用场景：启动时装入 `HeightMap::dev(seed)`；相机出生在山谷眼高位置看向山体；按 `scatter_vegetation` 生成低多边形风格化植被（锥体/二十面球）；保留天空/雾/暖日光；窗口标题写清行走/飞行/雕刻按键。
- [x] 16.6 测试：world heightmap 5 个；bevy 24 个（新增 `heightmap_terrain_streams_as_grid_meshes_with_colliders`、`roam_mode_clamps_the_camera_to_terrain_height`、`a_sculpt_tool_raises_terrain_and_refreshes_chunk_meshes`）。

Gate: `scripts/gate.nu` 全绿（world heightmap 5 + 现有套件、bevy 24、eval 9、kernel feature 9）；`cargo build -p ludifex-app`。
Commit: `feat(terrain): mesh heightfield dev map, sculpt tools and roaming camera`。


## Phase 17 —— 帮助浮层、配置标签页与命令控制台 — 已落地 2026-12-29

- [x] 17.1 应用启用 Bevy UI（`bevy_ui`、`bevy_ui_render`、`bevy_ui_widgets`、`bevy_text`、`bevy_sprite`、`bevy_input_focus`、`bevy_picking`、`ui_picking`、`default_font`），3D 相机加 `IsDefaultUiCamera`。ADR-0010 记录 Bevy UI 0.20 有 `Node`/`BackgroundColor`/`BorderColor`/`BorderRadius`/`BoxShadow`/`Text`/`Button` 但没有 `backdrop-filter`；用半透明面板，真背景模糊留待后续 post-process/UiMaterial。
- [x] 17.2 `?` 帮助浮层：半透明暗底 + 面板；标签栏 `Keys | Camera | Render | Sculpt | Extensions`；Keys 页用 Bevy UI 画 QWERTY 键盘（每个键标功能，另有鼠标键帽；复用 skiff 布局思路）；左右键/Tab 切标签；Esc/`?` 关闭；`LudifexInputCapture` 打开时阻断世界输入并释放鼠标。
- [x] 17.3 `:` 命令控制台（`LudifexConsole`，`crates/ludifex-bevy/src/console.rs`）：`execute_console_line` 作用于 `World`、`LudifexCamera`、`SculptTool`、`LudifexRenderSettings`、`LudifexConsole`；命令 `help`、`select chunk/tree/node/clear`、`inspect`、`camera mode|eye`、`tool mode|radius|strength`、`sculpt ...`（写 journal 的 `Command::SculptTerrain`）、`sun`、`ambient`、`fog`、`journal [n]`、`dirty`、`ui help|tab|close`、`ext`、`clear`。配置标签按钮走同一套命令；`sync_render_settings` 把日照/环境光/雾资源同步到灯与相机。
- [x] 17.4 测试：bevy console 3 个（选择/inspect 拒收、配置命令、雕刻命令 journal）；plugin 27 个（新增子进程扩展 tick、输入捕获与视角锁定测试）。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `feat(ui): help overlay with config tabs and command console`。

## Phase 18 —— induction 形态常驻子进程逻辑扩展 — 已落地 2026-12-29

- [x] 18.1 `ludifex-logic::child`：`ChildSpec` + `ProcessLogicHost`（`crates/ludifex-logic/src/child.rs`），JSON 行帧 `initialize`/`hello`/`call`/`result`（induction/skiff 词汇）；子进程常驻并自持状态；snapshot 与 postcard 信封用十六进制字符串；失败杀死子进程并记 `LogicError::{Spawn,Handshake,Io,Protocol,MalformedCommand}`，不影响其他 guest。
- [x] 18.2 Bevy 接线：`LudifexPlugin::with_process_logic(ProcessLogicHost)` 装入 `LudifexProcessLogic`；`tick_logic` 在同一个 Emit 阶段先 tick Wasm 再 tick 子进程宿主；命令走同一个 Apply 权限检查。应用读 `LUDIFEX_CHILD_EXT=/path`（名字 `LUDIFEX_CHILD_NAME`，默认 `child`）。
- [x] 18.3 测试：`crates/ludifex-logic/tests/process.rs` 3 个（跨 tick 状态保持与信封往返、一个 guest 畸形命令不影响另一个、启动/握手失败返回错误）；bevy plugin `a_child_logic_extension_command_lands_in_the_same_tick_chain`。
- [ ] 18.4 后续（未落地）：每 tick 超时/epoch 预算，以及把手写 JSON 行子集换成 async 的 `induction-host` crate。
Gate: `nu scripts/gate.nu` 全绿（world heightmap 5 + 现有、bevy 26 + console 3、logic wasm + process 3、eval 9、kernel feature 9）。
Commit: `feat(logic): induction-shaped resident child extension host`。


## Phase 19 —— 主角模型、RPG/RTS 模式与相机锁定 — 已落地 2026-12-29

- [x] 19.1 角色：四个低多边形角色（`Hero` 主角 id 0 + `Mira`、`Bran`、`Tess`），圆柱身体/手臂、球头、锥帽；`CharacterActor` 根实体、`SelectionRing` 高亮圆盘；`LudifexCharacters` 资源（`CharacterInfo { id, name, protagonist }`）；第一人称隐藏模型。
- [x] 19.2 逻辑焦点与跟随相机分开：`LudifexPlayer` 驱动移动/地形夹取；`FollowCamera` 实体（Camera3d）在 PostUpdate 的 TransformSystems::Propagate 前放到 `focus - forward * view_distance`（默认 4.5，0 = 第一人称）。
- [x] 19.3 `LudifexCamera.control: ControlMode { Rpg, Rts }` + `LudifexConsole.selected_characters`：`mode rpg` 固定主角并开 viewport_lock；`mode rts` 关 viewport_lock，`select character <ids...>` / `select all` / `select clear` 选任意子集（去重、校验）；`inspect` 输出选择；Camera 标签按钮同步这些命令。
- [x] 19.4 可配置 `viewport_lock`（true 时主角锚点跟随逻辑焦点；false 时角色留原地、相机独立移动）与 `view_lock`（忽略鼠标转视角并把 yaw/pitch 钉在 `locked_yaw`/`locked_pitch`）；`camera lock yaw|pitch <度>` 与 `camera distance <d>` 命令 + Camera 标签按钮。
- [x] 19.5 测试：app 2 个（`console_ui_systems_have_no_query_conflicts`、`rig_locks_camera_to_protagonist_and_switches_to_free_viewport`）；bevy console 5 个（新增 RPG/RTS 选择与锁定配置 2 个）；bevy plugin 27 个（新增 view_lock 测试）；gate 全绿。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `feat(app): protagonist models, RPG/RTS selection modes and camera locks`。


## Phase 20 —— RTS 鼠标点选与框选 — 已落地 2026-12-29

- [x] 20.1 `LudifexSelectionPlugin`（`crates/ludifex-app/src/selection.rs`）：只在 RTS 且未被 UI 捕获输入时生效；RPG 忽略点选/框选、左键仍是地形雕刻；RTS 下释放并显示鼠标指针。
- [x] 20.2 点选：`Camera::viewport_to_world` 射线，躯干球拾取（`pick_character`，取最近命中），Shift 切换，点空地清空；拖动超过 6 像素画 `SelectionBoxUi` 矩形，松开时选择 `world_to_viewport` 躯干投影落在矩形内的角色（Shift 追加）。
- [x] 20.3 模式默认：`mode rts` 设 `viewport_lock=false`、`view_lock=true`；`apply_sculpt_picking` 在 RTS 跳过左键雕刻（右键压低与控制台 `sculpt` 保留）；选择更新 `LudifexConsole.selected_characters` + revision，使圆盘/帮助头部刷新。
- [x] 20.4 测试：app 3 个（新增 `ray_pick_prefers_the_nearest_torso_and_misses_empty_space`；rig 与 UI 查询测试）；gate 全绿。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `feat(app): RTS click selection and box selection`。


## Phase 21 —— F 键锁定热键、上帝/游戏规则与锁定 HUD — 已落地 2026-12-29

- [x] 21.1 `handle_ui_keys`（排在 `InputSystems` 后）单键组合：F 锁视角、Alt+F 锁视口、Ctrl+F 锁角色、Ctrl+Shift+F 飞行/地面；成功/拒绝结果写入控制台并递增 revision。
- [x] 21.2 `ControlMode::God`（`mode god`，全部切换允许；设 viewport/view/character 锁定关并进入 Fly）与 `toggle_lock`/`set_character_lock`/`set_flight_mode` 游戏规则：RTS 拒绝锁角色；RPG 可切锁角色；游戏模式飞行要求所有选中单位 `can_fly`（回地面总是允许；上帝模式忽略能力）；`CharacterInfo.can_fly`、`LudifexCamera.character_lock`；控制台 `camera character_lock` / `camera flight|mode` 走同一规则；`inspect` 显示能力。
- [x] 21.3 top-center `LudifexLockHudPlugin` 过程生成 SDF 图标（象牙白 + 深色晕，RGBA8 贴图，176 px）：正中眼=锁视角，方形环=锁视口，圆环=锁角色，最外翅膀=飞行模式（每侧三条横线，上长下短倒梯形，外端斜切）；可见性由 `LudifexCamera` 决定；`GlobalZIndex(120)`。
- [x] 21.4 测试：bevy console 7 个（新增规则测试），app 6 个（新增 HUD SDF/生成/显示层测试）；gate 全绿。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `feat(app): unified F lock hotkeys, god/game rules and lock HUD`。


## Phase 22 —— 滚轮缩放、自由视口操作与紧凑准星 HUD — 已落地 2026-12-29

- [x] 22.1 滚轮缩放（`apply_zoom`/`read_mouse_wheel`）：滚动按 0.9/行改 `view_distance`，夹在 0..24；`view_lock` 时禁止；UI 捕获时阻断；`MessageReader<MouseWheel>`。
- [x] 22.2 自由视口（`viewport_lock=false`）：释放并显示鼠标；显示内缩细边框；从边框带左键拖拽或中键拖拽平移逻辑焦点（`PlayerInput.pan_delta`，沿相机 right/forward 按视距缩放应用）；`view_lock` 关时右键拖拽旋转；自由视口/RTS 禁用雕刻与体素拾取；RTS 选择跳过边框点击。
- [x] 22.3 锁定视口下角色随视角 yaw 转动；相机前向即枪口/瞄准方向；HUD 最内部图形改为小十字准星（四段短臂、留空 + 中心点）。
- [x] 22.4 紧凑 HUD（`lock_hud.rs`）：显示 58 px（约 176 的三分之一），top 4 px，128×128 贴图按 256 逻辑单位 SDF，象牙白 + 深色晕、72% 透明；层间距加大（准星 20、方形半宽 42 线宽 5.6、圆 64 线宽 5.6、翅膀内端 78 三行 116/105/94）。
- [x] 22.5 测试：bevy console 9（新增缩放与边框带测试），plugin 28（新增自由视口平移测试），app 7（新增准星/图层/边框测试）；gate 全绿。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `feat(app): wheel zoom, free viewport controls and compact crosshair HUD`。


## Phase 23 —— 可拖动/缩放/旋转视口框 — 已落地 2026-12-29

- [x] 23.1 3D `Camera3d` 离屏渲染到 `RenderTarget::Image`（order -1）；新增 `Camera2d` UI 相机（`IsDefaultUiCamera`，深色清屏）合成窗口；`ViewportNode::new(scene_camera)` 在 UI 矩形内绘制场景贴图（尺寸由 Bevy 自动跟随）。
- [x] 23.2 `ViewportFrame { center, size, rotation }` + `ViewportFrameNode` + 四角手柄 + 顶部旋转柄；锁定时固定全窗口、隐藏边框/手柄；解锁时缩成居中 80% 框并显示鼠标/控件（UI 捕获时隐藏）。
- [x] 23.3 左键拖边框移动框（不平移相机），角手柄绕中心等比缩放（最小 240×160，最大 4 倍），顶部旋柄旋转；`screen_to_viewport_uv`/`ray_from_screen`/`world_to_frame_screen` 把鼠标与投影经旋转框映射；RTS 点选/框选跳过框控件和框外；滚轮缩放（`view_lock` 禁止）与右键转相机保留，解锁视口禁用鼠标雕刻/体素拾取。
- [x] 23.4 测试：app 8（框命中/旋转映射测试及原有 HUD/rig/pick 测试）；bevy console 8，plugin 27（移除平移测试）；gate 全绿。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `feat(app): movable render-to-texture viewport frame`。


## Phase 24 —— 地形绕序修复与程序化低多边体模型 — 已落地 2026-12-29

- [x] 24.1 修 `HeightMap::chunk_mesh` 第二个地形/水面三角形绕序（`[p1,p3,p2]`、`[base+1,base+3,base+2]`）：所有面朝 +Y，不再出现被背面剔除的半透明半块/法线抵消；回归测试 `terrain_mesh_triangles_all_face_upward`（world heightmap 6）。
- [x] 24.2 `lowpoly.rs`：平面着色 `FlatMesh`（复制顶点、逐面外指法线）、确定性 splitmix64 抖动；参数化 `LimbParams`/`TreeParams`；最终形状不用规则基本体。
- [x] 24.3 植被：树 = 树干 + 树冠（阔叶/柳树的变形低模叶团簇，针叶的不规则堆叠锥层），芦苇/蕨/花/草丛程序化叶片/茎/花瓣；每类两个种子变体；树皮/茎/树冠材质；实例按哈希选变体、站地面、统一缩放。
- [x] 24.4 角色：同一套生成器输出程序化低模身体/手臂/头/帽；选择圆盘保留为指示件。
- [x] 24.5 测试：app 10（`plant_variants_are_nonempty_flat_shaded_meshes`、`flat_mesh_orients_faces_by_hint_and_parameters_change_shape`），world heightmap 6，bevy console 8，plugin 27；gate 全绿。
Gate: `nu scripts/gate.nu` 全绿；`cargo build -p ludifex-app`。
Commit: `fix(world): terrain winding; feat(app): procedural low-poly models`。


## Phase 25 —— 地形可见性修复 — 已落地 2026-12-29

- [x] 25.1 应用设 `ChunkVisibility { radius_chunks: 16, max_distance: 1024 }` 覆盖 8×8 高度场全部区块（远山不再被默认 radius 2/128 隐藏）。
- [x] 25.2 应用关闭 GPU 遮挡剔除（`with_gpu_occlusion_culling(false)`），适合 64 区块/离屏视口；高度场材质 `cull_mode: None`（双面）兜底；DistanceFog 与渲染默认值 80..320。
- [x] 25.3 gate 全绿（app 10、world heightmap 6、console 8、plugin 27）。
- [x] 25.4 根因：三角形对用了不同对角线（每格有缺口且重叠）——地形与水都改成同一对角线配对（地形 `[p0,p2,p1]` + `[p0,p3,p2]`，水 `[base,base+2,base+1]` + `[base,base+3,base+2]`），新增 `terrain_and_water_triangle_pairs_tile_each_cell`；gate 全绿（heightmap 7）。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `fix(app): full-map terrain visibility, double-sided terrain and lighter fog`。


## Phase 26 —— CC0 木质人偶 glTF 角色模型 — 已落地 2026-12-29

- [x] 26.1 程序化低多边体角色换成 CC0 的 Grab3D 绑定人偶 GLB（`assets/wooden-mannequin/stylized-mannequin-rigged.glb`；淡白蜡木纹、胡桃木球关节、黄铜销、24 关节骨架、`walk`/`run` 动画）。
- [x] 26.2 启用 Bevy glTF 动画特性（`bevy_gltf`、`bevy_scene`、`bevy_animation`、`gltf_animation`、`jpeg`、`reflect_auto_register`），`AssetPlugin.file_path` 指向仓库 `assets/`；每个 `CharacterActor` 下挂 `WorldAssetRoot` 并绕 Y 转 π 使其面朝 -Z。
- [x] 26.3 每个角色启动循环 `walk` 动画，按根节点位移调播放速度（静止 0.15，行走最高 1.30）；删除 `lowpoly.rs` 的程序化 `character_*` 生成器与测试。
- [x] 26.4 资产来源/许可说明写入 `assets/wooden-mannequin/README.md`；ADR-0018；gate 全绿（app 10、heightmap 7、console 8、plugin 27）；实际画面核对模型加载与动画。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(app): replace procedural characters with rigged CC0 wooden mannequin GLB`。


## Phase 27 —— 算法生成的对称低多边体人形同伴 — 已落地 2026-12-29

- [x] 27.1 新增 `humanoid.rs`：复用平面着色原语生成约 1.75 m 标准比例对称低模（躯干/下摆 8 边、四肢 6 边、头部/头发/手/脚/眼睛 blob），零 jitter、固定环相位；四组配色按角色 id 选择，仅颜色变化。
- [x] 27.2 保留植被随机性：`LimbParams.twist_phase: Option<f32>`（植物 `None`，人形 `Some(0.0)`）。
- [x] 27.3 主角（`CharacterSpawn.protagonist`）生成 CC0 木质人偶 glTF，其他角色生成人形部件网格；选中圆环统一由 `main.rs` 生成。
- [x] 27.4 Gate 全绿（app 11 个测试：对称包围盒、单位平面法线、身高/落地、人形顶点上限 <= 2,600）。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(app): algorithm-generated symmetric low-poly humanoid companions`。


## Phase 28 —— 算法生成木质人偶对比模型 — 已落地 2026-12-29

- [x] 28.1 新增 `wooden.rs`：约 1.8 m 对称浅色木质人偶，8 边长肢体水平 4 段，胡桃木 20 三角形球关节，蛋形头；零 jitter/固定相位；共 1,784 三角形（木 640 + 胡桃木 280），两个材质部件。
- [x] 28.2 `CharacterSpawn.model: CharacterModel { MannequinGlb, Humanoid, WoodenMannequin }`；主角保留 CC0 GLB；新增对比角色 id 4 `Ash` 用算法人偶，站在 Hero 旁；同伴仍为人形。
- [x] 28.3 调研记录在 ADR-0020：QEM/曲率简化（libigl、Open3D、pymeshlab、Blender Decimate、meshopt）输出三角形；四边形重网格工具 Instant Meshes / QuadriFlow / AutoRemesher；CC0 动物包 Quaternius / Kenney / Poly Pizza，无成熟 Rust 运行时程序化动物库。
- [x] 28.4 Gate 全绿（app 12 个测试；wooden 对称、法线、落地、身高、900–1700 三角形预算）。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(app): algorithm-generated wooden mannequin comparison model`。


## Phase 29 —— 数据驱动生物规格生成器（人偶 + 鹿）— 已落地 2026-12-29

- [x] 29.1 新增 `creature.rs`：通用 `CreatureSpec` -> 平面着色对称网格；骨骼携带 parent/attach/offset/direction/length/Catmull-Rom radii/sides/bands/缩放/材质/可选 joint/side Both；成对肢体精确 X 镜像。
- [x] 29.2 `wooden.rs` 改为数据：改进的人偶（蛋形头、腰/颈/肩/肘/腕/髋/膝/踝关节可见、8 边 4 段肢体、1,784 三角形）；新增 DEER 规格（躯干/颈/头/耳/尾/四条两段腿/蹄，832 三角形）作为 id 5 `Doe` 生成；Ash 对比角色与 GLB Hero 不变。
- [x] 29.3 Gate 全绿（app 13 个测试；人偶/鹿对称、单位平面法线、900–1400 / 650–1000 三角形预算、鹿长度/高度）。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(app): data-driven creature spec generator for mannequin and deer`。


## Phase 30 —— 普通人形并入生物规格 + 三角形预算 — 已落地 2026-12-29

- [x] 30.1 `CreatureSpec` 增加 `BlobSpec` 装饰（鼻/下巴/头发/眼/靴尖）和 `triangle_budget: Option<usize>`，新增 `generate_with_budget`（二分+平台搜索缩放 `sides`/`bands`，不低于基础数据）。
- [x] 30.2 `humanoid.rs` 重写为 `HUMAN_BONES` + `HUMAN_BLOBS` + 四组 5 材质配色；删除旧硬编码构造器；默认 5,000 三角形预算；`LUDIFEX_FACE_BUDGET` 启动覆盖。
- [x] 30.3 Gate 全绿（app 14 个测试；5k 落在 4,500–5,500 三角形、对称、单位法线、身高/落地；2.5k/5k/8k 预算递增）。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(app): humanoid on creature spec with triangle budget`。



## Phase 31 —— 模态操作模式 + 虚拟键盘 HUD — 已落地 2026-12-30

- [x] 31.1 `ludifex-bevy::modes`：`MainMode { Shoot, Rpg, Rts, Build, Moba }`、`AuxMode { Melee, Shoot }`、`ModePreset`、`LudifexModes`（默认模式、禁用模式、辅模式列表、revision）与 `apply_mode_preset`（锁定/相机由模式推导）。
- [x] 31.2 控制台 `mode` 命令（`shoot|rpg|rts|build|moba`、`default`、`disable|enable`、`aux`）；`Esc` 回到默认模式，`Tab` 在已启用模式间循环；移除 F 键锁定热键与锁定配置按钮。
- [x] 31.3 建造模式成为主模式；移除居中弹出按钮；应用 `hud_keys.rs` 中下部虚拟键盘为每个模式/建造阶段只列出有效按键，带键帽与简短说明。
- [x] 31.4 Gate 全绿（app 26 测试，bevy 33+8+3 测试）。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(modes): modal operation modes with virtual-keyboard HUD`。


## Phase 32 —— 红鹿 Stag 与 Low Poly 动物展示 — 已落地 2026-12-30

- [x] 32.1 加入 `assets/red-deer-stag/{red-deer-stag-high,red-deer-stag-light}.glb`：Grab3D CC0 rigged GLB（300,000 面、48 关节、5 段动画）经焊接/平滑/减面 ratio 0.09 与 0.009 得 27,000 / 2,700 面，0 个未加权顶点；替换原程序化 Doe/Buck 为 Stag 27k / Stag 2.7k。
- [x] 32.2 加入 `assets/low-poly-animals/*.glb`（Grab3D CC0 Low Poly 动物 26 只，1,990–5,994 面）与 `animals.rs::LOW_POLY_ANIMALS` 清单；缩放至最大尺寸 1.7m 围成一圈摆放在栅栏外，头顶标名称与面数。
- [x] 32.3 应用启用 Bevy `png` feature 以加载调色板贴图 GLB；gate 全绿，窗口启动无资产加载错误。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(assets): add Red Deer Stag tiers and low-poly animal showcase`。


## Phase 33 —— 资产管理主模式（仅上帝模式）+ amiibo 空投 — 已落地 2026-12-31

- [x] 33.1 新增 `MainMode::God`（自由飞行编辑）与 `MainMode::Assets`（场景级资产管理）；`LudifexModes::set_main` 强制 Assets 只能从 God 进入。
- [x] 33.2 新增 `asset_mode.rs`：右侧半透明面板（Characters / Animals / Extensions 标签页，Hero/Stag 两档、26 只 Low Poly 动物、扩展清单/状态）、类 Blender 地面三维游标、可点击目录、空投队列。
- [x] 33.3 类 amiibo 空投：蛋壳从 8m 下落旋转，落地碎成 12 块短时散片；资产 GLB 在游标处出现并带头顶名称与碰撞圆柱（没有箱子）。
- [x] 33.4 Gate 全绿（app 27 测试，bevy 控制台测试已更新）；`LUDIFEX_START_MODE=assets` 启动冒烟无运行时错误。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(assets): god-only asset management mode with amiibo drop cursor`。


## Phase 34 —— 树冠木板平台 — 已落地 2026-12-31

- [x] 34.1 `ludifex-bevy`：`CanopyPlatform` / `CanopyBoard` 单向碰撞；受光顶面可落台、背光底面可通过；垂直板受光侧阻挡、背光侧通过；两者均有测试。
- [x] 34.2 `canopy.rs`：确定性 90 度网格生成器（0.15 m 板厚、基础环、下行台阶、上行卫星平台、柳树扁长稀疏平台、悬浮错开的垂直挡板），多孔布局校验测试（不重叠、间隙、可跳达、轮廓/受光网格拆分）。
- [x] 34.3 主程序接线：每棵树双色受光/背光材质与轮廓壳、空地内一棵展示阔叶树、碰撞列表；`CanopySun` 与 10 分钟周期阳光检查。
Gate: `nu scripts/gate.nu` 全绿。
Commit: `feat(canopy): interactive one-way tree canopy plank platforms`。

## Phase 35 —— ARPG/MOBA 模式合并、相机与点击移动 — 已落地 2027-01-02

- [x] 35.1 移除 27k 人偶：删除 `CharacterModel::MannequinGlb`、其对比生成、资产条目 “Hero 26.8k” 与 `assets/wooden-mannequin/stylized-mannequin-rigged.glb`；2.7k light GLB 是主角及行走动画来源。
- [x] 35.2 去掉旧的锁定轴：删除 `viewport_lock` / `view_lock` / `character_lock` 相机字段、`LockKind`/`toggle_lock`、`lock_hud.rs` 与上部中心锁定 UI；视口框恒为全窗口（无拖拽/缩放/旋转手柄）。
- [x] 35.3 主模式变为 `Arpg | Moba | God | Assets`：ARPG 合并 FPS+RPG（相机在头部后上方；远程武器辅助风格把相机前移接近第一人称）；MOBA 视口锁手动开关（`moba_lock`，`mode lock on|off`，热键 `V`）；`mode rts` = MOBA 解锁；Tab 在 ARPG <-> MOBA 间切换；Esc 回默认模式。
- [x] 35.4 按 rig 的相机：ARPG 头部后上方跟随主角视线；MOBA 45° 俯视，可调高度（仅 MOBA 用滚轮）与俯仰（右键拖动）；ARPG 中滚轮是腿部动作输入。世界流式加载中心在解锁时跟随俯视焦点。
- [x] 35.5 点击移动：MOBA 锁定点击目标/地面前往；MOBA 解锁（RTS 控制）点选角色 / 框选（Shift 追加）、点地面让选中角色走过去（`ClickMoveTarget` + `CharacterMoveOrders`）。
- [x] 35.6 建造变为 MOBA 辅助模式（`AuxMode::Build`，`mode build` 简写，仅 MOBA 可按 B；Ctrl+B 地形编辑；Esc 退出）。俯视模式下不再触发笔刷。
- [x] 35.7 门禁绿（`cargo test -p ludifex-bevy -p ludifex-app`：58 + 9 + 8 + 36）；MOBA 擂台 smoke 截图显示 45° 俯视、模式横幅与按键提示，无旧锁定 HUD。
- [ ] 35.8 法术瞄准交互模式（弹道/准星、地面方向波、指定区域）与战斗传送技能规则 —— 设计裁决见 ADR-0038；实现待法术/技能系统。

## 后续方向（2026-12-30 记录）

- 操作模式——现阶段优先：先深化射击模式，再补各模式流程。
- 射击模式。
- 植被。
- UI 统一（上下文虚拟键盘已在 Phase 31 落地）。
- 资产管理。

- [x] 建造阶段模型重构已落地 2026-12-31（ADR-0028）：动态 `BuildRegistry`（`BuildKind` 工厂）+ `BuildPlan` trait 对象；阶段是只携带自身数据和渲染的枚举（城墙 Curve/Frame/Volume/Filled，房屋 Outline/Frame/Hollow/Hollowed，选择 Empty/Box）。`build_kind.rs` 放 trait/注册表，`build_wall.rs`/`build_house.rs`/`build_select.rs` 放各建造，`build.rs` 通用编排指针/网格/线网/碰撞/手柄/HUD；测试用 `PingKind` 证明不改核心即可扩展。

## 要采集的数字（没有这些数字之前不优化）

| 位置 | 内容 | 检查 |
|---|---|---|
| P3 | 追加一个叶子的后端调用数 | `cargo test -p ludifex-eval -- --nocapture` 打印计数 |
| P3 | 编辑深度 d 的叶子后的后端调用数 | 调用数 == d |
| P6 | 每次切割弄脏的区块数、每帧 collider 重建数 | 上述测试断言 |
| P6 | `FOLD_AFTER = 32` 时每 1000 次切割的折叠数 | 31 个检查点 + 8 个差量 |
| P9 | 每个扩展每 tick 的 wasm 跨界调用数 | 一次入、一批出（测试断言） |
| P9 | 受 fuel 约束的死循环对 tick 的代价 | 本 tick 其他扩展照常完成，记下 `FuelExhausted` |

## 待决项

- B-rep 内核暂缓：brepkit（AGPL-3.0-only 或商业许可）与 monstertruck（Apache-2.0，0.4.3 无实体 shell/offset）等出现精确曲面或 CAD 导入需求时再评估；9f 用 mesh 后端。
- 参考命名方案：锚点名就是跨重发布稳定的 id（P8，glTF extras）；地形区块命名仍未定。
