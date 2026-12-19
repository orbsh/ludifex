# 0006 — 基于 Bevy 的模块扩展架构

> **语言：** [English](0006-module-extension-architecture-on-bevy.md)（主文档） · [中文](0006-module-extension-architecture-on-bevy.zh-CN.md)

**状态：** Accepted（2026-12-19）——已落地（`crates/ludifex-ext`，10 个测试）。
**日期：** 2026-12-19

## 上下文

ADR-0001 定了内核分层，也把扩展分成三类（内容、逻辑、内核）；它说玩法模块是内容与逻辑的打包，玩家对战选定本场的模块集。它没有说模块怎么加载、选择怎么校验、模块的 system 怎么与内核 tick 衔接。运行时框架是 Bevy：事件循环、ECS 存储、schedule 和插件构建钩子都来自它。

单靠 Bevy 的 `Plugin` trait 撑不起这道边界。

- `Plugin` 不携带身份、版本和依赖表；`add_plugins` 按壳层源码里的调用顺序安装。对战点名一个模块集，所以集合必须在任何东西运行之前被校验、排序；缺模块要明确失败，而不是装配出一个半成品 app。
- Bevy 的插件在 app 构建完成后无法移除。一个能在对局中途改变的模块集需要第二套机制；把它当作运行时可开关是在和框架较劲。
- 插件代码能摸到整个 `World`；ADR-0001 只允许一条修改路径，即命令总线。因此安装钩子交给模块的是命令发件箱和只读快照，不是世界状态。
- 内核与不同模块的规则 system 共用 `FixedUpdate` schedule；没有具名集合时，「发命令」「应用」「发布」三者之间的顺序只是巧合。

## 决策

1. **一场对战一个 `App`，由一次选定的模块集装配。** 先装内核插件，再按解析顺序装选中的模块。换模块集就构建新 `App`；模块集不在运行中的 app 内切换。内容包仍是数据，可以不重建 app 而重载。
2. **模块是一份清单加一个构建钩子（`ludifex_ext::Module`）。** `manifest()` 返回 `ModuleManifest { id, version, requires }`；`build(&self, app: &mut App)` 配置 app。运行时通过名为 `ludifex-module:<id>` 的 Bevy 插件包装器安装它，Bevy 的插件注册表仍是唯一的安装路径。`requires` 只点名其他模块，从不说内核 crate。
3. **选择是一个集合，安装顺序是被推导出来的，不是写出来的。** `ModuleRegistry::resolve(ModuleSet)` 先对 `requires` 求闭包，再按依赖在前、同层字典序（Kahn）排序。同一个集合无论怎么写，都装配出同一个 app。选中的模块未注册、依赖未注册、依赖成环，都在安装任何插件之前被拒绝；`apply` 出错时不碰 app。注册重复 id 被拒绝，不静默覆盖。
4. **内核拥有 tick 链，模块只把 system 放进它的集合。** `configure_kernel_schedule` 在 `FixedUpdate` 中把 `LudifexSet::Emit → Apply → Publish` 串成链。模块在 `Emit` 中读上一次发布的快照，把命令发进 `CommandOut<C>`。只有内核的 `Apply` system 排空 `CommandOut`（权限检查、世界修改）；只有它的 `Publish` system 替换 `Snapshot<S>`。模块与表现层在 `Update` 或下一 tick 的 `Emit` 中读 `Snapshot<S>`，从不持有世界状态。
5. **模块只通过内核表面交互：命令、快照、内容数据。** 模块可以添加自己的 component、resource、event 和 system；不得点名另一个模块的 Rust 类型，不得直接修改世界状态。模块之间的耦合是数据（反应表、场与标签查询）或命令，不是模块 crate 之间的编译期依赖边。模块的正确性不依赖安装顺序；顺序来自 `requires` 与集合。
6. **三类扩展对应三种机制（ADR-0001）：**
   - 内核扩展（几何 op、物理原语、渲染器）：编译期 trait 缝加能力声明，不是模块。
   - 玩法模块：`Module`（清单加构建），编译期链接、运行时选择；可以打包内容包。
   - 逻辑扩展（Wasm 或脚本，P9）：日后寄宿在模块之内，只看得到 `CommandOut` 与 `Snapshot`，没有新的插件路径。
   内容包是带 schema 约束的数据，由模块或内核加载，不是插件。表现风格走同一条模块路径；把风格绑到实体上属于表现层的工作，不改变这份契约。
7. **固定 Bevy 0.20.1（`default-features = false`，启用 `std`），rust-version 1.97。** avian3d 0.8.0 声明 `bevy ^0.20`；扩展契约基于这一对编译，所以现在就记下来。

## 为什么不

- **只把原始 `Plugin` 当抽象。** 没有 id、没有依赖检查、没有选择；注册表里缺一个模块，它要么从对战里悄悄消失，要么在某个 system 深处才炸。
- **在一个 app 里运行时启用插件。** Bevy 的 app 已经构建完成；「禁用」要么留下一堆 system，要么还是得换一个 app。直接构建新 app。
- **为了快让模块直接写 `World`。** 两条修改路径会破坏重放、命令日志和多人权限边界（ADR-0001）。
- **模块只是无类型的数据包。** 内容 schema 表达不了规则；玩法逻辑需要 system。脚本宿主属于逻辑扩展，推到 P9。
- **按 `add_plugins` 调用顺序安装。** 顺序变成壳层源码行序；同一个模块集在两个二进制里装配结果不同。

## 后果

- 壳层（游戏二进制、编辑器、测试）装配 app 的方式是：注册模块、解析 `ModuleSet`、应用；无头测试 app 就是装了内核桩和所选模块的 `App`。
- 模块 id、版本和依赖是可见的诊断信息（`ludifex-module:<id>`）。
- 不一致在装配期就暴露：未注册模块、缺依赖、依赖成环都是带两边名字的错误值，不存在装了一半的 app。
- `CommandOut<C>` 与 `Snapshot<S>` 作为泛型 resource 住在扩展 crate；内核用自己的具体命令类型和快照类型实例化它们。
- 推后：内容包加载与 schema 校验、热重载、Wasm 逻辑宿主、按实体的表现风格绑定、多人写域权限（P9）。
