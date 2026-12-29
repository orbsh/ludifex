# 0017 —— 地形可见性与三角形铺满：全图区块可见、同对角线三角、雾距

> **语言：** [英文（主）](0017-terrain-visibility.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

ADR-0016 修好绕序后，地面仍是规则的一半三角形镂空、远处山全透明。根因是两个独立缺陷。

1. **两个三角形不在同一条对角线**：每个格子的三角形是 `[p0, p2, p1]`（对角线 `p0–p2`）和 `[p1, p3, p2]`（对角线 `p1–p3`）。两个三角形用了不同的对角线，于是一块象限重叠、另一块象限无人覆盖——每格留下 25% 的天空色缺口，整张地图重复（河水四边形同样是这个错）。绕序测试只查了法线方向，没有查格子覆盖。
2. **区块可见性与雾的默认值**：`ChunkVisibility` 默认 `radius_chunks = 2` / `max_distance = 128`（只有相机附近 5×5 区块可见，8×8 高度场地图的其余部分——远山——被设为 `Visibility::Hidden`）；`DistanceFog` 64..160 又把远处地形淡成天空色。应用还开着 GPU 遮挡剔除，但这里只有 64 个区块且用了离屏 `ViewportNode` 渲染目标。

## 决定

1. **每格只沿一条对角线铺满**：地形输出 `[p0, p2, p1]` 与 `[p0, p3, p2]`（共享对角线 `p0–p2`）；水输出 `[base, base + 2, base + 1]` 与 `[base, base + 3, base + 2]`。两个三角形都朝 +Y（由 `terrain_mesh_triangles_all_face_upward` 保证）。
2. **覆盖回归测试**：`terrain_and_water_triangle_pairs_tile_each_cell` 断言每对三角形共享边的两端在 X 和 Z 上都不同（是对角线而不是格子边），并覆盖四个不同角点。
3. **覆盖整张演示地图**：应用在 `setup_scene` 设 `ChunkVisibility { radius_chunks: 16, max_distance: 1024.0 }`，64 个高度场区块全部可见。
4. **应用关闭 GPU 遮挡剔除**：`.with_gpu_occlusion_culling(false)`——64 个区块不需要，也避免遮挡/预通道与离屏 `ViewportNode` 相互影响。
5. **双面地形兜底**：高度场材质设 `cull_mode: None` 与 `double_sided: true`；即使陡坡/边缘视角的三角形也不会被背面剔除成洞。
6. **雾距放宽**：`DistanceFog` / `LudifexRenderSettings` 默认改为 `80..320`（原 `64..160`）。
7. **测试**：`nu scripts/gate.nu` 全绿（heightmap 7、app 10、console 8、plugin 27）。

## 后果

- 每格恰好覆盖一次；地面和山的半三角形天空洞消失，已在运行中的实际画面上验证。
- 全地图可见适合 128×128 演示地图；更大的世界应结合流式 LOD 配置 `ChunkVisibility`。
- 雾起点更晚、终点更远；控制台 `fog <start> <end>` 仍可覆盖。
