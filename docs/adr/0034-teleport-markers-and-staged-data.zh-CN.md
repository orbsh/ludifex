# 0034 — 传送标记、人物模型档位与分阶段建筑用户数据

状态：Accepted 2027-01-01（已落地：人物档位、标记传送动画与加载等待、建造编辑器分阶段方案、传送阵特殊建筑与上帝模式空投）

## Context

先记录三项玩法/数据需求：营地人物模型档位、带加载读条视觉的标记传送、按建造阶段保存的建筑用户输入数据。

## Decision

1. **人物模型档位（营地）**：
   - 默认可操作角色使用 2.7k 英雄模型（`wooden-mannequin/stylized-mannequin-rigged-light.glb`，`HeroLightMannequin`，2,674 三角形）。26.8k/27k 原版已按用户要求移除（2027-01-02）：资产文件、`MannequinGlb` 变体与对比角色均已删除；只剩 2.7k 与 1k 档位。
   - 增加 1k 档（`wooden-mannequin/stylized-mannequin-rigged-1k.glb`，`Hero1kMannequin`，目标约 1,000 三角形）作为对比档位。
   - 人物放回营地：默认 2.7k 主角在营地出生点，1k 对比在营地内附近（不在围栏外）；鹿/动物角色保持原样。（已实现：`Hero1kMannequin` + `stylized-mannequin-rigged-1k.glb` 1,002 三角形；主角默认 2.7k；1k 对比生成在营地；擂台主角也改为 2.7k。）
2. **位置标记与传送**：
   - 个人标记属于场景本地用户数据，用字母命名：`mark [name]` 记录玩家当前站立位置并保存高度（完整脚底坐标，不按地形高度重算）；未提供名字时从 `a` 开始取下一个未使用字母（跳过已有名字，`z` 之后为 `aa`），提供名字则保留/更新该标记。`mark list` 列出 `name @(x,y,z)`，`mark remove <name>` 删除，`teleport <name>` / `tp <name>` 传送。营地始终有默认标记 `home`（位于营地出生点并保存高度，不可删除）。数字查询保留给自动记录的传送目标历史，最新在前（`#1` 为最近目标，保存含高度的完整三维坐标，最多 20 条，去重，持久化在 `SceneSnapshot.teleport_history`）；`tp 1` 传送到历史第 1 条，`tp history` 列出历史。标记随快照写入 `SceneSnapshot.markers`；不含历史的旧快照仍可加载。
   - 另外可以建造**传送阵**——作为所有用户都能看到的特殊建筑。个人标记与可建造传送阵是互不相干的两套机制，是否出现取决于游戏玩法/模式，在数据与可用性上没有耦合；上帝模式下没有这种限制。已实现为特殊建筑（`BuildingPlacement` 的 `stages.kind = "teleport_array"`，带名称，底座+立柱几何）：`array add [name]`、`array list`、`array remove <id>`、`array teleport <id|name>`（别名 `teleport array ...`）。传送阵存在共享世界建筑列表（`SceneSnapshot.buildings`），与个人 `SceneSnapshot.markers` 分开；上帝模式下放置/使用没有额外限制。
   - 游戏内传送使用角色原本的光圈：外观与颜色沿用角色原本的圈（当前为角色选择光圈颜色，半径 0.62m）。出场动画从脚下光圈开始；复制光圈从脚下向头顶上升，同时直接从原光圈拉出无顶盖的光幕；光圈用与角色原本光圈相同的屏幕恒定 1 像素线条网格和颜色绘制，光幕侧面是同半径、同光圈颜色的无顶无底半透明无光照面，底边贴在站立面上（站在地面时贴地形；站在树冠平台或建筑顶上时是脚底高度的平环，光幕不会从地面拉到树上）；不画竖棱，没有厚壁，也不另套一层；若目标地图块需要加载，圆筒停留在等待状态，透明度和亮度按呼吸节奏正弦渐变；地形就绪后圆筒先快速收细成一条竖线（用屏幕恒定 1 像素线条绘制，不是细圆柱面），细线再从两头向中间收缩成一点然后消失；入场反向：点从中间向两头长成细线，细线展开成完整圆筒，再下降淡出。时长：圆筒上升和下降各 0.3s，其它运动阶段各 0.1s，每个阶段末尾停顿 0.1s。收细成线过程中叠加逐渐增强的加色发光光晕（不改变主体线条颜色），线收成点过程中发光继续增强，停顿阶段保留发光线/亮点留下停顿痕迹；入场反向递减。
   - 入场动画完全反过来：细竖线 → 圆筒张开 → 光圈从头顶下降回脚下、圆筒随之缩短 → 脚下光圈消失。
   - 目标地图块未加载时，先通过流式 focus 加载目标 chunk（及一小圈邻居），Loading/Collapse 期间世界内容层也围绕目标点流式加载；传送动画本身就是读条过程，不另设进度条 UI。Loading 要等目标地形块，目标在高处（树冠平台、建筑顶）时还要等站立支撑加载完成；3 秒超时后落到实际支撑面（例如树被砍了）。就绪后移动玩家并播放入场动画。
   - 传送时被传送者静止（输入捕获 + 速度/位置锁定）。光幕侧面不可攻击：水平攻击被挡住，从上方开口向下的攻击仍可命中（`TeleportState::attack_blocked_from`）。
   - 场景加载（启动、擂台/亚空间加载）没有这个过程。上帝模式使用独立的从上方空投入场：上帝模式下的标记/传送阵传送跳过光圈动画，先等待目标地形，再把角色放到目标上方 18m 自由下落；`airdrop <x> <z>`（仅上帝模式）排队直接坐标空投。
   - 已实现：`mark|marker|markers`、`teleport|tp`、`array`、`airdrop`；标记持久化；`TeleportState` 的 Exit → Loading（流式 focus + 呼吸光幕）→ Collapse（快速收细成线，再两头向中间收缩成点）→ Arrive；Loading/Collapse 隐藏主角；传送特效不持久化；光圈/光幕与选择圈共用 `CHARACTER_RING_RGB` 和 `CHARACTER_RING_RADIUS`。选择光圈与传送底环/光幕都画在角色的站立面上：站在地面时逐点贴地形，站在平台或建筑顶上时是脚底高度的平环。实际位移走流命令 `Command::Teleport { feet, grounded }`，由移动算子处理（位置/feet_y 归算子所有，只写 ECS 镜像会在下一个固定 tick 被覆盖）。
3. **分阶段建筑用户数据**：
   - 建筑持久化保存用户在每个建造阶段的输入，不保存最终节点数据/几何 DAG；加载时按阶段输入重建网格和碰撞体。
   - 墙的阶段示例：
     1. 曲线：控制点位置与切线手柄（曲线的位置、角度/方向、长短大小都在曲线信息里）以及是否闭合。
     2. 框架：厚度、高度。
     3. 装饰：装饰输入列表（现在还没有装饰，先存空列表）。
     4. 进度：填了多少料（填充进度/比例）。
   - `StagedBuildingInputs` 包含 `kind`、`stage`、墙的 `curve`（`CurvePointInput` 点+手柄）与 `closed`、`thickness`、`height`、房屋的 `foundations`（`FoundationInput` 形状/中心/半尺寸/旋转/隔断）、`decorations`（装饰未做前为空占位）和 `fill_progress`。`BuildingPlacement`（木屋式流式建筑，`kind = "cabin"`、`stage = 3`、`fill_progress = 1.0`）和建造编辑器方案都持久化这套 schema。
   - 建造编辑器方案（`WallPlan` Curve/Frame/Volume/Filled、`HousePlan` Outline/Frame/Hollow/Hollowed）通过 `BuildPlan::staged_data` / `restore_staged` 导出/导入 `StagedBuildingInputs`；`BuildState::staged_plans()` 写入 `SceneSnapshot.staged_plans`，启动时恢复到 `BuildState`，随后既有 build 系统按阶段输入重建网格和碰撞体（已落地）。墙：阶段一曲线（点+手柄+闭合），阶段二厚度/高度，阶段三装饰（空占位），阶段四填充进度（Filled 置 1.0，之前阶段 0.0）。空草稿不保存。填充进度已存但暂未驱动部分几何，装饰也还没有实际建造。

## Consequences

- 默认角色渲染用 2.7k；1k 对比留在营地。27k 档位已删除。
- 标记传送复用 `StreamingFocus` 并等待 `StreamedTerrainChunk` 与高处目标的站立支撑（目标点的 `support_height`）；Loading/Collapse 期间内容流式中心在目标点；实际位移走流命令 `Command::Teleport`；传送特效是临时的，不持久化。
- 建筑记录成为逐阶段的用户输入记录；派生网格、部件和碰撞体加载时重建，不持久化。
