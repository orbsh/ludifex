# 0034 — 传送标记、人物模型档位与分阶段建筑用户数据

状态：Accepted 2027-01-01（先记录需求；第一实施切片已落地：人物档位、标记传送动画与加载等待、分阶段建筑输入 schema；上帝模式空投与建造编辑器方案接入待做）

## Context

先记录三项玩法/数据需求：营地人物模型档位、带加载读条视觉的标记传送、按建造阶段保存的建筑用户输入数据。

## Decision

1. **人物模型档位（营地）**：
   - 默认可操作角色使用 2.7k 英雄模型（`wooden-mannequin/stylized-mannequin-rigged-light.glb`，`HeroLightMannequin`，2,674 三角形）。26.8k/27k 原版（`wooden-mannequin/stylized-mannequin-rigged.glb`，`MannequinGlb`）保留不删除，作为“原本”对比角色展示。
   - 增加 1k 档（`wooden-mannequin/stylized-mannequin-rigged-1k.glb`，`Hero1kMannequin`，目标约 1,000 三角形）作为第三个对比角色。
   - 人物放回营地：默认 2.7k 主角在营地出生点，27k 原版和 1k 对比在营地内附近（不在围栏外）；鹿/动物角色保持原样。（已实现：`Hero1kMannequin` + `stylized-mannequin-rigged-1k.glb` 1,002 三角形；主角默认 2.7k；27k 原版与 1k 对比生成在营地；擂台主角也改为 2.7k。）
2. **位置标记与传送**：
   - 控制台命令：`mark [name]` 记录玩家当前地面位置，`mark list` 列出，`mark remove <id>` 删除，`teleport <id|name>` / `tp <id|name>` 传送。标记随场景快照写入场景本地用户数据。
   - 游戏内传送出场动画：角色脚下出现光圈；复制一个光圈从脚下向上移动到头顶；生成围住角色的圆筒形光幕；圆筒变细直到成为一根竖线然后消失。
   - 入场动画完全反过来：竖线出现 → 圆筒在目的地张开 → 光圈从头顶下降回脚下 → 脚下光圈消失。
   - 目标地图块未加载时，先通过流式 focus 加载目标 chunk（及一小圈邻居）并等待地形就绪；传送动画本身就是读条过程（不另设进度条 UI）。地形就绪后移动玩家并播放入场动画。
   - 场景加载（启动、擂台/亚空间加载）没有这个过程。上帝模式另有从上方空投的入场方式（先记录，和标记传送分开实现，待做）。（已实现：`mark|marker|markers`、`teleport|tp`；标记持久化进 `SceneSnapshot.markers`；`TeleportState` 的 Exit → Loading（流式 focus/等待地形）→ Arrive，含脚下光圈、上移光圈、圆筒光幕网格；Loading 时隐藏主角；传送特效不持久化。）
3. **分阶段建筑用户数据**：
   - 建筑持久化保存用户在每个建造阶段的输入，不保存最终节点数据/几何 DAG；加载时按阶段输入重建网格和碰撞体。
   - 墙的阶段示例：
     1. 曲线：控制点位置与切线手柄（曲线的位置、角度/方向、长短大小都在曲线信息里）以及是否闭合。
     2. 框架：厚度、高度。
     3. 装饰：装饰输入列表（现在还没有装饰，先存空列表）。
     4. 进度：填了多少料（填充进度/比例）。
   - 当前流式木屋的简化参数（`BuildingPlacement`：位置/朝向/宽/深/高）暂时保留；`StagedBuildingInputs`（`CurvePointInput` 曲线/手柄 + 闭合、厚度/高度、`DecorationInput` 列表、`fill_progress`）已随 `BuildingPlacement` 持久化。`building add` 会填入闭合矩形曲线、厚度/高度并设填充进度 1.0；墙/房屋建造编辑器尚未接入提交方案，装饰暂为空占位列表，填充进度已保存但还没有用于几何重建。

## Consequences

- 默认角色渲染用 2.7k；27k 与 1k 留在营地做对比。
- 标记传送复用 `StreamingFocus` 并等待 `StreamedTerrainChunk`；传送特效是临时的，不持久化。
- 建筑记录成为逐阶段的用户输入记录；派生网格、部件和碰撞体加载时重建，不持久化。
