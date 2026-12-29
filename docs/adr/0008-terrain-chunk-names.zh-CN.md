# 0008 —— 地形区块名称

> **语言：** [英文（主）](0008-terrain-chunk-names.md) · 中文

**状态：** Accepted（2026-12-28）。
**日期：** 2026-12-28

## 背景

ADR-0002 要求引用指向有名字的东西，并留下「地形区块如何命名」未决（PLAN Open items：anchor 是重发布间稳定的资产 id；地形区块命名仍未定）。地形区块是规则体素柱，内部用 `ChunkId(u64)` 标识，但引用、offer 和内容脚本需要一个稳定的文本句柄，不依赖 target id 分配、世界种子或存档历史。`CHUNK_SIZE = 16` 及区块坐标编码（低 32 位 x、高 32 位 z，有符号 32 位网格坐标）已在 `ludifex-world::sampling` 固定。

## 决定

1. **规范名称：** `terrain/<x>/<z>`，`<x>`、`<z>` 是十进制有符号 32 位区块网格坐标，不补零、不带 `+` 号、除 `0` 外无前导零（负数带 `-`）。例：`terrain/2/0`、`terrain/-3/7`。省略纵向坐标因为地形区块是柱（y = 0 平面）。
2. **映射：** `terrain_chunk_name(chunk)` 格式化 `ChunkId`，`terrain_chunk_from_name(name)` 解析回去；错误前缀、多余路径段或非 i32 坐标返回 `None`。编码仍为定宽 `ChunkId`（低 32 位 x、高 32 位 z 转 `i32`）；名称是开放文本表面，绝不作 okm 行键（ADR-0003 规定定宽键）。
3. **稳定性：** 名称只取决于区块坐标，跨世界种子、读档、重发布和实体重生都不变。`TargetKind::TerrainChunk` offer 继续带 `chunk: ChunkId`；消费方把名称解析为 `ChunkId` 再找到对应 offer。anchor 仍是资产侧契约，地形名称不替代 anchor 名称。

## 后果

- Open items 里的地形区块命名项关闭；后续命令 API 可把 `terrain/<x>/<z>` 解析为地形目标，不必按世界生成名字。
- `ludifex-world` 导出 `terrain_chunk_name` 与 `terrain_chunk_from_name`，并有正数、负数和边界坐标的往返测试。
