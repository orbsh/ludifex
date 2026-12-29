# 0015 —— 可拖动、可缩放、可旋转的离屏渲染视口框

> **语言：** [英文（主）](0015-viewport-frame.md) · 中文

**状态：** Accepted（2026-12-29）。取代 ADR-0014 中“自由视口平移相机”的部分。
**日期：** 2026-12-29

## 背景

ADR-0014 把解锁视口的拖拽映射成了相机/焦点平移。实际想要的交互不是这个：视口本身就是屏上的一个矩形框，可以拖动、缩放、旋转（不是平移相机）；3D 画面要渲染在这个被变换的矩形里面。

## 决定

1. **离屏场景相机 + UI 视口节点**：3D `Camera3d` 改为渲染到 `Image` 渲染目标（`Image::new_target_texture`、`RenderTarget::Image`，相机 order `-1`）而不是窗口；新增 `Camera2d` UI 相机（`IsDefaultUiCamera`，order `1`，深色清屏）合成整个窗口；`ViewportNode::new(scene_camera)` 把场景贴图画在一个 UI 矩形里，渲染目标大小由 Bevy 的 `update_viewport_render_target_size` 自动跟随节点尺寸。
2. **`ViewportFrame` 资源**（`crates/ludifex-app/src/viewport_frame.rs`）：逻辑屏幕矩形 `{ center, size, rotation }`（顺时针弧度，与 `UiTransform::rotation` 一致）。视口节点每帧更新 `Node` 的 left/top/width/height 与 `UiTransform` 旋转；四个角手柄节点（11 px，蓝色）和一个顶部旋转柄（13 px，琥珀色）按旋转后的框空间定位，`GlobalZIndex(25)`；边框画在视口节点本身上。
3. **锁定 / 解锁**：`viewport_lock` 为 true 时框固定为整个窗口、rotation 0、边框和手柄隐藏，鼠标保持捕获；解锁时缩成居中的 80% 矩形（这样边框可见可抓）并释放/显示鼠标；重新锁定回到全屏。UI 捕获输入（帮助/控制台打开）时隐藏手柄和边框。
4. **直接操纵**（`frame_hit` + `drag_viewport_frame`）：
   - 左键拖边框带（随框旋转的边缘周围 `BORDER_HIT = 12` px）移动整个框（`center += 光标位移`），限制在窗口内；
   - 左键拖任意角（`CORNER_HIT = 16` px）绕中心等比缩放（最小 240×160，最大 4 倍于起始尺寸）；
   - 左键拖顶部旋柄（`ROTATE_HANDLE_OFFSET = 24` px，命中 15 px）绕中心旋转。
   拖框不执行任何相机/焦点平移。
5. **输入与选择映射**：`screen_to_viewport_uv` 把鼠标坐标逆旋转进框空间；`ray_from_screen` 通过 `Camera::ndc_to_world` 生成场景相机射线；`world_to_frame_screen` 把世界点经 `world_to_ndc` 投影后按旋转框变换到窗口坐标。RTS 点选和框选（`selection.rs`）用这些函数，跳过边框/手柄及框外点击；选择矩形仍是普通窗口空间 UI 框。滚轮缩放（`view_lock` 时禁止）与右键拖拽相机转视角（仅 `view_lock` 关闭时）保留；解锁视口仍禁用鼠标地形雕刻/体素拾取（控制台 `sculpt` 可用）。
6. **测试**：app 8（`frame_hit_classifies_border_corners_knob_and_interior`、`rotated_frame_maps_cursor_and_handle_consistently` 及原有 HUD/rig/pick 测试）；bevy console 8（缩放/锁定规则；移除边框平移测试），plugin 27（移除平移测试）；gate 全绿。

## 后果

- 3D 画面真正显示在可移动/缩放/旋转的矩形框里；框外窗口区域是 UI 相机的深色清屏色。
- `ViewportNode` 通过 UI 变换渲染相机贴图；相机拾取射线和角色投影都经过 `ViewportFrame` 映射，不再直接使用窗口坐标。
- 测试环境无显示器，旋转后的 `ViewportNode` 实际窗口渲染、鼠标捕获切换和手柄拖拽手感未截图验证；纯框几何/坐标映射测试和应用单元测试覆盖数学与状态切换。
