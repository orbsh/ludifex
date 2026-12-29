# 0012 —— RTS 鼠标点选与屏幕空间框选

> **语言：** [英文（主）](0012-rts-click-and-box-selection.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

ADR-0011 已落地角色模型、RPG/RTS 控制模式与选择状态，但选择只能通过控制台命令触发。RTS 控制需要可见自由指针下的点选和拖拽框选。

## 决定

1. **仅 RTS 启用的指针选择**（`LudifexSelectionPlugin`，`crates/ludifex-app/src/selection.rs`）。只在 `ControlMode::Rts` 且 `LudifexInputCapture` 为 false 时生效（帮助/控制台打开时由 UI 占用输入）。RPG 选择固定主角，左键仍是地形雕刻工具。
2. **点选**：`Camera::viewport_to_world` 生成鼠标射线；每个角色是躯干球（根位置 + `0.95 * Y`，半径 `0.78`）；`pick_character` 返回最近的前向命中。不带 Shift 点空地清空选择；Shift 点选做切换。
3. **框选**：左键按下记录 viewport 起点，拖动超过 6 像素阈值后画 UI 矩形（`SelectionBoxUi`，绝对定位 Node，半透明填充 + 边框，`GlobalZIndex(60)`），松开时用 `Camera::world_to_viewport` 投影所有角色躯干，屏幕点落在矩形内的被选中（Shift 为追加）。Bevy UI 坐标、`Window::cursor_position` 与相机 viewport 换算都用左上原点，因此同一个矩形同时用于投影筛选和绘制。
4. **模式默认值**：`mode rts` 现在设 `viewport_lock = false`、`view_lock = true`，拖框时相机保持稳定；两者仍可用 `camera viewport_lock|view_lock` 与 `camera lock yaw|pitch` 配置。
5. **输入路由**：RTS 下释放并显示鼠标指针（`sync_cursor`），`apply_sculpt_picking` 禁用左键地形雕刻（右键压低和控制台 `sculpt` 仍可用），选择变化写 `LudifexConsole.selected_characters` 并递增 revision，使选择圆盘与帮助面板头部刷新。

## 后果

- 点选/框选基于躯干球/屏幕投影，不是精确网格拾取；地形遮挡尚未做深度判定（先按可见角色处理；以后可补深度/遮挡测试）。
- 选择仍是每视口、控制台状态，不写世界（与 ADR-0010/0011 一致）。
- 测试：app `ray_pick_prefers_the_nearest_torso_and_misses_empty_space`；原有控制台/选择命令测试；gate 全绿。
