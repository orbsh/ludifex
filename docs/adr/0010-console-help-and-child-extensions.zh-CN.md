# 0010 —— 命令控制台、帮助浮层与 induction 形态子进程逻辑扩展

> **语言：** [英文（主）](0010-console-help-and-child-extensions.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

窗口应用此前只有窗口标题提示和直接按键，没有配置界面和控制台。只用鼠标键盘调试对象（选区块/树/节点、查看属性、改配置）不方便。扩展方面只有 Wasm 逻辑宿主；设计 wiki 已把逻辑扩展写成「命令总线上的 Wasm 或脚本」，而 skiff 的 induction child host 是本机既有常驻进程载具。

## 决定

1. **`?` 帮助浮层与配置标签页用 Bevy UI 画。** Bevy 0.20 UI 是 `Node` 树加 `BackgroundColor`、`BorderColor`、`BorderRadius`、`BoxShadow`、`Text`/`TextFont`/`TextColor` 以及 `bevy_ui_widgets` 的 `Button`（加 picking）。Bevy UI 0.20 没有 CSS `backdrop-filter`；浮层用半透明暗底 + 半透明面板（`Color::srgba`）。真正的面板背景模糊需要自定义 post-process 在浮层打开时采样 view texture，或把场景渲到纹理再由 `UiMaterial` 采样——留待后续。
   标签页：`Keys`、`Camera`、`Render`、`Sculpt`、`Extensions`；Keys 页画 QWERTY 键盘（每个键标功能，另有鼠标键帽；复用 skiff 的布局思路，不是它的 JS）。标签按钮、左右方向键和 Tab 切页；Esc/`?` 关闭。
2. **`:` 是命令控制台，也是配置/调试的命令接口。** `ludifex-bevy::console` 把文本行解析成对 `World`、`LudifexCamera`、`SculptTool`、`LudifexRenderSettings`、`LudifexConsole` 与 `LudifexInputCapture` 的操作：
   - 选择/调试：`select chunk <x> <z>`、`select tree <id>`、`select node <tree> <node>`、`select clear`、`inspect`、`journal [n]`、`dirty`；
   - 配置：`camera mode|eye`、`tool mode|radius|strength`、`sun`、`ambient`、`fog`、`ui help [tab]`、`ui tab`、`ui close`、`ext`；
   - 编辑：`sculpt <mode> <x> <z> <radius> <strength>` 走 `Command::SculptTerrain`（写 journal）。
   配置标签页按钮调用同一套命令，没有第二条修改路径。`LudifexInputCapture` 在 UI 占用键鼠时阻止玩家移动/雕刻输入；浮层/控制台打开时释放鼠标光标。`inspect` 输出选中对象信息；调试选择存在 `LudifexConsole.selected`。
3. **逻辑扩展载具：Wasm + induction 形态的常驻 stdio 子进程。** 除 `LogicHost`（wasmtime 内置沙箱，fuel 限额）外，`ludifex-logic::ProcessLogicHost` 启动声明过的可执行文件一次，做 `initialize`/`hello` 握手，每 tick 交换一条 JSON 行 `call`/`result`（`snapshot` 为十六进制字节，`commands` 为十六进制 postcard 信封）。子进程常驻（跨 tick 自持状态），失败/析构时杀死；它与 Wasm 在同一个 `Emit` 阶段跑；两者都只读快照、只发信封，由 `Apply` 走同一权限检查。这是 induction/skiff 形态收窄到 tick 交换的版本：暂未使用 tokio 的 `induction-host` crate，没有 fuel/超时预算，单次调用同步阻塞。`LudifexPlugin::with_process_logic` 安装它；应用可用 `LUDIFEX_CHILD_EXT=/path` 加载一个。
4. **补记已有讨论**：wiki「内容平台：逻辑扩展与区域规则」已有「逻辑扩展（Wasm 或脚本）」，但没有明确写 induction 常驻子进程载具；本次在 wiki 和本 ADR 里补成两种载具并列，不另立新概念。

## 后果

- 子进程卡住会阻塞 tick 直到 stdout 返回；超时/fuel 预算以及改用 `induction-host` 是后续工作。
- UI 文本用内置默认字体（`default_font`，ASCII FiraMono 子集）；UI 文案保持英文，避免缺字方块。
- 命令控制台测试在 `crates/ludifex-bevy/tests/console.rs`；子进程宿主测试在 `crates/ludifex-logic/tests/process.rs`；Bevy 链路测试在 `crates/ludifex-bevy/tests/plugin.rs`。
- 扩展载具划分（`wasm` / `induction child` / 内核扩展 / 内容包）记入设计 wiki。
