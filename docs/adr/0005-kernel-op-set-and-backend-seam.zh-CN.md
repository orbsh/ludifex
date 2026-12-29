# 0005 — 内核 op 集合与几何后端缝

> **语言：** [English](0005-kernel-op-set-and-backend-seam.md)（主文档） · [中文](0005-kernel-op-set-and-backend-seam.zh-CN.md)

**状态：** Accepted（2026-12-16），2026-12-28 修订（先做 mesh authoring 后端）。
**日期：** 2026-12-16

## 上下文

引擎需要自己的几何 op 词汇：op IR 是内核扩展表面（ADR-0001），节点的含义不能依赖某家库的文档模型，内核必须可替换。op 集合也比 CAD 内核小：有些 CAD 算子面数昂贵或脆弱，应该在别处建模。

## 决策

1. **引擎拥有 op IR；几何内核是后端。** `GeometryBackend` trait 暴露形状的创建与求值；IR 节点与一次后端调用加参数一一对应。引擎绝不把后端自己的文件或句柄当作文档。
2. **保留的 op 集合：** 扫掠族——挤出、旋转、沿路径扫掠、放样、管、螺旋——加 shell 和 offset/thicken、布尔（并、切、交）、截面和测量。shell 与 offset 是同一族；一个 shell op 取代先放样内壁再封口，壁厚也是材料成本的输入。放样接受各站点按比例和扭转不同的截面（变半径过渡是放样，不是倒圆）。
3. **倒圆（fillet）和倒角（chamfer）不作为内核 op。** 每条边倒圆都会增加面数，且属于最脆弱的 B-rep 算子之列。确实需要曲线过渡时，用曲线扫掠或变截面放样显式建模；着色倒角是装饰节点；流量之类的物理量用近似公式，与承重是简化模型而非求解器一致。
4. **拔模（draft）在内核之外。** 锥度是变截面放样。CAD 内核里的拔模是为脱模服务的；游戏价值（收分墙、堤坡）已经可以表达。
5. **测量是几何到玩法的接口。** 包围盒、表面积、体积、质心、点到实体与实体到实体的距离暴露给内容包：体积给材料，质心给物理，面积给成本，距离给查询。
6. **Coons 补面、截面与修复留在内部。** Coons 补面在切/放样后封缝，让结果保持水密；截面用平面切实体并输出交线或分裂实体；修复（healing）修导入的破损拓扑（合并顶点、补缝、朝向），是导入/调试工具，不是玩家动词。

## 已核实的工具状态（2026-12-16）

- B-rep：**brepkit** 4.12.x（2026-08 起活跃）——稳定布尔（解析与 NURBS 保留）、倒圆/倒角、shell、offset、draft、挤出/旋转/扫掠/放样/管/螺旋、Coons 补面、截面、测量、修复、STEP/STL/3MF/OBJ/PLY/glTF、2D 约束求解器（DogLeg）、装配/BOM；beta：圆环布尔、非平面放样截面、布尔面溯源；限制：困难布尔配置回退到网格布尔（不保证水密）；许可 AGPL-3.0-only，提供商业许可。
- **monstertruck** 0.4.3（truck 分叉，Apache-2.0）：实体布尔（`and`/`or`/`difference`）、倒圆/倒角、修复；建模 builder 有挤出/旋转/扫掠和 `try_skin_wires`（把线蒙皮成壳）；几何 crate 有 `OffsetCurve`/`OffsetSurface`/`NormalOffsetField` 装饰器；尚无实体放样、shell 或 offset/thicken 算子。上游 **truck** 0.6 有 builder 扫掠（`tsweep`、`rsweep`、`homotopy`），布尔在 `truck-shapeops`，无放样、无倒圆。
- OpenCASCADE 绑定：bschwind/opencascade-rs（LGPL-2.1）、occt-rs（AGPL-3.0，2026-04 起）——都在进行中，无稳定 API。**Fornjot** 2026-06 停止开发，仓库已归档。
- 网格布尔：**boolmesh** 0.2.3（纯 Rust，Manifold 式，携带值，要求流形输入，可选 bevy 0.18 feature，MPL-2.0）；**csgrs** 0.20（BSP 树，OpenSCAD 式）；**manifold-rs** 0.7（绑定 C++ Manifold，进行中）。
- 隐式曲面：**fidget** 0.5.1（MPL-2.0；闭式隐式求值、JIT、区间剪枝、Manifold Dual Contouring 网格化、求解器、Rhai 绑定）；**fast-surface-nets** 用于 SDF 网格化。
- 2D 轮廓：**cavalier_contours** 0.9（带圆弧的折线，offset 与布尔，Apache-2.0），**kurbo**（三次贝塞尔 offset），**lyon**（2D 网格化）。
- 碰撞：**avian3d** 支持 Trimesh collider；**parry3d** 提供 V-HACD 近似凸分解，用于多凸 collider。Bevy 当前线：0.19（2026-06）和 0.20.x。

## 修订（2026-12-28）：先做 mesh authoring 后端

第二个 authoring 后端是 mesh 后端（boolmesh 上的 `MeshBackend`，feature `mesh-backend`），不是 B-rep 内核。Blender 是内容作者工具，`ludifex-blender` 导入 glTF；Blender 模型是网格（它的 Exact 布尔和修改器是网格操作，不是 B-rep 内核），而从三角网格逆向重建 B-rep 没有可靠通用算法。参数建模不需要 NURBS：op IR 保存参数（extrude/revolve/sweep/loft/shell/offset），mesh 后端把参数求值成三角网格；NURBS/B-rep 买到的是精确曲面、曲面上的稳健布尔和 CAD 交换，这些等到出现真正的 CAD 级需求再说。

`MeshBackend` 在三角网格上实现本 ADR 的 op 集：primitive、经 boolmesh 的布尔、由 profile 生成的 extrude/revolve/sweep/loft、用网格偏移加布尔切/并的 shell/offset、section、measure 与 tessellation；做不到的算子按名返回 `KernelError::BackendUnavailable`。B-rep 后端仍可在同一个 `GeometryBackend` 缝后替换：等需要精确曲面或 CAD 导入时，候选是 brepkit（AGPL-3.0-only 或商业许可）和 monstertruck（Apache-2.0）；之前的许可裁决不再是 Phase 9f 的前提。

## 为什么不

- **用内核的文档模型当引擎 IR。** 换内核就变成引擎迁移；而且内核的词汇（倒圆、拔模）比玩法 op 集合宽。
- **选一个内核直接调用。** Fornjot 的停摆就是例子：内核是外部寿命风险；trait 缝是保险。
- **为少见的铸造件保留倒圆作为内核 op。** 它的面数成本和脆弱性每个形状都要付；少见的功能需求用扫掠或放样。
- **每帧在 B-rep 内核上做破坏。** B-rep 是作者期的内核；运行时切割走网格布尔路径（ADR-0004）。

## 后果

- 每个操作的 backend 选择不被锁死：作者形状在 B-rep 后端求值，运行时区块编辑在网格后端求值，用的是同一个 IR 节点。
- 如果项目保持 AGPL 兼容，brepkit 是最完整的作者后端（beta 的面溯源和稳定草图求解器契合具名特征要求）。闭源许可则从 monstertruck 起步；它 0.4.3 线还没有实体 shell 或 offset 算子，所以 `GeometryBackend::shell` 和 `offset` 会答 `BackendUnavailable`，直到在它的 offset 几何之上实现或由另一个后端补上。
- 玩家端的参考解析（采样目标表面、2D 偏移、锚点放置）没有现成 crate；它是建在后端查询和 2D 偏移之上的引擎代码。
