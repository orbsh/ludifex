# 0022 —— 普通人形并入生物规格生成器并支持三角形预算

> **语言：** [英文（主）](0022-humanoid-spec-budget.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

木质人偶和鹿已改到数据驱动的 `CreatureSpec` 生成器（ADR-0021），而普通人形 `humanoid.rs` 仍是旧的硬编码构造器。用户要求普通人形也按同一模式改，改善粗糙感，并支持可设置的面/三角形预算（例如 5,000，且可以更高）。

## 决定

1. **给 `CreatureSpec` 增加 blob 装饰**：`BlobSpec { parent, side, parent_attach, offset, scale, material }` 生成非管状部件（鼻、下巴、头发、眼睛、靴尖）；`CreatureSpec.blobs` 为数据切片（人偶/鹿用 `&[]`）。
2. **通用生成器支持三角形预算**：`CreatureSpec.triangle_budget: Option<usize>`；`creature::generate_with_budget(spec, budget)` 用二分加平台采样寻找细分系数，按比例放大每根骨的 `sides` 和 `bands`，使总三角形数（含固定的 20 三角形球关节/blob）尽量接近目标。细分不低于基础数据；`generate(spec)` 使用 `spec.triangle_budget`。
3. **`humanoid.rs` 重写为数据**：共享 `HUMAN_BONES`（骨盆、上衣下摆、躯干、腰带、颈、头、手臂、手、大腿、小腿、靴筒）与 `HUMAN_BLOBS`（鼻、下巴、后发/刘海、眼、靴尖）；四组固定 5 材质配色（皮肤、上衣、裤子、头发、皮革）按 id 选择；默认预算 `5_000`；`generate_humanoid(look, Option<usize>)`。旧硬编码构造器删除。
4. **运行期覆盖**：`LUDIFEX_FACE_BUDGET=<faces>` 在启动时覆盖人形预算，例如 `LUDIFEX_FACE_BUDGET=8000 cargo run -p ludifex-app -- 2026`。更高值会细化 sides/bands；更低值被夹到基础数据。
5. **Gate**：`nu scripts/gate.nu` 全绿（app 14 个测试）。新人形测试：默认 5k 预算落在 4,500–5,500 三角形、左右对称 `min.x + max.x < 0.002`、单位平面法线、身高/落地；2,500 < 5,000 < 8,000 预算生效（接受 2_200..=2_800 与 7_200..=8_800）。

## 后果

- 三类算法生成角色（普通人形、木质人偶、鹿）现在共用同一个数据驱动生成器；改形状改 bone/blob 数据，改光滑度改预算数字而不必逐部件改参数。
- 人偶和鹿保持精确数据预算（1,376 / 808 三角形）；人形默认 5,000 三角形，可通过 spec/调用参数/环境变量升降。
- blob 装饰是 20 三角形二十面体，不随预算细分；头发/眼睛/脚保持低模，管状部件随预算变光滑。
