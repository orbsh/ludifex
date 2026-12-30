# 0023 — Parametric generator modeling and staged structured input

> **Languages:** English (primary) · [中文](0023-parametric-generator-modeling.zh-CN.md)

**Status:** Accepted (2026-12-30).
**Date:** 2026-12-30

## Context

The design wiki still describes player building as module parts, free build as a simplified DCC tool set, and terrain sculpt as a brush that changes one point per click. The building direction was restated on 2026-12-30: building is parametric modeling — each model is a generator plus parameters — and the input of each object kind is structured and staged: a curve for a city wall, an outer frame and solid gestures for a house, a dragged falloff brush for terrain. The goal is not a general DCC modeling tool; the tools are curated for each object kind. The existing building-related records (the wiki section 「建造系统：结构件与笔刷」 and the sculpt interaction in ADR-0009) are brought to this version.

## Decision

1. **A model is a generator plus parameters.** Every building or structure kind is a generator (city wall, gate, tower, house, …) whose geometry is computed from parameters; there is no hand-assembled primitive library and no per-part manual modeling. A new kind is added as a generator (content pack or plugin), consistent with the algorithm-generated model ruling already used for creatures (ADR-0021, ADR-0022).
2. **Structured first-level input interface per kind.** Each generator declares its input interface: the city wall takes a curve as its level-1 input, which fixes the route; a house takes an outer frame (footprint) and solid gestures — resize, extrude, stretch. Input is richer and more structured than stacking blocks or painting pixels, and is not a general polygon modeling tool set.
3. **Staged input, stages mixable in any order.** Parameters live as stages of one generator node, not as a fixed wizard (DCC-like: box → bevel → cut):
   - **City wall**: curve route first; then thickness and height; then gates and towers; then extra resources attached on top.
   - **House**: rooms drawn one at a time with adjacent walls merged automatically; or stage 1 foundation (square, circle or polygon), stage 2 interior room subdivision, stage 3 height, stage 4 storeys, then wall thickness. Each stage edits parameters on the same node and downstream stages re-evaluate.
4. **Discrete, unit-locked dimensions.** Thickness and height are chosen from discrete steps in locked units, not free continuous values; the result binds to the world grid and the volume, material and craft numbers stay exact.
5. **Fixed face count, edge decimation with protected key edges.** Generators evaluate to low-poly under a face budget; decimation removes edges (edge collapse) to meet the budget, and key edges can be marked as non-collapsible — for example a character's front and side silhouettes. This is the same triangle-budget contract as ADR-0022's `triangle_budget`, applied to structures and models alike.
6. **Volume is live per stage.** Volume is measured from the evaluated solid at each stage and shown in real time; material cost uses the existing formula (net volume × density × craft factor), craft cost the op-tree node count.
7. **Generators are downloadable plugins; build time is not a constraint.** Generators ship as content packs / plugins downloaded online under the existing pack contract (ADR-0006). Evaluation time is not sensitive, so a heavier offline or asynchronous generation is acceptable and is not a design constraint.
8. **Terrain sculpt is a drag with a falloff stage.** Sculpting drags up and down, with the surface and its neighbourhood following continuously — not one click changing one point. It is also multi-staged, with one stage setting the influence falloff range. This amends the click-brush interaction of ADR-0009.

## Why not

- **A general DCC polygon modeler.** Vertex/edge/face editing exposes geometry machinery instead of game semantics (volume, material, load-bearing, walkability) and is not the product goal; a general tool set also cannot treat a wall as a route or a house as a set of rooms.
- **Block-by-block or pixel-painting input.** That is the low-level input the structured generators replace.
- **Continuous sliders for thickness and height.** Free continuous values break the locked unit and the grid binding; discrete unit-locked steps keep alignment and exact cost numbers.
- **Unprotected decimation.** Edge reduction without protected silhouette edges loses the front/side contour readability; key edges are generator data, not an afterthought.
- **Making online/streaming generation a requirement.** Build time is not sensitive, so premature streaming and caching complexity for generation is avoidable.

## Consequences

- Reference-driven modeling (ADR-0002) still applies: the curve lies on terrain and the outer frame names a plot; the generator is the parameter expansion of the same node, and the staged inputs are references plus explicit parameters.
- Building tools are curated per kind: a curve tool for wall input (stage 1), frame and solid tools (resize, extrude, stretch) for houses, dragged sculpt with a falloff stage for terrain. The tool-set-per-object-type rule of ADR-0009 stands.
- Each generator carries a parameter schema with stages; the schema is content data of the plugin, and the stage parameters sit on one op-tree node so the subtree-hash cache of ADR-0004 still applies to edits.
- Real-time volume requires per-stage evaluation to be fast enough for the editor; the mesh backend and the evaluation cache serve this, and heavy stages may evaluate asynchronously (ADR-0007).
- The face budget and key-edge marks are authored content of the generator; decimation is part of evaluation, not a separate authoring step.
- The player tool UI presents stages in any order rather than as a fixed wizard.
- Terrain sculpt commands need stroke/drag input and a falloff parameter; the single-point `Command::SculptTerrain` remains the underlying brush primitive and the player tool becomes a drag stroke.
