# ADR 索引

> **语言：** [English](README.md)（主文档） · [中文](README.zh-CN.md)

每份文档一条裁决。格式：上下文、决策、为什么不、后果。每份文档都有英文主文档和一份 `.zh-CN.md` 中文孪生；设计讨论留在 wiki。

| # | 主题 | 状态 |
|---|---|---|
| [0001](0001-engine-layers-and-the-extension-boundary.zh-CN.md) | 引擎分层与扩展边界 | Accepted 2026-12-16 |
| [0002](0002-reference-driven-incremental-modeling.zh-CN.md) | 参考驱动的增量建模 | Accepted 2026-12-16 |
| [0003](0003-operator-forest-and-four-roots.zh-CN.md) | 算子森林、物品树与四种根起源 | Accepted 2026-12-16 |
| [0004](0004-evaluation-cache-retention.zh-CN.md) | 求值、缓存、失效与保留 | Accepted 2026-12-16 |
| [0005](0005-kernel-op-set-and-backend-seam.zh-CN.md) | 内核 op 集合与几何后端缝 | Accepted 2026-12-16（2026-12-28 修订） |
| [0006](0006-module-extension-architecture-on-bevy.zh-CN.md) | 基于 Bevy 的模块扩展架构 | Accepted 2026-12-19（2026-12-21 修订） |
| [0030](0030-melee-lock.zh-CN.md) | 近战锁定与斗气轨道决斗 | Accepted 2026-12-31（2027-01-01 落地；2027-01-02 修订视野基准） |
| [0031](0031-tree-defense-modes.zh-CN.md) | 树的防御形态：默认全向树与单向防御树 | Accepted 2026-12-31（2027-01-01 落地） |
| [0032](0032-action-system.zh-CN.md) | 动作系统：状态派生的飞踢、滚轮转向与腿部碰撞 | Accepted 2027-01-01（第一切片已落地） |
| [0033](0033-arena-scene-and-streaming.zh-CN.md) | 调试擂台、异步分层流式、用户建筑、2km 六边形地图、LOD 切换、迷雾/狙击与场景存储 | Accepted 2027-01-01（流式/地图/建筑落地；无限地图与日志/体素持久化待做） |
| [0034](0034-teleport-markers-and-staged-data.zh-CN.md) | 传送标记、人物模型档位与分阶段建筑用户数据 | Accepted 2027-01-01（人物档位、标记/传送阵传送、分阶段方案、上帝空投已落地） |
| [0035](0035-combat-teleport-momentum-and-beacon.zh-CN.md) | 战斗传送：动量继承的信标传送与表现 | Accepted 2027-01-01（设计裁决，尚未实现） |
| [0036](0036-combat-attributes-qi-and-element-magic.zh-CN.md) | 战斗属性、斗气与元素魔法 | Accepted 2027-01-02（设计裁决，尚未实现） |
| [0037](0037-canopy-cushion-and-rebound.zh-CN.md) | 树冠缓冲与反弹 | Accepted 2027-01-02（设计裁决，尚未实现） |
| [0038](0038-arpg-moba-modes-aiming-and-teleport.zh-CN.md) | ARPG/MOBA 玩法模式、逐法术瞄准交互与战斗传送 | Accepted 2027-01-02（模式/相机/点击移动/建造已落地；瞄准模式与战斗传送待实现） |
| [0039](0039-gameplay-stream-processing.zh-CN.md) | 玩法流处理：keyed 事件、算子与 tick 窗口 | Accepted 2027-01-02（设计裁决；已落地：运行时核心、输入/指针归一化、滚轮、格斗动作试点、词汇表 + StreamBridge、移动算子） |
| [0040](0040-mode-state-machine-and-input-classification.zh-CN.md) | 统一模式状态机与模式作为输入分类（双重奏） | Accepted 2027-01-03（已落地） |
| [0041](0041-teleport-modes-spatial-potential-and-combat-tempo.zh-CN.md) | 传送瞄准模式、空间势能与战斗节奏（信标模式停用） | Accepted 2027-01-03（设计裁决，尚未实现） |
| [0042](0042-combat-hit-detection-source-observations-and-stream-judgement.zh-CN.md) | 攻击命中判定：ECS 传感器观测接触，流算子做判定 | Accepted 2027-01-03（设计裁决，尚未实现） |
| [0017](0017-terrain-visibility.zh-CN.md) | 地形可见性与三角形铺满：全地图可见、同对角线三角、雾距 | Accepted 2026-12-29 |
| [0018](0018-wooden-mannequin-glb.zh-CN.md) | 采用 CC0 绑定 glTF 木质人偶作为角色模型 | Accepted 2026-12-29 |
| [0019](0019-procedural-humanoid.zh-CN.md) | 算法生成的对称低多边体普通人物 | Accepted 2026-12-29 |
| [0020](0020-procedural-wooden-mannequin.zh-CN.md) | 算法生成木质人偶与模型来源调研 | Accepted 2026-12-29 |
| [0021](0021-creature-spec-generator.zh-CN.md) | 数据驱动的生物规格生成器（人偶与动物共用） | Accepted 2026-12-29 |
| [0022](0022-humanoid-spec-budget.zh-CN.md) | 普通人形并入生物规格生成器并支持三角形预算 | Accepted 2026-12-29 |
| [0023](0023-parametric-generator-modeling.zh-CN.md) | 参数化生成器建模与分阶段结构化输入 | Accepted 2026-12-30 |
| [0024](0024-operation-modes.zh-CN.md) | 模态操作模式与虚拟键盘 HUD | Accepted 2026-12-30 |
| [0025](0025-asset-management-mode.zh-CN.md) | 资产管理主模式（仅上帝模式）与 amiibo 空投游标 | Accepted 2026-12-31 |
| [0026](0026-canopy-platforms.zh-CN.md) | 树冠作为可互动木板平台 | Accepted 2026-12-31 |
| [0027](0027-tree-design.zh-CN.md) | 树的设计：树冠层、树叶层与分层楼板 | Accepted 2026-12-31 |
| [0028](0028-dynamic-build-kinds.zh-CN.md) | 动态建造种类：trait + 注册表与阶段枚举计划 | Accepted 2026-12-31 |
| [0029](0029-tall-grass-and-tree-felling.zh-CN.md) | 高大藏人草丛与树木砍伐销毁 | Accepted 2026-12-31 |
| [0016](0016-terrain-normals-and-lowpoly-models.zh-CN.md) | 地形绕序修复与程序化低多边体模型 | Accepted 2026-12-29 |
| [0015](0015-viewport-frame.zh-CN.md) | 可拖动、可缩放、可旋转的离屏渲染视口框 | Accepted 2026-12-29 |
| [0014](0014-zoom-free-viewport-and-hud-polish.zh-CN.md) | 滚轮缩放、自由视口操作与紧凑准星 HUD | Accepted 2026-12-29 |
| [0013](0013-lock-hotkeys-and-hud.zh-CN.md) | 统一 F 键锁定热键、上帝/游戏模式规则与锁定 HUD | Accepted 2026-12-29 |
| [0012](0012-rts-click-and-box-selection.zh-CN.md) | RTS 鼠标点选与框选 | Accepted 2026-12-29 |
| [0011](0011-protagonist-and-camera-locks.zh-CN.md) | 主角模型、RPG/RTS 控制模式与可配置相机锁定 | Accepted 2026-12-29 |
| [0010](0010-console-help-and-child-extensions.zh-CN.md) | 命令控制台、帮助浮层与 induction 形态子进程逻辑扩展 | Accepted 2026-12-29 |
| [0009](0009-mesh-terrain-sculpt-and-roaming-camera.zh-CN.md) | 网格高度场地形、对象限定工具集与默认漫游视角 | Accepted 2026-12-28（2026-12-30 修订） |
| [0008](0008-terrain-chunk-names.zh-CN.md) | 地形区块名称 | Accepted 2026-12-28 |
| [0007](0007-performance-route-chunks-and-procedural-geometry.zh-CN.md) | 区块与程序化几何的性能路线 | Accepted 2026-12-28（Phase 10 已落地） |
