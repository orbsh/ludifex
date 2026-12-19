# 0004 — Evaluation, cache, invalidation, and retention

> **Languages:** [English](0004-evaluation-cache-retention.md) (primary) · [中文](0004-evaluation-cache-retention.zh-CN.md)

**Status:** Accepted (2026-12-16).
**Date:** 2026-12-16

## Context

The operator forest is only useful if appending to it is cheap and editing old nodes is bounded. Runtime play appends cuts at tens per second; authoring re-edits old parameters. These are different cost profiles on the same tree. The evaluation model has to say what is cached, what an edit invalidates, and what is kept on disk and in memory in each mode.

## Decision

1. **Node shape.** A node is reference(s)/inputs + op + parameters + decoration children. Decorations are instanced attachments on anchors (material, foliage, lights); they do not take part in shape evaluation and, by default, not in collision. A node with two inputs (boolean, weld, loft) makes the structure a DAG, not a strict tree; every node carries a subtree hash and shares equal subtrees.
2. **Cache key is (subtree hash × kernel version).** Tessellation depends on the kernel version, so an upgraded kernel must not reuse old meshes. The version is the backend's declared `KernelVersion` (ADR-0001).
3. **Append is O(1); edit invalidates ancestors.** A new leaf is evaluated once, independent of tree depth. Editing a node invalidates the path from that node to the root; recompute grows linearly with depth. Two controls cap depth: chunk-shallow trees whose root is a baked checkpoint, and periodic flattening (the first n layers fold into one checkpoint while the command journal keeps the history for undo). Target depth is single digit to low tens.
4. **Two-input ops are bounded by input size, not depth.** Booleans and lofts are superlinear in face count. Their input is the local region around the reference surface, capped per chunk, not two whole-tree shapes.
5. **Reference fan-out is a width problem.** One terrain cell can be referenced by thousands of walls. References have a strength: weak references resample (a wall re-reads terrain height and repositions anchors without remeshing), strong references recompute. Alternatively a wall references the height field rather than the mesh.
6. **Retention differs by mode.** Author mode keeps the whole tree: editable, undoable. Runtime damage goes into a chunk delta log first; at a threshold the log folds into a chunk checkpoint; replay uses a separate command journal. Intermediate meshes and B-rep handles are evicted by LRU. A chunk recompute rebuilds only that chunk's Trimesh collider. Decorations are instanced and out of collision unless declared.
7. **References are named** (ADR-0002): terrain chunk, wall segment, feature, anchor set. A re-referenceable result must carry a name.

## Why not

- **Store only the baked mesh.** Cheapest to render, but re-editing, undo, and instance sharing disappear.
- **Rebuild the whole tree on every edit.** Kills interactive drag on any non-trivial world.
- **Cache keyed by node id or by parameters only.** Node ids are unstable across edits; parameters ignore the inputs and the kernel version.
- **A history node for every bullet hole in the editable tree.** Runtime damage would grow the authoring tree without bound and pay invalidation on unrelated branches.
- **Global invalidation on a terrain cell edit.** One cell edit would stall the world (fan-out), which is why weak references exist.

## Consequences

- The evaluator owns the cache and the reverse index; the store owns the journal and checkpoints. Neither re-derives the other's data.
- P6 measures four numbers before optimisation: leaf-append evaluations per edit, ancestors recomputed per edit, chunks dirtied per cut, collider rebuilds per frame.
- Deferred: parallel evaluation across chunks (behind the same evaluator API), and progressive preview quality.
