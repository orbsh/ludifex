# 0007 —— 区块与程序化几何的性能路线

> **语言：** [English](0007-performance-route-chunks-and-procedural-geometry.md)（主文档） · 中文

**状态：** Accepted（2026-12-28）——只记路线；实现列为 [PLAN.md](../PLAN.zh-CN.md) 的 Phase 10。
**日期：** 2026-12-28

## 背景

ludifex 渲染两类几何：增强版 Minecraft 式方块沙盒（规则体素地形加运行时区块编辑）和来自算子森林的程序化 B-rep/DAG 几何（ADR-0003、ADR-0004）。表现层是 Bevy 0.20.1；`ludifex-bevy` 已在编辑弄脏区块时切换网格并重建该区块的 `Collider::try_trimesh`，`ludifex-eval` 已按子树哈希缓存形状，并用 `Tessellation::Draft` / `Final` 区分三角化精度（Phase 9e）。PLAN 的规矩是“先有数字，再优化”。

Unreal 的性能工具链（Nanite 虚拟几何、Lumen、虚拟阴影贴图、HLOD、GPU 遮挡剔除）是对照系，但先抄它最难的部分不是本引擎的正确第一步。

## 决策

1. **第一批性能工作按 chunk 粒度做，不按三角形粒度做。** 规则体素地形先在 CPU 上从相机所在 chunk 用 flood-fill / 区块可见性图向外扩散得到可见区块集（这是体素地形的规则，比通用逐三角形遮挡查询便宜），再在相机上启用 Bevy 内置的 GPU 遮挡剔除（`bevy::render::occlusion_culling::OcclusionCulling`）配合 `DepthPrepass`，剔除剩余区块内部的网格。Bevy 的遮挡剔除是两阶段、免烘焙、在 GPU 上跑的，但默认关闭、与 `DeferredPrepass` 不兼容，且只在实测有收益时启用。chunk 级 CPU 剔除和逐网格 GPU 剔除叠在一起：chunk 级砍掉整块工作量，GPU 级处理剩下的。
2. **距离剔除与远景区块 LOD/HLOD。** 超出可配置距离的区块不渲染；远景区块合并成简化代理网格（HLOD 思路），流式加载落地后再卸载；重复方块模式用贪心网格合并，使一个 chunk 的三角形数以可见面数为界而不是体素数为界。
3. **共享网格、实例化装饰。** 求值形状通过已有的 `(子树哈希 × 内核版本)` 缓存共享：相同子树复用同一网格资产，不重复生成。装饰节点和植被做实例化（一份网格、多个变换），不每个副本各一份实体和网格；装饰节点永不带 collider。
4. **程序化 B-rep/DAG 几何守同样的规矩。** 远处节点用比近处更粗的 `Tessellation` 公差烘焙简化 LOD 网格；不可见 chunk 不重建 collider；大多数情况用简单图元、包围体或凸近似做碰撞，`Collider::try_trimesh` 只留给确实需要三角形精确碰撞的区块；拖拽草稿继续用粗公差（9e 已做），绝不写世界。
5. **继续优化之前先有数字。** 采集 PLAN 里已列的数字，再加每帧可见 chunk 数、提交的 draw call 数、三角形数、collider 重建数以及可见性计算本身的耗时；拿到数字再选下一个优化点。本条路线不引入 Nanite/Lumen 级别的子系统。

## 为什么不

- **现在照抄 Nanite 或 Lumen。** 虚拟几何和动态全局光照是整引擎级别的子系统（GPU 驱动的簇剔除、visibility buffer、几何流送、surface cache、光线追踪），内容管线成本也高；Bevy 没有对应物，而方块沙盒加程序化 B-rep 几何的大头收益来自区块层级、贪心网格合并、远景 LOD/HLOD 和实例化。
- **对体素地形做逐三角形遮挡查询。** 地形规则且按 chunk 划分；在 chunk 上 flood-fill 就能回答大部分问题，远比逐网格/逐三角形测试便宜。
- **默认每个 chunk 用完整 trimesh collider。** 大部分方块不需要三角形精确碰撞；凸体/简单碰撞体和包围体构建、模拟都更便宜，trimesh 只留给需要的场合。
- **现在就接第三方遮挡库。** Bevy 0.20.1 已自带两阶段 GPU 遮挡剔除；开源替代（Intel 已归档的 Masked Occlusion Culling、NVIDIA 的样例）要先自己维护一套渲染管线集成，在确认内置方案不够之前不接。

## 后果

- 性能路线已记录；全部是未开始的引擎工作，列为 [PLAN.md](../PLAN.zh-CN.md) 的 Phase 10，第一项任务是采集数字。
- `ludifex-bevy` 保留现有网格 collider 钩子；把大多数 chunk 换成简单 collider 并跳过不可见 chunk 是后续有测量依据的改动。
- `ludifex-eval` 不加新缓存：共享网格复用已有的子树哈希缓存，远景 LOD 是同一求值形状上的另一个三角化公差。
- 2026-12-28 调研过的开源遮挡方案（Bevy 内置、Intel MaskedOcclusionCulling、NVIDIA gl_occlusion_culling、Godot 的 OccluderInstance3D）；Umbra/Nanite 仍为专有，不是本路线的依赖。
