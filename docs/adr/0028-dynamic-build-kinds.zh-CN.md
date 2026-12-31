# 0028 — 动态建造种类：trait + 注册表与阶段枚举计划

状态：Accepted 2026-12-31

## 上下文

建造系统原先硬编码 `BuildMode::{Wall, House, Select}`、`WallPlan`/`HousePlan`
结构体和 `stage: u8` 数值。所有渲染、碰撞、手柄、提示和指针函数都按阶段数字分支，导致阶段内容跨阶段泄漏（例如城墙曲线在框体阶段仍显示），新增一种建造要改很多无关位置。之前记录的方向是开放式扩展：建造种类边界用 trait + 注册表，每种建造内部用阶段枚举变体，每个变体只携带自己的数据与渲染（ADR-0023 是它实现的建模裁决）。

## 决策

1. **动态种类注册表。** `BuildRegistry` 是 Bevy 资源，保存 `Box<dyn BuildKind>` 工厂。`BuildKind` 只暴露元数据与计划工厂：`id() -> &'static str`、`label()`、`ground_pointer()`、`create_plan() -> Box<dyn BuildPlan>`。插件在 `register_builtin_kinds` 注册内置种类（城墙、房屋、选择）；其他插件可调用 `registry.register(Box::new(MyKind))`。重复 id 被拒绝。径向菜单标签和 1 起始热键按注册顺序生成，新种类注册后无需改 `build.rs`。
2. **`BuildPlan` 是完整的计划接口。** 对象安全的 `BuildPlan` 覆盖生命周期（`stage`、`confirm`、`delete_latest`、取消钩子）、按键（`key(BuildKey)`）、指针钩子（`hit_test`、`pre_click`、`select_click`、`handle_press`、`pointer(&mut PointerCtx)`）、表现与碰撞（`wire`、`fill`、`obstacles`、`handles`、`prompt`、`banner`、`hints`）。`PointerCtx` 携带原始输入以及地面/平面投影闭包，计划实现不直接查询 Bevy 相机。`BuildState` 持有 `Vec<Box<dyn BuildPlan>>`、选中索引和当前种类 id；`BuildMode` 收缩为 `Idle | Radial | Terrain | Kind`。
3. **阶段是只携带自身数据的枚举变体。** 每种建造拥有自己的阶段枚举：城墙 `Curve → Frame → Volume → Filled`；房屋 `Outline → Frame → Hollow → Hollowed`；选择 `Empty → Box`。线框渲染只匹配当前变体（曲线阶段画地面线，框体/体积阶段画外框边，填充阶段不画线；房屋轮廓画贴地轮廓，框体/空心画外框边，Hollowed 加内腔；选择画地面框）。实体填充只存在于 `Filled`；碰撞和手柄从拥有它们的变体派生。确认/删除消费一个变体并构造下一个，撤销恢复上一阶段数据，不需要数字阶段标志。
4. **`build.rs` 通用编排。** 所有种类共用一条指针管线：屏幕手柄 → 选中计划 `pre_click` → 对所有计划 `hit_test`（选中已有实例）→ 没有选中时按当前种类创建计划 → `pointer`。实体网格、线网、碰撞收集、手柄、HUD 提示、prompt 和 banner 都通过 trait 遍历计划。按键作为通用 `BuildKey` 路由；地形编辑保留为单独特殊模式（雕刻笔刷，不是建造种类）。
5. **模块布局。** `build_kind.rs` 负责 trait、注册表、共享人尺常量、线/三角形辅助和碰撞收集器；`build_wall.rs`、`build_house.rs`、`build_select.rs` 各自拥有一种建造的阶段枚举、几何与计划实现；`build.rs` 保留视觉实体、指针输入、地形编辑和通用系统编排。

## 为什么不

- *继续用 `stage: u8` 加更多分支：* 每个新阶段仍要在每个渲染/碰撞/提示函数里判断，而且非法状态可表达；阶段枚举变体让缺失或泄漏的阶段内容在类型上不可能。
- *封闭的 `enum BuildKind`：* 更简单，但新增种类必须改核心分发；注册表让插件/种类可以作为模块追加。
- *trait 带关联计划类型：* 不是对象安全的；`BuildPlan` 作为 trait 对象加上每种建造的阶段枚举，在种类实例层保留动态分发，同时保留类型化阶段数据。
- *在 `build.rs` 保留选中/房屋手柄逻辑再 downcast：* 扩展就是假的；指针和手柄钩子属于计划本身。

## 后果

- `crates/ludifex-app/src/build_kind.rs` 定义 `BuildKind`、`BuildPlan`、`BuildRegistry`、`PointerCtx`、`BuildKey`、`LineSegments`、共享单位与几何辅助。`build_wall.rs`/`build_house.rs`/`build_select.rs` 是内置种类；`build.rs` 是通用编排加地形。
- app 测试增至 38：城墙/房屋/选择阶段契约、指针/取消、线框分离、地基几何、人尺单位，以及一个只用于测试的 `PingKind` 通过 `BuildRegistry` 注册后即可确认、渲染和报告 HUD 提示，不改 `build.rs`。
- 之前 PLAN 里“建造阶段模型重构，未开工”由本 ADR 落地。ADR-0023 仍是生成器/参数建模裁决。
