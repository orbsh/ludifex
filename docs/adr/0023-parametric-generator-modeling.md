# 0023 — Parametric generator modeling and staged structured input

> **Languages:** English (primary) · [中文](0023-parametric-generator-modeling.zh-CN.md)

**Status:** Accepted (2026-12-30).
**Date:** 2026-12-30

## Context

The design wiki still describes player building as module parts, free build as a simplified DCC tool set, and terrain sculpt as a brush that changes one point per click. The building direction was restated on 2026-12-30: building is parametric modeling — each model is a generator plus parameters — and the input of each object kind is structured and staged: a curve for a city wall, an outer frame and solid gestures for a house, a dragged falloff brush for terrain. The goal is not a general DCC modeling tool; the tools are curated for each object kind. The existing building-related records (the wiki section 「建造系统：结构件与笔刷」 and the sculpt interaction in ADR-0009) are brought to this version.

## Decision

1. **A model is a generator plus parameters.** Every building or structure kind is a generator (city wall, gate, tower, house, …) whose geometry is computed from parameters; there is no hand-assembled primitive library and no per-part manual modeling. A new kind is added as a generator (content pack or plugin), consistent with the algorithm-generated model ruling already used for creatures (ADR-0021, ADR-0022).
2. **Structured first-level input interface per kind.** Each generator declares its input interface: the city wall takes a curve as its level-1 input, which fixes the route; a house takes an outer frame (footprint) and solid gestures — resize, extrude, stretch. Input is richer and more structured than stacking blocks or painting pixels, and is not a general polygon modeling tool set.
3. **Staged input: fixed stage order, stages pausable and re-enterable.** Parameters live as ordered stages of one generator node (DCC-like: box → bevel → cut), edited interactively rather than through a one-way wizard:
   - **City wall**: stage 1 curve — a curve tool that sticks to the ground: click adds a control point, click-drag pulls out its control point handle to shape the curve, drawn as a thin line; stage 2 frame — the wall body edges are a wireframe frame whose interior shows the volume, thickness and height stay unit-locked; stage 3 fill — select the frame and press Enter to fill material (insufficient material may go into debt; materials are not modelled yet); later stages (gates, towers, extra resources) attach on top.
   - **House**: stage 1 ground outline drawn as a thin line (square, circle or polygon — movable, squashable, rotatable; multiple foundations in the stage merge with shared edges becoming internal partitions that can be deleted); stage 2 pull up the frame; stage 3 hollow the interior, the result is also a wireframe. Interior subdivision is a separate flow that can interleave after the foundation stage because stages are pausable. Each stage edits parameters on the same node and downstream stages re-evaluate.
   - **Frames are Blender-like wireframes**: edges exist only where faces meet — faces are not automatically subdivided, and curved wall surfaces get no automatic intermediate detail.
4. **Discrete, unit-locked dimensions.** Thickness and height are chosen from discrete steps in locked units, not free continuous values; the result binds to the world grid and the volume, material and craft numbers stay exact. The game unit is human-based and duodecimal: 1 尺 = 12 寸 = 0.30 m (the 1.80 m mannequin is 6 尺), 1 寸 is the locked step, and lengths display as 尺/寸 alongside meters.
5. **Fixed face count, edge decimation with protected key edges.** Generators evaluate to low-poly under a face budget; decimation removes edges (edge collapse) to meet the budget, and key edges can be marked as non-collapsible — for example a character's front and side silhouettes. This is the same triangle-budget contract as ADR-0022's `triangle_budget`, applied to structures and models alike.
6. **Volume is live per stage.** Volume is measured from the evaluated solid at each stage and shown in real time; material cost uses the existing formula (net volume × density × craft factor), craft cost the op-tree node count.
7. **Generators are downloadable plugins; build time is not a constraint.** Generators ship as content packs / plugins downloaded online under the existing pack contract (ADR-0006). Evaluation time is not sensitive, so a heavier offline or asynchronous generation is acceptable and is not a design constraint.
8. **Terrain sculpt is a drag with a falloff stage.** Sculpting drags up and down, with the surface and its neighbourhood following continuously — not one click changing one point. It is also multi-staged, with one stage setting the influence falloff range. This amends the click-brush interaction of ADR-0009.
9. **Mode entry.** The default pointer action does not sculpt. `b` opens the build radial menu, grouped by category (city wall, buildings, …); picking a category enters that generator's staged input. `Ctrl-b` toggles terrain editing mode.
10. **Handles and staged manipulation.** A selected object shows a handle in the scene:
   - **Terrain**: the handle sits on a vertex; dragging left/right sets the influence radius, up/down sets the height; the influence area is marked by a border outline.
   - **City wall**: pick the wall category and click the ground to add curve control points (hold-drag pulls out the control point to adjust the curve); `Enter` ends stage 1 (thin curve line); left/right adjusts thickness, up/down adjusts height, both locked to the human-scale locked unit (1 寸; 1 尺 = 12 寸 = 0.30 m, the 1.80 m mannequin is 6 尺; default thickness 6 寸 = 0.15 m ≈ human face width, default height 10 尺 = 3 m; prompts show 尺/寸 and meters), for the wireframe frame with live volume; `Enter` ends stage 2 (frame confirmed); `Enter` on the frame fills material (stage 3, debt allowed); later stages (gates, towers, extra resources) follow.
   - **House**: stage 1 thin ground outline (square, circle, polygon; movable, squashable, rotatable; multiple foundations merge with adjacent edges becoming deletable internal partitions); stage 2 up/down raises the frame; `Enter` ends stage 2; `Enter` hollows the interior (stage 3, wireframe result).
   - **Ground base tool**: every ground tool shares one base: click a ground point (camera ray onto the heightfield) and drag a box drawn in the plane whose normal is the ground normal, projected onto the terrain as thin ground lines. Straight lines, curves (successive ground points with drag-out control points) and foundation boxes (box drag) extend from this base. The character selection indicator is a thin ground-projected ring, not a filled disk.
11. **Stage lifecycle.** Each stage keeps its result and is re-enterable: after `Enter` the stage is in the selected state; `Esc`, right-click or leaving build mode deselects it, but the geometry stays visible in that category's build mode, and selecting it resumes the next stage. Stage order per generator is fixed; stages can be paused, so separate flows such as interior subdivision interleave after the overall foundation stage. Deletion removes the latest stage by default, with a delete-all shortcut.

## Why not

- **A general DCC polygon modeler.** Vertex/edge/face editing exposes geometry machinery instead of game semantics (volume, material, load-bearing, walkability) and is not the product goal; a general tool set also cannot treat a wall as a route or a house as a set of rooms.
- **Block-by-block or pixel-painting input.** That is the low-level input the structured generators replace.
- **Continuous sliders for thickness and height.** Free continuous values break the locked unit and the grid binding; discrete unit-locked steps keep alignment and exact cost numbers.
- **Unprotected decimation.** Edge reduction without protected silhouette edges loses the front/side contour readability; key edges are generator data, not an afterthought.
- **Making online/streaming generation a requirement.** Build time is not sensitive, so premature streaming and caching complexity for generation is avoidable.
- **Sculpting on the default pointer.** Terrain editing is an explicit mode (`Ctrl-b`), so a stray click never reshapes the terrain.
- **A one-way wizard without stage re-entry.** Stages stay visible, selectable and re-editable; stage order is fixed but state persists, so pausing or leaving loses nothing.

## Consequences

- Reference-driven modeling (ADR-0002) still applies: the curve lies on terrain and the outer frame names a plot; the generator is the parameter expansion of the same node, and the staged inputs are references plus explicit parameters.
- Building tools are curated per kind: a curve tool for wall input (stage 1), frame and solid tools (resize, extrude, stretch) for houses, dragged sculpt with a falloff stage for terrain. The tool-set-per-object-type rule of ADR-0009 stands.
- Each generator carries a parameter schema with stages; the schema is content data of the plugin, and the stage parameters sit on one op-tree node so the subtree-hash cache of ADR-0004 still applies to edits.
- Real-time volume requires per-stage evaluation to be fast enough for the editor; the mesh backend and the evaluation cache serve this, and heavy stages may evaluate asynchronously (ADR-0007).
- The face budget and key-edge marks are authored content of the generator; decimation is part of evaluation, not a separate authoring step.
- The player tool UI follows the generator's fixed stage order, but every completed stage stays visible and selectable so input can pause, resume or re-enter a stage at any time.
- Terrain sculpt commands need stroke/drag input and a falloff parameter; the single-point `Command::SculptTerrain` remains the underlying brush primitive and the player tool becomes a drag stroke.
- The interaction layer must provide the build radial menu (`b`), the terrain mode toggle (`Ctrl-b`), stage handles (vertex handle for terrain with radius/height axes, thickness/height axes for the wall, move/squash/rotate for foundations), an influence-area outline, `Enter`/`Esc`/right-click stage semantics, and delete-latest / delete-all. Stage results are stored as ordered stages on the generator node, so delete-latest is popping the last stage and re-entering is editing a stage in place.
- Interior subdivision is its own flow with its own stage record, callable after the foundation stage and interleaved with the house stages because stages are pausable.
