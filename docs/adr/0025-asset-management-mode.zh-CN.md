# ADR-0025 —— 资产管理主模式（仅上帝模式可用）与 amiibo 空投游标

状态：Accepted 2026-12-31

## 背景

存在两种不同的「财产」概念：RPG 背包是角色自己的财产（财产管理）；资产管理是针对整个游戏场景而言的能力，只能在上帝模式中使用。模型与扩展需要统一的库，而不是临时直接生成；放置需要可见的地面目标点，并避免资产相互重叠。

## 决策

1. 新增 `MainMode::God`（自由飞行编辑预设）与 `MainMode::Assets`（场景级资产管理主模式）。`Assets` 只能从 `God` 进入（`mode god` 再 `mode assets`）；`Esc` 仍回到默认模式。`LudifexModes::set_main` 强制执行该门槛。
2. 资产管理 UI（`asset_mode.rs`）：右侧半透明面板，标签页 Characters / Animals / Extensions。Characters 列出 Hero 26.8k、Hero 2.7k、Stag 27k、Stag 2.7k；Animals 列出全部 26 只 Low Poly 动物；Extensions 列出 Wasm 逻辑宿主、induction 子进程宿主（状态读取 `LUDIFEX_CHILD_EXT`）、内核扩展与内容包。
3. 类 Blender 三维游标：Assets 模式下左键点击地面，在射线与地形命中点放置亮色十字游标（初始在地图中心），用 XYZ 三轴和中心点可视化。点击目录条目即向该游标排队一次空投。
4. 类 amiibo 空投：资产装在蛋壳中，从游标上方 8 m 生成，受重力下落并旋转，落地时蛋壳碎成 12 块短暂散片；真实场景 GLB 在落点出现，带头顶名称与碰撞圆柱。蛋壳用来形象化「免疫坠落伤害」，没有箱子，也没有开箱步骤。通过选定的落点与碰撞体避免重叠。
5. 扩展在同一面板管理（目前是清单/状态展示，引擎侧的启停钩子可以后续补充）。

## 为什么不

- 给资产另设财产管理：背包物品属于角色，场景资产属于世界和上帝模式编辑。
- 直接在鼠标下方生成、不设游标：物体会互相重叠且没有明确的落点；持久地面游标对应 Blender 的 3D 游标，给出确定的放置目标。
- 加箱子/开箱流程：多一步且没有价值；蛋壳直接表达世界的免疫坠落规则。

## 后果

- `MainMode::ALL` 现在有 7 个条目；`mode god` / `mode assets`；测试覆盖上帝模式门槛与预设。
- `crates/ludifex-app/src/asset_mode.rs` 负责面板、三维游标、空投队列、下落蛋壳与碎裂散片。新增 `LUDIFEX_START_MODE` 供启动冒烟测试使用（例如 `LUDIFEX_START_MODE=assets` 直接进入资产管理模式）。
