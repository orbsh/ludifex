# 0021 —— 数据驱动的生物规格生成器（人偶与动物共用）

> **语言：** [英文（主）](0021-creature-spec-generator.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

第一版程序化木质人偶把每个坐标硬编码在 Rust 里，外观块状；用户问部位、比例、曲线是否数据化（这样四肢长短等可调），以及同一套生成算法能否用于其它动物。旧人偶还存在腰关节被躯干遮住、头方、四肢公式固定等问题。

## 决定

1. **新增 `crates/ludifex-app/src/creature.rs`**：一个通用生成器，实例化 `CreatureSpec`（纯数据）。每个 `BoneSpec` 包含 `parent` / `parent_attach`（父骨 0–1 位置）、`offset`、`direction`、`length`、`radii`（Catmull-Rom 半径控制曲线）、`sides`、`bands`、`width_scale` / `depth_scale`、`material`、`joint: Option<JointSpec>`、`side: Center | Both`。几何左右对称、平面着色、零 jitter、固定环相位；`Side::Both` 只生成正 X 侧并附加精确 X 镜像副本。同一生成器可处理任意数量肢体、脊柱段、颈、头、尾、耳等。
2. **人偶即数据**（`wooden.rs` `WOODEN_MANNEQUIN`）：骨盆/躯干用曲线半径轮廓，腰、颈、肩、肘、腕、髋、膝、踝胡桃木球关节清晰可见，蛋形头用 Catmull-Rom 曲线，8 边 4 段长肢体，约 1.8 m，木材+胡桃木两部件共 **1,784 个三角形**。调整时改 `thigh.length`、`calf.length`、`radii`、`width_scale`、`sides`、`bands` 等数据即可。
3. **同一算法生成动物**（`DEER` 规格）：躯干沿 +Z，颈/头/耳/尾与四条两段腿加斜蹄；棕色皮毛、奶白尾、深色蹄；**832 个三角形**。作为 id 5 `Doe` 生成在主角旁，证明生成器共用；Ash（id 4）仍作程序化人偶对比，Hero 仍是 CC0 GLB。
4. **Gate**：`nu scripts/gate.nu` 全绿（app 13 个测试；人偶与鹿的对称、单位平面法线、三角形预算与动物尺寸）。
5. **调参指南**：长度/位置是数据；半径曲线是控制点数组（`&[f32]`）按段插值；粗细/截面比是 `width_scale`/`depth_scale`；面密度是 `sides`/`bands`；关节可见度是 `JointSpec.radius` 与相邻半径之比。

## 后果

- 模型形状无需改生成器代码即可编辑；新增动物只需增加一张 `CreatureSpec` 表。
- 旧的专门 `humanoid.rs` 生成器仍保留用于衣服/头发/眼睛 blob；下一步把它统一到 `CreatureSpec`（需增加 blob 装饰支持）。
- ADR-0020 的 1,784 三角形版人偶布局由改进后的 1,784 三角形曲线版取代；CC0 GLB 主角不变。
