# ludifex

> **语言：** [English](README.md)（主文档） · [中文](README.zh-CN.md)

分层、可扩展的沙盒引擎：底子是增强版 Minecraft 式方块沙盒，上面叠加可插拔的玩法模块——格斗、军营、建造、魔法、重型火力、载具——组合成不同的游戏；领域选定其范围内启用的模块与规则。编辑器是游戏的一部分。这些文档里的 `world tree` 只指模型的数据结构（森林里物品树旁边的那棵世界树），不是产品。

**卖点——双重奏（甘道夫）模式。** 一个角色用两条输入通道战斗：代入模式挥剑，切旁观模式放地面指定类法术，再切回代入模式继续连招。旁观模式没有精细控制，所以施法必须塞进挥剑的收招窗口——施法慢了，挥剑后角色就处于呆滞状态。传送让节奏更锋利：动作尚未结束时切旁观再传送没有前摇，到达后切回代入会取消后摇动画、立刻进入可攻击状态——操作足够快时，刀从远处落下的一刻角色就出现在对手面前（ADR-0040、ADR-0041）。

**状态：pre-alpha。Phase 0a、0、1、2、2.5、3、4、5、6、7、8 已落地（`ludifex-ext`、`ludifex-op`、`ludifex-kernel`、`ludifex-eval`、`ludifex-store`、`ludifex-world`、`ludifex-bevy`、`ludifex-blender`）；Phase 9a–9f、Phase 10（性能路线，ADR-0007）、Phase 11（区块内容与流式渲染）、Phase 12（垂直切片）、Phase 13（地形生成）、Phase 14（键鼠输入与体素拾取）与 Phase 15（窗口应用）与 Phase 16（网格高度场地形、雕刻工具、默认漫游视角与演示地图）、Phase 17–24（含程序化低多边体植被与视口框）与 Phase 25（地形可见性）、Phase 26（CC0 绑定木质人偶主角）、Phase 27（算法生成的对称低多边体人形同伴）、Phase 28（算法生成木质人偶对比模型）、Phase 29（数据驱动生物规格生成器：人偶 + 鹿）与 Phase 30（普通人形并入生物规格 + 可配置三角形预算）已落地。运行 `cargo run -p ludifex-app -- 2026`：WASD 行走、鼠标转视角、F 切视角锁定、Alt+F 切视口锁定、Ctrl+F 切角色锁定、Ctrl+Shift+F 切飞行/地面（上帝模式全部可切；游戏模式飞行按单位能力判定，RTS 不允许切角色锁定）；滚轮缩放（锁视角时禁用）；解锁视口变成可移动/缩放/旋转的矩形框（拖边框移动、角手柄缩放、顶部旋柄旋转；锁视角关闭时右键拖拽仍可转相机）；1–4 选雕刻笔刷、锁定视口下左键雕刻 / 右键压低、`?` 打开键盘帮助/配置浮层、`:` 打开命令控制台（`help` 列出命令；`mode rpg|rts|god`、`select character <id>...`、`select all`、`select chunk <x> <z>` + `inspect`、`camera character_lock on|off`、`camera viewport_lock on|off`、`camera view_lock on|off`、`camera distance <d>`）；RTS 模式下鼠标左键点选角色、按住拖动框选（Shift 追加/切换），Esc 关闭/释放鼠标；`LUDIFEX_CHILD_EXT=/path` 装入 induction 形态常驻 stdio 逻辑扩展。** 实施顺序见 [docs/PLAN.md](docs/PLAN.zh-CN.md)；裁决见 [docs/adr/](docs/adr/README.zh-CN.md)。

## 形态

核心机制是参考驱动的增量建模：玩家视角下每个建模动词都必须点名场景里已存在的目标，参数取自该目标，并且只做追加。没有参考的世界树叶子不存在。物品树（工坊、库存）是同一种 schema 的独立树；摆放是世界树上的一个实例节点，指向一棵物品树。因此「无物生于虚空」是一张覆盖四种根起源的权限表，不是几何公理。

```text
world tree ── instance node ── item tree (workshop / author / import)
   │
   └─ nodes: reference(s) + op + params + decoration children  (a DAG)
```

几何通过引擎自己的 op IR 求值；内核（B-rep、网格、SDF）是 trait 后面的后端。内核 op 集合保留扫掠族、shell/offset、布尔、截面和测量；没有倒圆或倒角。求值按（子树哈希 × 内核版本）缓存；追加叶子是 O(1)，编辑旧节点使祖先失效。表现同样可插拔：渲染风格是表现模块，同一场景内的实体可以使用不同风格。

## 布局

- `crates/ludifex-ext` — 模块扩展契约：清单、选择解析、内核 schedule 集合、命令发件箱与快照句柄
- `crates/ludifex-op` — op IR、算子 DAG、子树哈希、锚点
- `crates/ludifex-kernel` — 几何后端 trait 与适配器、boolmesh mesh authoring 后端
- `crates/ludifex-eval` — 求值器、缓存、失效
- `crates/ludifex-store` — okm 里的森林
- `crates/ludifex-world` — 树、根起源、权限、参考、区块差量
- `crates/ludifex-bevy` — Bevy 插件：组件、异步求值、网格与 collider 切换
- `crates/ludifex-app` — 窗口应用：地形飞行相机、挖/放工具、鼠标锁定
- `crates/ludifex-blender` — 带锚点的 glTF 导入、发布迁移
- `crates/ludifex-logic` — Wasm 逻辑扩展宿主：快照入、批量命令信封出、fuel 预算

## 文档

每份文档都有英文主文档和一份同目录的 `.zh-CN.md` 中文孪生。

| 文档 | 内容 |
|---|---|
| [docs/PLAN.zh-CN.md](docs/PLAN.zh-CN.md) | 阶段 P0–P9，每个阶段的实施顺序与 gate |
| [docs/adr/0001](docs/adr/0001-engine-layers-and-the-extension-boundary.zh-CN.md) | 内核四层与三类扩展 |
| [docs/adr/0002](docs/adr/0002-reference-driven-incremental-modeling.zh-CN.md) | 参考、affordance、两级参数化、锚点 |
| [docs/adr/0003](docs/adr/0003-operator-forest-and-four-roots.zh-CN.md) | 世界树、物品树、摆放边、四种根起源、蓝图 |
| [docs/adr/0004](docs/adr/0004-evaluation-cache-retention.zh-CN.md) | cache key、失效、检查点与展平、运行时与作者的保留策略 |
| [docs/adr/0005](docs/adr/0005-kernel-op-set-and-backend-seam.zh-CN.md) | op 集合、为何不要倒圆、后端 trait、工具状态 |
| [docs/adr/0006](docs/adr/0006-module-extension-architecture-on-bevy.zh-CN.md) | 模块清单、选择解析、内核 schedule 集合、一个世界一个 app 与领域选择的模块 |
| [docs/adr/0007](docs/adr/0007-performance-route-chunks-and-procedural-geometry.zh-CN.md) | 性能路线：区块可见性、贪心网格合并、LOD/HLOD、网格共享、简单 collider |

设计讨论在 wiki：`game-design-logic.md`，小节「分层可扩展引擎：参考驱动的增量建模」（中文）。
