# 0020 —— 算法生成木质人偶与模型来源调研

> **语言：** [英文（主）](0020-procedural-wooden-mannequin.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

基本策略是模型都用算法生成，以精确控制低模。开发阶段主角保留下载的 CC0 绑定木质人偶 GLB（ADR-0018）作为对比基线。现在需要木质人偶本身的算法生成版本，并了解动物模型以及高模采样成四边面低模的现成方案。

## 决定

1. **新增 `crates/ludifex-app/src/wooden.rs`**：复用共享的 `FlatMesh`/`limb_flat`/`add_blob` 原语生成约 1.8 m 的对称低多边体木质画用人偶。浅白蜡木身体、深胡桃木球关节、无五官蛋形头；长肢体 8 边并水平分成 4 段（每段 32 个四边形 / 64 个三角形），零 jitter、固定环相位。总计 **920 个三角形**（木材 640 + 胡桃木关节 280），两个材质部件（木材、胡桃木）。
2. **保留主角 GLB 不变**，新增一个对比角色 id 4 `Ash`，位置 `(65.6, 102.5)`，模型 `CharacterModel::WoodenMannequin`；`CharacterSpawn` 增加 `model: CharacterModel { MannequinGlb, Humanoid, WoodenMannequin }`，两个人偶并排显示。同伴仍是 `Humanoid`。
3. **Gate**：`nu scripts/gate.nu` 全绿（app 12 个测试；`wooden` 测试检查对称、单位平面法线、落地、身高 1.75–1.85 m 和 900–1700 三角形预算）。
4. **高模采样 / 四边面重网格调研结论**（用于以后动物/道具）：
   - 曲率感知的三角面简化已有成熟算法：二次误差测度边折叠（Garland & Heckbert 1997）及特征/曲率加权变体。工具：libigl `qslim`、Open3D `simplify_quadric_decimation`、pymeshlab/MeshLab 的 Quadric Edge Collapse、Blender Decimate、meshoptimizer（Rust crate `meshopt`）做 LOD。这些输出三角形，不是四边形。
   - 四边面为主需要场对齐四边形重网格：Instant Meshes（Jakob et al. 2015，`wjakob/instant-meshes`）、QuadriFlow（Huang et al. 2018，`hjwdzh/QuadriFlow`，Blender 的 QuadriFlow Remesh）、AutoRemesher（`huxingyi/autoremesher`）；曲率自适应 CVT 粗化：ACVD（`valette/ACVD`）、CGAL isotropic remeshing。曲率/特征检测（二面角、曲率极值）通常只用于标记特征或控制元素尺寸；四边形拓扑来自方向场，而不是直接对曲率极大值采点。
   - 对木质人偶这种刚性分段物体，直接参数化构造优于对 267k 三角形 GLB 采样：每段肢体保持独立刚体，环线天然按四边形排布再拆三角形，比例和 920 三角形预算精确可控；对蒙皮 GLB 重网格不会自动拆开关节段，也不能保证纯四边形而无需清理。
5. **动物资源/库调研结论**：没有找到成熟的 Rust/Bevy 运行时程序化动物库；现成 CC0 低模包括 Quaternius（Animated Animals 12 种、Farm Animal Pack 7 种、LowPoly Bundle 250+，CC0，glTF/FBX/Blend）、Kenney Cube Pets（CC0）、Poly Pizza 列表。网页「动物生成器」（如 mediageni Low Poly Animal Generator、lowpoly3d AI）是工具/服务，不是可嵌入的库。自己用参数化生成器是可控路线；现成 CC0 资源可作参考或临时占位。

## 后果

- 场景里两种人偶并排可见：细节丰富的 CC0 GLB 主角和 920 三角形的算法生成 `Ash`。算法版本与低模世界风格一致，成本比 267k 三角形 GLB 低两个数量级。
- `CharacterSpawn.model` 把模型来源显式化，便于以后扩展动物/生物种类。
- 以后若从高模采样动物，用 Instant Meshes/QuadriFlow/AutoRemesher 离线处理再导入四边形结果；不要把这些重型 C++ 工具塞进运行时 crate。
