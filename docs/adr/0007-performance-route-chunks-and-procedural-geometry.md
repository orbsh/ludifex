# 0007 — Performance route for chunks and procedural geometry

> **Languages:** English (primary) · [中文](0007-performance-route-chunks-and-procedural-geometry.zh-CN.md)

**Status:** Accepted (2026-12-28) — route only; implementation is tracked as Phase 10 in [PLAN.md](../PLAN.md).
**Date:** 2026-12-28

## Context

ludifex renders two different kinds of geometry: an enhanced Minecraft-style block sandbox (regular voxel terrain plus runtime chunk edits) and procedural B-rep/DAG geometry evaluated from the operator forest (ADR-0003, ADR-0004). The presentation layer is Bevy 0.20.1; `ludifex-bevy` already swaps a mesh and a per-chunk `Collider::try_trimesh` when an edit dirties a chunk, and `ludifex-eval` already caches shapes by subtree hash and caches tessellation as `Tessellation::Draft` / `Final` (Phase 9e). The PLAN's rule is "numbers first: no optimisation before these exist".

Unreal's performance toolchain (Nanite virtualized geometry, Lumen, virtual shadow maps, HLOD, GPU occlusion culling) is the reference point, but copying its hardest parts is not the right first move for this engine.

## Decision

1. **Spend the first performance work at chunk granularity, not triangle granularity.** A visible-chunk set is computed on the CPU for regular voxel terrain by flood-fill / a chunk visibility graph outward from the camera's chunk (a rule for voxel terrain, cheaper than generic per-triangle occlusion queries), then Bevy's built-in GPU occlusion culling (`bevy::render::occlusion_culling::OcclusionCulling`) is enabled on the camera with a `DepthPrepass` to cull meshes inside the remaining chunks. Bevy's occlusion culling is two-phase, needs no baking and runs on the GPU, but it is off by default, is incompatible with `DeferredPrepass`, and must be enabled only where a measurement shows a win. Chunk-level CPU culling and per-mesh GPU culling compose: the chunk pass removes whole blocks of work, the GPU pass handles the rest.
2. **Distance culling and distant-chunk LOD/HLOD.** Beyond a configurable distance chunks are not rendered; far chunks are merged into simplified proxy meshes (the HLOD idea) and, when streaming lands, unloaded; repeated block patterns use greedy meshing so a chunk's triangle count is bounded by its visible faces rather than its voxel count.
3. **Share meshes and instance decorations.** Evaluated shapes are shared through the existing `(subtree hash × kernel version)` cache: equal subtrees reuse one mesh asset instead of duplicating it. Decoration nodes and vegetation are instanced (one mesh, many transforms) rather than one entity/mesh per copy; a decoration node never carries a collider.
4. **Procedural B-rep/DAG geometry follows the same rules.** A distant node bakes a simplified LOD mesh at a coarser `Tessellation` tolerance than the near node; an invisible chunk does not rebuild its collider; collision uses simple primitives, bounding volumes or convex approximations where a per-chunk trimesh is not needed (avian3d `Collider::try_trimesh` stays the fallback for the chunks that truly need triangle-exact collision). Draft previews keep using coarse tolerance (already done in 9e) and never write the world.
5. **Numbers before further optimisation.** Capture the measurements already listed in PLAN ("Numbers to capture") plus per-frame visible chunks, submitted draw calls, triangles, collider rebuilds and the cost of the visibility pass; only then choose the next optimisation. This route adds no Nanite/Lumen-class subsystem.

## Why not

- **Clone Nanite or Lumen now.** Virtualized geometry and dynamic global illumination are whole-engine subsystems (GPU-driven cluster culling, visibility buffer, geometry streaming, surface cache, ray tracing) with a content-pipeline cost; Bevy has no equivalent, and a block sandbox plus programmatic B-rep geometry gets most of its win from chunk hierarchy, greedy meshing, distance LOD/HLOD and instancing.
- **Per-triangle occlusion queries for voxel terrain.** The terrain is regular and chunked; a flood-fill over chunks answers most of the question far more cheaply than testing every mesh or triangle.
- **A full trimesh collider per chunk by default.** Most blocks do not need triangle-exact collision; convex/simple colliders and bounding volumes are cheaper to build and to simulate, with trimesh reserved for the cases that need it.
- **Adopt a third-party occlusion library now.** Bevy 0.20.1 ships two-phase GPU occlusion culling; the open alternatives (Intel's archived Masked Occlusion Culling, NVIDIA's sample) would mean maintaining our own render-pipeline integration before we know the built-in one is insufficient.

## Consequences

- The performance route is recorded; all of it is unstarted engine work tracked as Phase 10 in [PLAN.md](../PLAN.md), with measurements as its first task.
- `ludifex-bevy` keeps its current mesh-collider hook; switching most chunks to simple colliders and skipping invisible ones is a later, measured change.
- `ludifex-eval` gets no new cache: shared meshes reuse the existing subtree-hash cache, and distant LOD is another tessellation tolerance over the same evaluated shape.
- The open-source occlusion options (Bevy built-in, Intel MaskedOcclusionCulling, NVIDIA gl_occlusion_culling, Godot's OccluderInstance3D) were surveyed on 2026-12-28; Umbra/Nanite remain proprietary and are not dependencies of this route.
