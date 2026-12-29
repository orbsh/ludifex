# 0014 —— 滚轮缩放、自由视口操作与紧凑准星 HUD

> **语言：** [英文（主）](0014-zoom-free-viewport-and-hud-polish.md) · 中文

**状态：** Accepted（2026-12-29）。第 2 条的自由视口平移相机已被 ADR-0015（可拖动/缩放/旋转视口框）取代；滚轮缩放、右键转视角、准星与紧凑 HUD 保留。
**日期：** 2026-12-29

## 背景

应用此前没有滚轮缩放；`viewport_lock` 解锁后也没有操作视口的手段（鼠标除 RTS 选择外仍被捕获）。锁定 HUD 是 176 px 的 top-center 组件，最内部是眼；现在设计把锁定视角视为瞄准/射击方向（枪口方向、小十字准星），并要求 HUD 更小、更不起眼地放到顶栏。

## 决定

1. **滚轮缩放**（`ludifex-bevy` 的 `apply_zoom` / `read_mouse_wheel`）：`MouseWheel` 的 line/pixel 滚动每次改 `LudifexCamera.view_distance` 0.9，夹在 `0..24`（0 = 第一人称）；向上滚放大。`view_lock` 禁止缩放（直接返回不改值）；UI 捕获时阻断输入。距离仍可用 `camera distance <d>` 配置。
2. **`viewport_lock = false` 时的自由视口操作**（`read_keyboard_mouse`、`drive_player`、UI `FreeViewportBorder`、`sync_cursor`）：
   - 视口解锁时（以及 RTS 下）释放并显示鼠标指针，不再只在 RTS 显示。
   - 除非 UI 捕获输入，显示一个内缩 `FREE_VIEWPORT_INSET`（10 px）的细边框。从边框带（`FREE_VIEWPORT_BORDER_BAND` 22 px，围绕框/窗口边缘）开始的左键拖拽平移逻辑焦点；中键可在任意处拖拽平移；平移量累计到 `PlayerInput.pan_delta`，由 `drive_player` 沿相机 right/forward 以 `0.02 * max(view_distance, 1)` 应用。
   - 右键拖拽旋转自由视图（解锁视口下只有按住右键时鼠标位移计入视角）；`view_lock` 仍钉住 yaw/pitch，所以旋转需要先解锁视角锁定。`view_lock` 为 false 时滚轮缩放可用。
   - RTS 选择忽略从边框带开始的左键；解锁视口与 RTS 下禁用鼠标键地形雕刻/体素拾取（控制台 `sculpt` 仍可改地形）；锁定视口保留左键/右键雕刻笔刷。
3. **角色跟随转动与准星瞄准**（`sync_character_rig`）：主角根节点 yaw 跟随逻辑焦点 yaw（相机视角转动），所以锁视角转动时角色跟着转向；锁定视口下相机前向即角色朝向/枪口方向，HUD 最内部图形由眼改小十字准星（四段短臂、中间留空 + 中心点）。
4. **紧凑 HUD**（`lock_hud.rs`）：显示尺寸 58 px（约 176 px 的三分之一），`top: 4px`，128×128 贴图仍按 256 逻辑单位 SDF 渲染，象牙白填充 + 轻微深色晕，72% 不透明度。各层保留可见间距：准星范围 20，方形半宽 42（线宽 5.6），圆半径 64（线宽 5.6），翅膀内端 78、外端三行 116 / 105 / 94（上长下短倒梯形，外端斜切，每侧只画三条横线）。每层仍只在对应锁定/飞行状态激活时显示。
5. **测试**：bevy console 9（`wheel_zoom_respects_view_lock_and_clamps_distance`、`free_viewport_border_zone_matches_window_edges_not_centre` 及锁定规则测试），plugin 28（`free_viewport_pan_moves_the_focus_along_camera_plane`），app 7（准星 SDF/生成/图层测试、自由视口边框可见性）；gate 全绿。

## 后果

- 自由视口的平移/旋转/缩放是相机/焦点操作，不是可移动的屏上渲染矩形；边框是视图周围的抓取提示。真正可变换（缩放/旋转渲染矩形）的 render-target 视口留作后续独立功能。
- 滚轮缩放改的是第三人称距离而不是 FOV；距离 0 即第一人称。
- 本环境未做实时窗口手势验证（边框拖拽、鼠标捕获切换、小尺寸 HUD 可读性）；纯几何/规则测试和应用系统测试覆盖逻辑。
