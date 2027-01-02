# 0032 — 动作系统：状态派生的飞踢、滚轮转向与腿部碰撞

状态：Accepted 2027-01-01（第一切片已落地）

## Context

移动层（`MoveAction`）覆盖行走、奔跑、跳跃、滑铲与攀爬，但没有战斗动作层。鼠标滚轮目前只用于镜头缩放，尽管它是双向的一等输入（见 wiki `mouse-wheel-input`）。现有木质人偶 GLB 只有 `run`/`walk` 两段动画，战斗动作暂时不能依赖导入的攻击动画。

## Decision

1. **动作层独立。** `ludifex_bevy::action::LudifexAction` 跟踪 `Idle / FlyingKick / SpinKick`；移动层仍然决定位移，动作层只消费攻击键边沿与带符号的滚轮步进。
2. **状态派生飞踢。** 空中且移动状态为 `MoveAction::Air` 时按攻击键进入 `FlyingKick`，持续 `FLYING_KICK_TIME`；落地或时间耗尽回到 `Idle`。
3. **滚轮为一等输入并优先给动作。** `PlayerInput.wheel_steps` 携带带符号滚轮步进。动作占用滚轮时（`FlyingKick` / `SpinKick`），`read_mouse_wheel` 不缩放镜头；动作空闲时镜头缩放行为不变。
4. **旋风踢有前提。** 处于 `FlyingKick` 且仍在有效窗口（`remaining > SPIN_KICK_ENTRY_MIN_REMAINING`）时，滚轮方向进入 `SpinKick`，旋转方向取 ±1 并驱动旋转角；空闲时滚轮不会发动旋风踢。
5. **腿部碰撞判定。** `resolve_leg_clash` 在双方腿相撞时先比较旋转方向：方向相反则抵消并停止双方动作，同向则弹开，其它情况腿到达有效部位判 `Hit`，没有接触为 `Miss`。
6. **第一切片的表现缺口。** 素材里没有踢击动画，因此应用先用角色整体程序化旋转表现旋风踢；动作数据留在代码常量里，后续替换为动画片段不改变动作状态契约。

## Why not

- *把攻击塞进 `MoveAction`*：抹掉移动与动作的边界，移动测试会依赖战斗计时。
- *滚轮继续只做镜头缩放*：忽视普遍存在的双向输入，违背滚轮一等输入原则。
- *从空闲态直接触发旋风踢*：裁决要求前提（飞踢状态及其有效窗口），否则滚轮变成无条件攻击键。
- *等攻击动画到位再实现*：状态规则和碰撞判定不依赖动画素材；程序化旋转先给出即时反馈，动画后续补。

## Consequences

- `ludifex-bevy` 拥有 `action.rs`、`LudifexAction`、`LegContact`、`ClashOutcome`、`resolve_leg_clash` 与 `PlayerInput::{attack_pressed, wheel_steps}`；`LudifexInputMap.attack` 默认为 `F`。
- 滚轮处理共享：动作占用时给动作，空闲时保持镜头缩放；建造厚度调节不变。
- 后续工作：对角色有效部位做真实命中检测、踢击动画片段或程序化肢体姿态、敌方动作/反应与生命值。命中判定按 ADR-0042：ECS 传感器发出接触/射线观测，keyed 流算子做判定并调用纯函数 `resolve_leg_clash`。
