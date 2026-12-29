# 0017 —— 地形可见性：全地图区块可见、双面地形、雾距调整

> **语言：** [英文（主）](0017-terrain-visibility.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

ADR-0016 修好绕序后，用户仍报告地面一半三角形透明、远处山全透明。绕序现在正确且有测试，剩下两个机制在起作用：`ChunkVisibility` 默认 `radius_chunks = 2`、`max_distance = 128`（只有相机附近 5×5 区块可见，8×8 高度场地图的其余部分——也就是远山——被设为 `Visibility::Hidden`）；`DistanceFog` 64..160 又把剩下远处地形淡化成天空色。另外地形使用默认背面剔除，而高度场是单面薄片。

## 决定

1. **覆盖整张演示地图**：应用在 `setup_scene` 设 `ChunkVisibility { radius_chunks: 16, max_distance: 1024.0 }`，64 个高度场区块全部可见，远山不再消失成天空。
2. **应用关闭 GPU 遮挡剔除**：`.with_gpu_occlusion_culling(false)`——这张 64 区块地图不需要，也避免遮挡/预通道与离屏 `ViewportNode` 渲染目标的相互影响。
3. **双面地形**：高度场材质设 `cull_mode: None`；即使陡坡/边缘视角的三角形也不会因背面剔除变透明洞。绕序仍保持修复并有测试（`terrain_mesh_triangles_all_face_upward`）。
4. **雾距放宽**：`DistanceFog` / `LudifexRenderSettings` 默认改为 `80..320`（原 `64..160`），保留空气感但不会把远处山脊淡到和天空一样。
5. **测试**：除 `ludifex-world` heightmap 6 中已有的绕序测试外无新增纯测试；`nu scripts/gate.nu` 全绿（app 10、console 8、plugin 27、heightmap 6）。

## 后果

- 地形不再按区块距离剔除且双面可见，剩余的半三角形/远山透明问题消失，即使个别三角形绕序边界情况再次出现也不会露洞。
- 全地图可见适合 128×128 演示地图；更大的世界应结合流式 LOD 配置 `ChunkVisibility`。
- 雾起点更晚、终点更远；控制台 `fog <start> <end>` 仍可覆盖。
