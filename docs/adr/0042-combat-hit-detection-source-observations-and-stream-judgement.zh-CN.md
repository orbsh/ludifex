# 0042 — 攻击命中判定：ECS 传感器观测接触，流算子做判定

状态：Accepted 2027-01-03（设计裁决，尚未实现）

## Context

流里目前只有战斗动作状态机（`CombatActionOperator`：飞踢/旋踢状态、剩余 tick、滚轮连招窗口）。格斗命中判定有一个纯规则函数 `resolve_leg_clash`（`ludifex-bevy/src/action.rs`，`LegContact`/`ClashOutcome`），但没有生产调用方：没有传感器产生 `LegContact`，也没有算子消费它。射击只有模式/相机/光标表现（`AuxMode::Aim`、准星、sniper 雾效），没有弹道、射线命中、伤害或冷却判定。app 侧只有一条几何相关规则 `TeleportState::attack_blocked_from`（传送光幕阻挡水平攻击）。在实现命中判定前，必须按 ADR-0039 的单向 ECS 桥接和单一玩法权威把「几何观测」和「玩法判定」的边界定下来。

## Decision

1. **边界：ECS 传感器只观测几何，流算子做玩法判定。**
   - 固定 tick 的 ECS 源系统只计算几何事实，并把带 tick 的源观测事件推进流 inbox：腿/身体接触候选（`LegContactObserved { attacker, defender, spin_direction, hits_effective_part, legs_collide }`，或沿用既有 `LegContact` 形状）、瞄准射线/即时光束命中（`RayHit`）、投射物接触/扫掠命中（`ProjectileContact`）、地形/障碍阻挡事实、以及传送光幕接触事实。
   - 源系统绝不判定伤害、有效帧、抵消/弹开、无敌帧、冷却、气/属性消耗或死亡；ECS 不写血量/伤害状态。
2. **流算子拥有判定。**
   - keyed 算子消费观测事件，并结合 keyed 战斗状态（动作状态与剩余 tick / 有效帧窗口、朝向与旋转方向、被击方当前动作的有效部位、无敌帧、冷却、属性/气、传送恢复门控）。纯规则函数 `resolve_leg_clash` 保持纯函数，由格斗相撞算子调用，不由 ECS 或 app 调用。
   - 格斗：相撞算子把 `LegContactObserved` 事件和双方动作状态变成 `Miss | Cancel | Bounce | Hit { attacker, victim }`；`Hit` 发出域事件（如 `DamageApplied`/`HitReceived`）到 sink，由 sink 经命令总线与 stat delta 应用伤害/属性变化。
   - 射击：投射物/射线生命周期归流。即时光束用源观测 `RayHit`；飞行投射物在流算子的 keyed 状态里保留飞行状态（出生 tick、速度、剩余寿命、归属），接触观测时判定命中有效性（多目标重叠时按确定性优先级在同一 tick 结算）。出生/消失、冷却、弹药/能量消耗、无敌帧、相位/阵营有效性、伤害都是流内决定；枪口火焰、曳光、后坐力、受击反应由表现层读镜像与域消息。
   - 依赖模式的闸门只读每 tick 的 `StreamEnv` 快照（没有模式事件）；传送光幕阻挡和到达恢复门控在传送算子落地时移进流规则（ADR-0041），取代 app 侧 `attack_blocked_from`。
3. **确定性与测试形态。**
   - 观测是带 tick 的事件；算子是 (state, events, tick, env) 的确定函数；测试喂黄金观测 trace（跨 tick 的接触/射线事件）并断言结果事件/状态。纯几何单元测试留在传感器侧；纯规则测试留在 `resolve_leg_clash` 这类函数侧。
   - 命中结果只经域事件/镜像/命令总线变化出去；表现层绝不把命中结果写回。
4. **现状。** 尚未接线：`resolve_leg_clash` 仍是未被调用的纯规则，射击判定不存在，`TeleportState::attack_blocked_from` 仍是 app 侧唯一的阻挡检查。本 ADR 记录实现的目标切分。

## Why not

- *在 ECS 里判定命中并直接写血量/伤害*：会造出第二个玩法权威和第二套修改路径，顺序不确定，破坏回放/trace 测试（ADR-0039 第 5、9 条）。
- *在流算子内做射线/碰撞查询*：流核心是引擎中立的（ADR-0039 第 13 条）；几何属于前端物理/传感器适配器，由它们推送观测，不属于引擎中立的算子。
- *从传感器或 app 调用 `resolve_leg_clash`*：规则需要 keyed 玩法状态（动作窗口、有效部位、无敌帧），并且必须同其他算子在确定性 tick 内运行；保持纯函数、由算子调用，两边都可测。

## Consequences

- 新词汇：腿/身体接触、射线命中、投射物接触的源观测事件；命中结果/伤害的域事件；格斗相撞与投射物/射线判定的 keyed 算子；经命令总线处理伤害/血量/击退的 sink 桥接。
- `resolve_leg_clash` 留在 `ludifex-bevy/src/action.rs` 作为纯格斗规则并获得流算子调用方；`LegContact` 在 Bevy 适配器增加源观测生产者。
- 射击获得第一块玩法切片：瞄准射线观测 + 即时光束判定（和/或投射物 keyed 状态）、冷却/能量消耗、伤害域事件；表现留在镜像/消息上。
- 传送算子接管闸门后（ADR-0041），移除 app 侧 `attack_blocked_from` 检查。
