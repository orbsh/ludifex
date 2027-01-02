# PLAN

[English](PLAN.md)

状态：pre-alpha。本文件是多级待办清单形式的 wiki 型工单：已完成项保留一句话总结，未完成项不勾选；决策与细节在链接的 ADR 里（见 [adr/](adr/README.md)）。门禁：`scripts/gate.nu`。

## 1. 玩法 / 视角（高优先级）

玩家如何看世界与在世界里移动：两种玩法模式、相机、瞄准语法和传送机动。代码：`crates/ludifex-bevy/src/modes.rs`、`crates/ludifex-app/src/{main,selection}.rs`；裁决 ADR-0038。

### 模式与相机
- [x] 术语：两种玩法模式叫代入（内部名 ARPG）与旁观（内部名 MOBA）；远程武器状态叫瞄准，旁观解除视口锁的状态叫指挥（原 RTS），建造辅助模式叫建造——文档可用 ARPG/MOBA/RTS 作说明性别名（ADR-0038）。
- [x] 代入/旁观加编辑器模式 God/Assets 由 `LudifexModes` 拥有，每个模式自带相机/控制预设（ADR-0038）。
- [x] 代入（ARPG）合并 FPS 与 RPG：平视时相机在头后 4.5 m、上方 0.55 m，抬头时沿头部射线拉近到离地 0.35 m，瞄准状态把相机前移接近第一人称（ADR-0038）。
- [x] 旁观（MOBA）是 45° 俯视，视口锁手动开关（`V`、`mode lock on|off`）：锁定跟随主角，解锁为指挥（`mode rts`）自由平移、选择与框选；Alt+滚轮调轨道半径、Alt+鼠标环绕（俯仰限制 45–85°，改变俯仰时轨道半径不变；ADR-0038）。
- [x] Tab 在代入 <-> 旁观间切换（唯一主模式切换键），Esc 退出当前辅模式（建造/瞄准）；旧 FPS/RTS 模式、锁定轴与上部中心锁定 HUD 已删除（ADR-0038）。
- [x] 点击移动让主角走向点击目标/地面，指挥状态下点选/框选并让选中角色行走；直接输入才取消指令（ADR-0038）。
- [x] 修复：切换模式不再打断行走进度——点击移动指令跨旁观 -> 代入切换保持并继续走到到达；只有 WASD/跳跃/攻击才取消（鼠标视角不取消，因为光标捕获切换会产生合成鼠标增量）（ADR-0038）。
- [x] 世界流式加载中心跟随解锁的俯视焦点（ADR-0038）。
- [ ] 按模式的瞄准语法：代入沿相机/角色朝向瞄准（含俯仰的准星；弹道与沿朝向的地面方向波，无区域瞄准），旁观用光标在地面平面瞄准（方向波、指定区域、平面弹道）（ADR-0038）。
- [ ] 传送改为普通技能：旁观地面光标技能受可视区域与时间限制；定点模式不受视野限制（到达点自动记录历史、支持单字母命名、后续加快速操作 UI）；传送阵属于定点模式且不消耗个人空间势能；传送消耗空间势能，上帝模式取消限制、没有其他特殊规则；战斗节奏 = 动作未结束时切旁观施放无前摇、到达切代入取消后摇（远距离斩击）；信标模式停用；传送是魔法克制近战的手段，带视野不对称（ADR-0038、ADR-0041、ADR-0034）。
- [ ] 武器类型驱动相机：远程武器自动进入瞄准状态，不再靠手动 `fps` 辅助风格近似（ADR-0038）。
- [ ] 点击移动的寻路（A*/navmesh/网格搜索）；目前是直线行走加障碍滑移（ADR-0038）。

## 2. 事件流 / 流处理平台（高优先级）

玩法事件流平台：输入、角色事件与环境事件作为带 tick 的 keyed 事件流过算子、窗口与定时器；世界变更仍走命令总线（ADR-0039）。代码：`ludifex-bevy/src/{stream,action}.rs`，由 `ludifex-bevy` 固定 tick 链驱动。

- [x] 核心运行时（第一切片）：类型化 keyed 事件、每 tick inbox、keyed state、滚动/滑动/计数窗口、定时器、算子管线、同 tick 下游流转与下一 tick 反馈（`ludifex-bevy/src/stream.rs`）（ADR-0039）。
- [x] 输入源归一化（第一切片）：原始键鼠事件 -> 模式感知的语义动作事件 -> `PlayerInput` 投影，替换 `read_keyboard_mouse`；模式标识符改名（`MainMode::{Embodied, Observer}`、`ControlMode::{Embodied, Command}`、`AuxMode::Aim`）（ADR-0039、ADR-0038）。
- [x] 滚轮输入切片：`RawInput::Wheel` -> `ActionCommand::Wheel` -> `PlayerInput.wheel_steps`；相机缩放（`apply_wheel_zoom`）留在 Update 呈现系统直接读 `MouseWheel`（ADR-0039、ADR-0032）。
- [x] 试点迁移（格斗动作）：`CombatActionOperator` 以 keyed 流状态和 tick 定时器运行飞踢/旋踢状态机；`LudifexAction` 是流汇写入的 ECS 镜像；`drive_actions`/`read_mouse_wheel` 已删；场景切换经 `LudifexStream::reset` 清流状态（ADR-0032、ADR-0039）。
- [ ] 汇与状态归属：sink 通过命令信封改世界；玩法状态归 keyed 流状态，ECS 只镜像做呈现/物理（ADR-0039）。
- [x] 流词汇表与汇桥：`crates/ludifex-bevy/src/vocabulary.rs`（key、原始/指针源、命令、招式/数值领域事件、输出）；`StreamOutbox` + `stream_bridge` 把输出映射到 ECS 镜像、`LudifexStats` 与 Bevy `DomainEvent` 消息；格斗动作发出 `MoveStarted`/`MoveEnded` 与试点 `StatChanged`（旋踢怒气 +10）；世界变更命令信封仍待做（ADR-0039 第 12 条）。
- [x] 指针源 + `MoveTo`/`Select` 命令：app `selection.rs` 只做传感器/UI（射线拾取 + 框选，往流队列推 `PointerObservation`）；`PointerBindingOperator` 按模式绑定 `Select`/`MoveTo`；桥写入控制台选择、`ClickMoveTarget` 与 `CharacterMoveOrders`（ADR-0039 第 12–13 条）。
- [x] 移动迁移切片 1：主角点击移动指令归 `ClickMoveOperator`（keyed 状态；`MoveTo` 设定、代入模式直接输入取消、按主角位置快照判定到达），发出 `WalkOrder` 招式事件与 `MoveOrder` 镜像写入 `ClickMoveTarget`（ADR-0039）。
- [x] 移动迁移：`drive_player` 已从 ECS 删除；`LocomotionOperator` 在固定 tick 上拥有位置/朝向、动作缓冲、计时器（冲刺/侧步/滑铲/跳跃缓冲/爬行/攀爬）、点击移动指令与重力落地状态，经 `PhysicsWorld` trait（`BevyPhysics` 适配）查询引擎物理；产出 `LocomotionMirror` 写回 Transform/PlayerLocomotion/ChunkVisibility，发出 `MoveStarted`/`MoveEnded`（Dash/SideStep/Slide/Crawl/Air/Climb/WalkOrder），数值算子发出 `StatChanged`（怒气试点）（ADR-0039）。
- [ ] 法术与元素迁移：在动作试点之上迁移法术（ADR-0036、ADR-0038）（ADR-0039）。
- [ ] 扩展注册：模块/内容包注册算子与流；跨进程逻辑扩展经命令信封/流帧桥接（ADR-0039）。
- [x] 事件轨迹黄金测试（`crates/ludifex-bevy/tests/stream.rs`）：确定性运行时测试夹具 + 物理桩；指针选择/移动指令轨迹、锁定旁观点击、格斗+移动招式/数值轨迹、重置语义（ADR-0039）。
- [ ] 性能与验证：批处理、静态算子图、类型化缓冲；每 tick 开销测量（ADR-0039）。

## 3. 动作（法术、格斗）

战斗与移动：法术（元素魔法）和格斗/动作招式。代码：`ludifex-bevy` 动作/移动；裁决 ADR-0030、ADR-0032、ADR-0035、ADR-0036、ADR-0037。

### 法术
- [ ] 元素魔法实现：战斗属性、气、四元素、混合法术与按法术定义的元素配方、由场地元素活性封顶的每元素槽位、亲和度与熟练度、无职业表（ADR-0036）。
- [ ] 法术瞄准种类接入按模式的瞄准语法（ADR-0038）。

### 格斗与移动
- [x] 动作系统第一切片：状态派生飞踢、滚轮转向/旋踢与腿部碰撞，`PlayerInput.wheel_steps` 为一等输入（ADR-0032）。
- [x] 1v1 锁战与气对决（ADR-0030）。
- [x] 移动：走/跑/跳/冲刺/侧步/滑铲/爬行/攀爬，带双击与缓冲计时；代入中滚轮是腿部动作输入，不再变焦（ADR-0032、ADR-0038）。 攀爬只适用于树干与树冠；建造的墙、围墙、屋顶与流式建筑只阻挡不可攀爬。
- [ ] 攻击命中判定切分（ADR-0042）：固定 tick 的 ECS 传感器把几何观测（`LegContactObserved`/`RayHit`/`ProjectileContact`）推进流 inbox；keyed 流算子判定格斗 `Cancel/Bounce/Hit`（调用纯函数 `resolve_leg_clash`）、射击即时光束/投射物生命周期、无敌帧/冷却/消耗与伤害；ECS/app 不做命中判定也不写血量；传送光幕阻挡移入流规则。
- [ ] 战斗传送实现：空间势能结算、定点模式不受视野限制与历史单字母命名、动作未结束切旁观施放无前摇、到达切代入取消后摇；流形态 = 一条带 `windup_ticks`/`recovery_ticks` 的 `Command::TeleportCast`、keyed `TeleportOperator` 内部相位、`TeleportArrived` 源观测、`TeleportMirror` + 相位消息、传送不再重置动作状态；信标模式停用（ADR-0041、ADR-0035 已被取代）。
- [ ] 树冠缓冲与反弹：四面实体反弹面、连弹逐次更高、侧向反弹；反弹计算按手感设计，不要求严格物理（ADR-0037，未实现）。
- [ ] 动作系统第一切片之后的剩余切片（ADR-0032）。

## 4. 建造

玩家建造的结构与地形编辑，从方案到分阶段输入持久化。代码：`crates/ludifex-app/src/{build,build_kind,build_wall,build_enclosure,build_roof}.rs`；裁决 ADR-0028。

- [x] 建造是旁观的辅助模式：`B` 开径向菜单，`Ctrl+B` 地形编辑，`Esc` 退出，俯视模式下笔刷禁用（ADR-0038）。
- [x] 动态建造种类：`BuildRegistry` 由 `BuildKind` 工厂组成，方案按阶段枚举（wall / fence：Curve/Frame/Volume/Filled；enclosure：Outline/Frame/Hollow/Hollowed；select：Empty/Box；roof：Base/Frame/Volume/Filled，可调脊长、高度、厚度）（ADR-0028）。所有建造厚度设置统一用滚轮，向上加厚。
- [x] 分阶段建筑用户数据：各阶段输入（`StagedBuildingInputs`）持久化，加载时由方案重建几何与碰撞（ADR-0034）。
- [x] 地面工具、Blender 式 1 像素线框、贴地十字与框选工具；个人标记与场景建筑都持久化（ADR-0023、ADR-0028、ADR-0034）。
- [x] 传送阵作为特殊建筑：底座+立柱几何与 `array add|list|remove|teleport` 命令（ADR-0034）。
- [ ] 传送阵成为玩法对象：建造成本、激活/充能、固定锚点（ADR-0038）。
- [ ] 装饰阶段输入为空占位，装饰尚未建造（ADR-0034）。
- [ ] 蓝图/即时与模块/自由建造流程在 wiki 有设计但未实现（wiki `game-design-logic.md`）。

## 5. 输入系统

键盘、鼠标、滚轮如何进入游戏：绑定、捕获、热键与光标。代码：`ludifex-bevy` `PlayerInput`、`read_keyboard_mouse`、`LudifexInputMap`；裁决 ADR-0010、ADR-0032、ADR-0038。

- [x] 键鼠玩家输入与体素拾取（WASD、鼠标视角、跳跃/蹲下、左右键工具）（Phase 14）。
- [x] 输入捕获（`LudifexInputCapture`）在控制台/帮助浮层打开时阻止世界输入（ADR-0010）。
- [x] 模式热键与指针处理：Tab 代入 <-> 旁观、Esc 退出辅模式、V 旁观锁、按模式的光标形状（ADR-0038）。
- [x] 统一模式状态机：`LudifexModes::apply(ModeTransition)` 是唯一转换入口（带守卫与 `ModeChange`）；app `mode_control.rs` 是唯一模式键翻译器（Tab/Esc/V/B/Ctrl+B，含建造辅模式）；模式只做输入分类、不进玩法流；剑与法术两通道切换的玩法定名双重奏（Duet）（ADR-0040）。
- [x] 主模式往返（连按两次 Tab）不产生变化：辅模式列表按主模式寄存/恢复（`aux_by_main`），建造编辑器挂起并恢复（系统按 `build_active` 门控），只有显式 Esc/辅模式命令才清空，锁/视角状态（view_distance、俯视轨道、焦点、按模式的选择）保留（ADR-0040）。
- [x] 滚轮作为一等双向输入供动作系统与旁观相机缩放使用（ADR-0032、ADR-0038）。
- [x] 按模式的虚拟键盘 HUD 用键帽列当前有效按键（ADR-0024，经 ADR-0038 修订）。
- [ ] 补全代入中第一切片之后的滚轮腿部动作接线（ADR-0032）。

## 6. 界面 UI

屏幕上的界面：帮助、控制台、HUD、面板与浮层。代码：`crates/ludifex-app/src/{ui,hud_keys,asset_mode}.rs`；裁决 ADR-0010、ADR-0025。

- [x] 帮助浮层、配置页与命令控制台（ADR-0010）。
- [x] 仅上帝模式的资产管理面板与 amiibo 式资产投放（ADR-0025）。
- [x] 全窗口视口框，删除旧上部中心锁定 HUD（ADR-0038）。
- [ ] 瞄准施法 UI：代入准星瞄准，旁观地面方向线与区域圈预览（ADR-0038）。
- [ ] UI 统一：相机页、帮助文本与模式文案的中英文同步（ADR-0038）。
- [ ] UI 要有独特、简洁、高性能的设计语言——独特、统一的设计与视觉语言；HUD 尽量用抽象图标而不是文字，早期四层锁定图标（十字、方、圆、翼，程序化 SDF 图标）是好的参照例子（锁定 HUD 本身已删，图标语言可复用）。
- [ ] HUD/帮助显示正式术语（代入/旁观/瞄准/指挥/建造）；需打包 CJK 字体，因为 Bevy 默认字体没有中文字形。

## 7. 植被

程序化植物与树：从散点到树冠平台与摧毁；树冠反弹仍未实现。代码：`crates/ludifex-app/src/{canopy,tree_lifecycle,grass}.rs`、`crates/ludifex-world/src/heightmap.rs`；裁决 ADR-0026、ADR-0027、ADR-0029、ADR-0031、ADR-0037。

- [x] 高度场植被按湿度/光照/坡度散点（芦苇、柳树、阔叶树、针叶树、蕨、花、草丛）（Phase 16）。
- [x] 高大藏人草丛与砍伐摧毁（ADR-0029）。
- [x] 树冠作为互动木板平台：分层楼板、叶层 BSP 切分与 LOD（ADR-0026、ADR-0027）。
- [x] 树防御形态：默认全向树与单向防御树（ADR-0031）。
- [ ] 树冠缓冲与反弹（ADR-0037，未实现；允许游戏化公式，不要求严格物理）。

## 8. 性能

流式加载、可见性与启动开销；GPU 计时仍未测量。代码：`ludifex-world` 高度场/流式，`ludifex-bevy` 可见性；裁决 ADR-0007、ADR-0033。

- [x] 区块可见性、距离剔除、HLOD 代理、贪心网格合并与共享网格句柄（ADR-0007）。
- [x] 2 km 地图流式修复：候选区块按流式焦点扫描、逐区块确定性散点、渐进式区块生成（ADR-0033、ADR-0034）。
- [x] 启动耗时分析：world 启动单计算线程约 5.4 s 主要花在 debug 的 `HeightMap::large`，窗口约 6.8 s，完整场景约 13.6 s（分析）。
- [ ] 启动耗时优化：缓存或优化高度场生成（world 场景文件在未雕刻/未应用前仅 43 字节）。
- [ ] GPU 帧时间与 draw call 计数只在无头测试测过，第一次带性能分析的构建待做（ADR-0007）。

## 9. 扩展

接入引擎命令总线的内容包与逻辑扩展。裁决 ADR-0001、ADR-0006。

- [x] 模块清单、选择解析与内核调度集（ADR-0006）。
- [x] 日志线上的版本化命令信封，命令总线是唯一的变更 API（ADR-0002，Phase 9a）。
- [x] 作用域规则源、场地/标签查询与反应表（ADR-0002，Phase 9b）。
- [x] Wasm 逻辑扩展宿主带每 tick fuel 限制与共享内容包合约（Phase 9c）。
- [x] Induction 形状的常驻子进程逻辑宿主（Phase 18）。
- [ ] 每 tick 超时/epoch 预算，以及把 JSON-line 子集换成异步 `induction-host` crate（Phase 18.4）。

## 10. 参数化建模

几何创作内核：op IR、算子森林、求值器、glTF 桥与参数化生成器。Crate：`ludifex-{op,kernel,eval,store,world,ext,blender}`；裁决 ADR-0002、ADR-0003、ADR-0004、ADR-0005、ADR-0023。

- [x] op IR、算子 DAG 与子树哈希，求值器缓存按哈希 × 内核版本键控（ADR-0002、ADR-0004）。
- [x] 内核算子集与几何后端 seam；boolmesh 网格后端覆盖布尔与造型算子（ADR-0005）。
- [x] 算子森林、物品树与四个根来路，带引用强度与区块增量（ADR-0003）。
- [x] glTF 导入带锚点 extras 与重新发布的迁移/丢失记录（Phase 8）。
- [x] 参数化生成器建模与分阶段结构化输入；人偶/动物 creature spec 生成器与人形三角形预算（ADR-0023、ADR-0021、ADR-0022）。
- [x] CC0 木制人偶 GLB、程序化人偶/人形/鹿与低多边形模型（ADR-0018、ADR-0019、ADR-0020、ADR-0016）。
- [ ] B-rep 内核推迟，直到需要精确曲面或 CAD 导入（ADR-0005）。

## 11. 角色 / 建模

角色及其视觉建模，默认像树一样程序化生成。代码：`crates/ludifex-app/src/{creature,wooden,humanoid,mannequin,lowpoly}.rs`；裁决 ADR-0018、ADR-0019、ADR-0020、ADR-0021、ADR-0022、ADR-0023、ADR-0034。

- [x] 主角当前用 2.7k 木偶 GLB 占位；27k 档位已移除、1k 对比档位留在营地（ADR-0034）。
- [x] 程序化低多边形模型与数据驱动 creature spec 生成器（木偶、鹿、人形三角形预算）（ADR-0016、ADR-0021、ADR-0022）。
- [ ] 主角最终造型不一定是木偶——木偶只是占位；最终角色要像树一样有自己独特的建模风格（专门的程序化/风格生成器）。

## 12. 其它未解决

不属于单一主题的横切遗留项。

- [x] 地形块命名固定为 `terrain/<x>/<z>`（ADR-0008）。
- [ ] 引用命名：锚点名在重新发布间保持稳定 id（ADR-0008）。
- [ ] 内建用户数据之外的情景持久化：无限地图与 journal/voxel 持久化待做（ADR-0033）。
- [ ] `PointerMode::Shoot`（`cursor shoot` 准星）仍用已退役的模式名；改名或并入按模式的光标规则。

## 13. 想法索引（Idea 节）

还没落成裁决的想法与待定设计问题；这里只做索引，细节留在所引的文档里。

- 传送能量与模式：静止不动积攒「空间势能」用于传送；具体数值对玩家隐藏；传送阵属于定点模式且不消耗个人空间势能；上帝模式取消限制，没有其他特殊传送规则；定点模式不受视野限制，到达点自动记录历史，支持单字母命名，后续加快速操作 UI（ADR-0041；wiki `game-teleport-markers-and-build-data.md`）。
- 有上限的成长：升级是辅模块，等级上限参照 MOBA（10 级合理）；拒绝无限升级与无限增长的数据——第一性原理是「好玩」不是「成瘾」，数值太高难平衡、玩家也无法建立合理心智模型（wiki `game-design-logic.md` 平衡）。
- 主场优势扩展：范围增益道具，通过能量建筑补能后成为永久性效果；能量建筑可以联网（wiki `game-design-logic.md` 核心玩法框架）。
- 地图结构：地图上有区域网格与个人等级（按块独立等级）；想法：滑翔翼玩法、等高线地图（wiki `game-design-logic.md` 核心玩法框架）。
- 核心玩法框架（wiki `game-design-logic.md` 核心玩法框架）：法术（全局级别）与武技是两类战斗能力；传送不属于两者，有独立的空间势能体系；召唤类技能是兵营类玩法（RTS）；属性有级别、每级给可重新分配的属性点；玩家等级按小地图块独立（上限 10 级）；主场优势主要和建筑相关，也包括本地等级：防守方在自己的块里玩得久已练起等级，外来玩家首次进攻是 1 级，这鼓励玩家清掉自己区域里的怪、让外来玩家难以在别人地盘升级；地形知识是玩家自身的理解；视野公平，局部优势靠地形等创造。
- 开放世界待定问题（wiki `open-world-arpg-design.md` §待定）：桥的容量与重建产权；填海最小成岛尺寸与飞地规则；建筑残骸规则；航海限制档位；怪物岛贡献公式；小刷怪点产出；战败规则三档；平原防御成本曲线；星尘可否转移；岛移动能耗曲线；智力如何被看见；接触面宽度算法；撞墙硬直/起身帧；隐蔽与探测比例。
- 技术待定（同上 §待定）：纪元阈值与合服顺序；世界包格式；地形块存储分层；物理 tick 与批量提交边界。
- 运营待定（同上 §待定）：联邦资产边界（可复制 vs 唯一）；链的形态（只登记 vs 发币）；玩法的最终形态。
- 后续方向（wiki `game-design-logic.md` 后续方向）：先深化射击/模式，再植被、UI、资产管理。
