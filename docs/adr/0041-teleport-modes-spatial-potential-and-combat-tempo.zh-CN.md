# 0041 — 传送瞄准模式、空间势能与战斗节奏（信标模式停用）

状态：Accepted 2027-01-03（设计裁决，尚未实现——目前只实现了旁观地面光标传送）

## Context

ADR-0035 提出过以信标锚点（飞雷神形态）作为主战斗传送：投出信标，粘在墙面或敌人身上，再传送过去，并配套到达预警时间线和标记管理。此后旁观地面光标传送技能落地（ADR-0038），模式也收拢为纯输入分类并出现双重奏节奏（ADR-0040）。这给出另一种不靠信标实体的战斗传送答案：由模式切换和共享的空间势能资源构成；同时也需要明确定点传送（标记、传送阵）的角色。

## Decision

1. **信标模式（飞雷神）不再启用。** ADR-0035 的信标锚点机制（投掷信标、手摸落标、粘敌人、三标记先进先出上限、到达预警时间线、完美触发窗口）不再启用。ADR-0035 在战斗传送机制上被取代。
2. **战斗传送靠模式节奏（双重奏），不靠信标。**
   - 动作尚未结束时切换到旁观模式再传送，**没有前摇**：旁观的输入分类在动作中途接受传送施放，不经过前摇阶段。
   - 到达目的地时切换代入模式，**取消后摇动画**，立即进入可攻击状态，落点可以直接接下一招。
   - 操作足够快时可以实现远距离斩击：刀落下的时候角色出现在对手面前。瞬移仍然需要空间势能（第 3 条）。
   - 这解决了当初为信标而提出的战斗应用问题：传送的战斗用法来自切换输入通道的节奏，而不是发射锚点。
3. **空间势能是传送的代价。** 静止不动积攒空间势能，传送消耗它，具体数值对玩家隐藏（静止等待成为战术动作而不是消极状态）。上帝模式取消空间势能限制（无限）；上帝模式没有其他特别的传送规则。
4. **定点模式。** 传送有不受可视区域（视野）限制的定点模式。每次到达的点自动记录进历史；历史点可以用单个字母命名保存（后续添加快速操作的专用 UI）。传送阵也是定点模式，不消耗自己的空间势能。
5. **现有编辑器传送工具保留。** 个人标记、可建造传送阵和上帝模式空投保持已实现形态（ADR-0034）；其玩法角色按本裁决：传送阵是定点模式且不消耗个人空间势能，上帝模式唯一的传送特权是空间势能无限。
6. **流处理设计（未实现）：一个传送施放命令带两个时间参数，相位留在同一个 keyed 算子里。**
   - 词汇：绑定只发一条 `Command::TeleportCast { target: [f32; 3], grounded: bool, windup_ticks: u32, recovery_ticks: u32 }`；数值是内容数据，单位 tick（64 Hz）。施放那一 tick 若 `env.main_mode == Observer` 且角色动作仍活跃（由 `MoveStarted`/`MoveEnded` 维护的派生 `action_active` keyed 事实，ADR-0039 第 11 条），生效前摇归零。位移仍是独立的世界命令 `Command::Teleport { feet, grounded }`，由算子在 Windup 结束时发给 `LocomotionOperator`；施放命令与位移命令不合并。
   - `TeleportOperator`（按角色 keyed）拥有 `Idle -> Windup{remaining} -> Transit -> Recovery{remaining} -> Idle`。等待加载是引擎源观测 `TeleportArrived`（ADR-0039 第 9 条）：它只触发进入恢复阶段，不计入任何一半时间，也不是第二个传送事件。恢复阶段倒数 `recovery_ticks`；每 tick 读取 `env.main_mode`，第一次看到 Embodied 就把剩余恢复取消（攻击门控同 tick 打开；`TeleportOperator` 在 tick 顺序中排在 `CombatActionOperator` 之前）。旁观模式下恢复走满。
   - 模式切换留在流外：没有 `ModeChanged` 事件。无前摇规则和恢复取消都是对每 tick `StreamEnv` 快照的纯读取；黄金测试会记录每 tick 的 env 快照以保证确定性回放。
   - 传送不重置 `CombatActionOperator` 的 `ActionMachine`；实现时移除现在收到 `Command::Teleport` 就 reset 的行为。进行中的动作继续倒数，可以在目的地结算，而恢复门控在恢复结束或被取消前挡住新攻击。
   - 表现层不用拆分流事件就能看到相位：每 tick 的 ECS 镜像 `TeleportMirror { phase, remaining_ticks, windup_ticks, recovery_ticks }`，加上桥接层投影的一次性相位转换消息（`TeleportStarted`、`TeleportArrived`、`TeleportEnded { reason: Finished | Cancelled }`）。
   - **没有 source 到 sink 的直连。** source 观测以带 tick 的事件进入流 inbox，keyed `TeleportOperator` 消费它们，只有它的 outbox（镜像 + 相位消息）到达 sink 桥接。`TeleportArrived` 由固定 tick 的引擎传感器在目标 chunk/支撑就绪时产生，绝不由表现动画播完触发或由 sink 回调。现有 app 的 `TeleportState` 相位机变成纯表现层：读取 `TeleportMirror` 和相位消息，不再向 `CommandInputQueue` 注入 `Command::Teleport`、不再 pin 角色 Transform/速度、不再决定玩法计时。位移 `Command::Teleport` 由 `TeleportOperator` 作为同 tick 下游流事件发给 `LocomotionOperator`（ADR-0039 第 9 条），不从 Update 发。即使目标已加载也走 `Transit` 加下一 tick 的 `TeleportArrived` 观测（统一一条路径，没有捷径分叉）；恢复取消只由算子读 `StreamEnv` 决定，表现层收到 `Cancelled` 只负责掐动画。

## Why not

- *保留信标锚点作为主战斗传送*：它需要投掷飞行物、标记管理、粘墙面/粘敌人、到达预警时间线和一长串反制规则，来复现双重奏模式切换已经提供的节奏交互；信标当初是在解决战斗应用缺失的问题，本裁决直接给出了答案。
- *用可视区域限制定点模式*：命名点、历史记录和传送阵都是当前相机视野之外的锚点；按视野限制会让它们失去作为出行点的意义。
- *给上帝模式加额外传送规则*：编辑器特权已经体现为去掉空间势能消耗；再搞上帝模式专属的传送行为只会让规则分叉、没有玩法收益。
- *把传送拆成两个流事件（离场与到达），每半各带一个计时参数*：这会把算子内部相位暴露成词汇并重复转换逻辑；一条施放事件带 `windup_ticks` 和 `recovery_ticks`、相位留在算子内部更小。只有到达就绪需要单独的源观测，因为 chunk 加载是外部事实而不是玩法上的半段。

## Consequences

- 只是设计裁决：现有实现（旁观 T 地面光标技能、标记/传送阵/空投、上帝模式空投）不变。空间势能结算、历史单字母保存、动作中途无前摇施放、到达取消后摇、定点模式不受视野限制，以及上面的流形态（带两个时间参数的 `Command::TeleportCast`、`TeleportOperator`、`TeleportArrived` 源观测、`TeleportMirror`、相位消息、移除传送对动作状态的 reset）均待实现。
- ADR-0035 在战斗传送机制上被取代；ADR-0038 的传送距离规则修订为定点模式不受可见区域限制（地面光标技能的距离/时间限制仍属内容数据，归 ADR-0041）。
- 双重奏卖点（README）现在包含传送节奏：动作未结束先切旁观施放传送无前摇，到达切回代入取消后摇立刻进攻。
