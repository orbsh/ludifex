# 0005 — Kernel op set and the geometry backend seam

> **Languages:** [English](0005-kernel-op-set-and-backend-seam.md) (primary) · [中文](0005-kernel-op-set-and-backend-seam.zh-CN.md)

**Status:** Accepted (2026-12-16), amended 2026-12-28 (mesh authoring backend first).
**Date:** 2026-12-16

## Context

The engine needs its own vocabulary for geometry ops: the op IR is the kernel extension surface (ADR-0001), a node's meaning must not depend on one library's document model, and the kernel must be replaceable. The op set is also smaller than a CAD kernel's: some CAD operators are expensive in faces or fragile, and should be modelled elsewhere.

## Decision

1. **The engine owns the op IR; geometry kernels are backends.** A `GeometryBackend` trait exposes shape creation/evaluation; the IR node maps one-to-one onto a backend call plus parameters. The engine never stores a backend's own file or handle as the document.
2. **Op set kept:** the sweep family — extrude, revolve, sweep along path, loft, pipe, helix — plus shell and offset/thicken, boolean (union, cut, intersect), section, and measure. Shell and offset are the same family; one shell op replaces lofting the inner wall and sealing it, and wall thickness is also the input to material cost. Loft accepts sections that differ in scale and twist per station (variable radius transition is a loft, not a fillet).
3. **No fillet or chamfer as a kernel op.** Every edge rounds into more faces and is among the most fragile B-rep operators. Where a curved transition is actually needed, it is built explicitly with a curve sweep or a variable-section loft; a shading bevel is a decoration node; flow and similar physical quantities use an approximate formula, consistent with load-bearing being a simplified model rather than a solver.
4. **Draft is out of the kernel.** A taper is a variable-section loft. Draft exists in kernels for mold release; the game value (battered walls, embankments) is already expressible.
5. **Measure is the geometry-to-gameplay interface.** Bounding box, surface area, volume, centroid, point-to-solid and solid-to-solid distance are exposed to content packs: volume gives material, centroid gives physics, area gives cost, distance gives queries.
6. **Coons patch, section and healing stay internal.** Coons patch seals gaps after cut/loft so results stay watertight; section cuts a solid with a plane and outputs the intersection curve or splits the solid; healing repairs imported broken topology (merged vertices, gaps, orientation) and is an import/debug tool, not a player verb.

## Verified tool status (2026-12-16)

- B-rep: **brepkit** 4.12.x (active since 2026-08) — stable boolean (analytic and NURBS preserved), fillet/chamfer, shell, offset, draft, extrude/revolve/sweep/loft/pipe/helix, Coons patch fill, section, measure, healing, STEP/STL/3MF/OBJ/PLY/glTF, 2D constraint solver (DogLeg), assembly/BOM; beta: torus boolean, non-planar loft profiles, boolean face provenance; limits: hard boolean configurations fall back to mesh boolean (not guaranteed watertight); licence AGPL-3.0-only, commercial licence offered.
- **monstertruck** 0.4.3 (truck fork, Apache-2.0): solid boolean (`and`/`or`/`difference`), fillet/chamfer, healing; the modeling builder has extrude/revolve/sweep and `try_skin_wires` (skins wires into a shell); the geometry crate has `OffsetCurve`/`OffsetSurface`/`NormalOffsetField` decorators; no solid loft, shell or offset/thicken operator yet. Upstream **truck** 0.6 has builder sweeps (`tsweep`, `rsweep`, `homotopy`) and boolean in `truck-shapeops`, no loft, no fillet.
- OpenCASCADE bindings: bschwind/opencascade-rs (LGPL-2.1), occt-rs (AGPL-3.0, since 2026-04) — both work in progress, no stable API. **Fornjot** stopped development 2026-06, repository archived.
- Mesh boolean: **boolmesh** 0.2.3 (pure Rust, Manifold-style, value-carrying, manifold input required, optional bevy 0.18 feature, MPL-2.0); **csgrs** 0.20 (BSP tree, OpenSCAD-style); **manifold-rs** 0.7 (binding to C++ Manifold, work in progress).
- Implicit surfaces: **fidget** 0.5.1 (MPL-2.0; closed-form implicit evaluation, JIT, interval pruning, Manifold Dual Contouring meshing, solver, Rhai bindings); **fast-surface-nets** for SDF meshing.
- 2D profiles: **cavalier_contours** 0.9 (polyline with arcs, offset and boolean, Apache-2.0), **kurbo** (cubic Bézier offset), **lyon** (2D tessellation).
- Collision: **avian3d** supports Trimesh colliders; **parry3d** provides V-HACD approximate convex decomposition for multi-convex colliders. Bevy current line: 0.19 (2026-06) and 0.20.x.

## Amendment (2026-12-28): mesh authoring backend first

The second authoring backend is the mesh backend (`MeshBackend` on boolmesh, feature `mesh-backend`), not a B-rep kernel. Blender is the content authoring tool and `ludifex-blender` imports glTF; Blender models are meshes (its Exact boolean and modifiers are mesh operations, not a B-rep kernel), and reverse-reconstructing B-rep from a triangle mesh has no reliable general algorithm. Parametric modeling does not require NURBS: the op IR keeps the parameters (extrude/revolve/sweep/loft/shell/offset) and a mesh backend evaluates them to triangle meshes; NURBS/B-rep would buy exact curved surfaces, robust curved-surface booleans and CAD exchange, which are deferred until a real CAD-grade requirement appears.

`MeshBackend` implements the op set of this ADR over triangle meshes: primitives, booleans through boolmesh, extrude/revolve/sweep/loft from profiles, shell/offset by offsetting the mesh and boolean cut/union, section, measure and tessellation; an op it cannot do answers `KernelError::BackendUnavailable` with its name. B-rep backends remain replaceable behind the same `GeometryBackend` seam: brepkit (AGPL-3.0-only or commercial licence) and monstertruck (Apache-2.0) are the candidates when exact surfaces or CAD import become required; the earlier licence ruling is no longer a prerequisite for Phase 9f.

## Why not

- **Use a kernel's document model as the engine IR.** Any kernel replacement becomes an engine migration; and the kernel's vocabulary (fillet, draft) is wider than the gameplay op set.
- **Pick one kernel and call it directly.** Fornjot's shutdown is the illustration: a kernel is an external lifetime risk; the trait seam is the insurance.
- **Keep fillet as a kernel op for the rare cast part.** Its face cost and fragility on every shape are paid by all content; the rare functional case is a sweep or loft.
- **Do per-frame destruction on a B-rep kernel.** B-rep is the authoring-time kernel; runtime cuts go to the mesh boolean path (ADR-0004).

## Consequences

- Backend choice per operation is not locked: authoring shapes evaluate on a B-rep backend, runtime chunk edits on a mesh backend, with the same IR node.
- The mesh backend is the first authoring backend; B-rep kernels are deferred until exact surfaces or CAD import are required. If that time comes and the project stays AGPL-compatible, brepkit is the most complete authoring backend; for a closed licence, monstertruck is the starting point (its 0.4.3 line has no solid shell or offset operator, so `shell`/`offset` would answer `BackendUnavailable` until implemented over its offset geometry or covered by another backend).
- The player-view reference resolution (sampling a target surface, 2D offsets, anchor placement) has no ready-made crate; it is engine code on top of backend queries and 2D offsets.
