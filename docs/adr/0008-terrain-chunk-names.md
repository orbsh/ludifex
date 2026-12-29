# 0008 — Terrain chunk names

> **Languages:** English (primary) · [中文](0008-terrain-chunk-names.zh-CN.md)

**Status:** Accepted (2026-12-28).
**Date:** 2026-12-28

## Context

ADR-0002 requires references to point to named things and leaves open how terrain chunks are named (PLAN Open items: anchors are stable asset ids across republish; terrain chunk naming still open). Terrain chunks are regular voxel columns identified internally by `ChunkId(u64)`, but references, offers and content scripts need a stable textual handle that does not depend on target-id allocation, world seed or save history. `CHUNK_SIZE = 16` and the chunk coordinate encoding (low 32 bits x, high 32 bits z, signed 32-bit grid coordinates) are already fixed in `ludifex-world::sampling`.

## Decision

1. **Canonical name:** `terrain/<x>/<z>` where `<x>` and `<z>` are signed decimal 32-bit chunk grid coordinates with no padding, no `+` sign and no leading zeros beyond `0` (negative coordinates carry `-`). Example: `terrain/2/0`, `terrain/-3/7`. The vertical coordinate is omitted because terrain chunks are columns (y = 0 plane).
2. **Mapping:** `terrain_chunk_name(chunk)` formats a `ChunkId` and `terrain_chunk_from_name(name)` parses one back, returning `None` for wrong prefixes, extra path segments or non-i32 coordinates. The encoding stays the fixed-width `ChunkId` (low 32 bits x, high 32 bits z as `i32`); names are the open-ended textual surface, never okm row keys (ADR-0003 stores fixed-width keys).
3. **Stability:** the name depends only on chunk coordinates. It survives world seeds, save/load, republish and entity respawns. `TargetKind::TerrainChunk` offers keep their `chunk: ChunkId`; a consumer resolves a name to a `ChunkId` and then to the offered target. Anchors remain the asset-side contract; terrain names do not replace anchor names.

## Consequences

- The Open items entry for terrain chunk naming is closed; future command APIs can resolve `terrain/<x>/<z>` into a terrain target without minting names per world.
- `ludifex-world` exports `terrain_chunk_name` and `terrain_chunk_from_name` with round-trip tests for positive, negative and edge coordinates.
