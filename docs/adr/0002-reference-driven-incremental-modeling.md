# 0002 — Reference-driven incremental modeling

> **Languages:** [English](0002-reference-driven-incremental-modeling.md) (primary) · [中文](0002-reference-driven-incremental-modeling.zh-CN.md)

**Status:** Accepted (2026-12-16).
**Date:** 2026-12-16

## Context

Player-view modeling has to be part of the game, not a shrunken CAD tool. Tiny Glade shows the shape that works with a controller: every action needs an existing target (a wall needs the ground), the action only changes the target locally, and the target supplies meaning (normal, material, support, walkability). The result carries gameplay semantics for free: no later gameplay system has to re-derive that the wall rests on ground.

The question this record answers is what the mechanism is, once advanced tools (boolean, loft, sweep) are not removed but kept.

## Decision

1. **Every player-view modeling op is reference-driven.** Its input is (target, gesture, intent); parameters are inferred from the target. A world-tree leaf with no reference does not exist.
2. **Two parameterization levels of one op.** Free build (Blender side, author mode) writes explicit parameters — numbers and curves — on the same node. A gesture-made node can be opened in free build, edited numerically, and keeps its references. This is the half Tiny Glade lacks.
3. **Affordances belong to targets.** A target declares what it offers: ground (load-bearing, walkable, diggable), wall face (diggable, attachable), edge (loftable, chamferable via sweep). An op is legal iff its target offers the affordance; the result inherits the target's properties.
4. **Advanced tools take reference form.**
   - Boolean: cut a region on a reference face. The region is defined by the stroke and the target face; the result is baked and monotonic.
   - Loft: draw a path on a target, take a section from the section library or drag one out of an anchor; sections may differ in scale and twist per station.
   - Sweep family, shell and offset keep their intuitive gesture (ADR-0005).
5. **References point to named things.** A reference names a region or component — terrain chunk, wall segment, feature face, anchor set — never an anonymous face or edge of a boolean result. Only named features may be referenced again; arbitrary triangles may not. This avoids the topological-naming failure without pretending it is solved.
6. **Anchors are the asset contract.** Assembly and edit references attach to named sockets, not to faces or edges of a baked result. An asset declares its anchors; anchors travel with the asset version.
7. **Publish, not live merge.** A Blender edit is published as a command stream into a new asset version; game instances migrate by anchor (an anchor that survives keeps its assembly; a removed one follows the degradation rule). Live preview runs only in a world being edited, never against a live island. The Blender plugin is another command-bus client.

## Why not

- **Verb subtraction (assembly only).** Assembly plus destruction is a generic building sandbox; it throws away the shaping power the player should have, and it was rejected as the core mechanism.
- **Free-form CAD in player view.** Without a required reference, every verb needs explicit coordinates and the editor becomes a desktop CAD with a controller; the target also stops supplying semantics.
- **Face- and edge-level references.** Boolean results renumber and re-shape faces; a reference to one breaks the moment an earlier parameter changes.
- **Treating the Blender file as the truth and importing meshes.** A mesh loses the operator tree, anchors and references; it can neither be re-edited nor migrate.

## Consequences

- The engine needs a naming subsystem: stable IDs for terrain chunks, segments, features and anchors, and a rule for what happens when a named feature disappears (degradation rule).
- References get a strength: weak references resample (a wall re-reads terrain height, repositions anchors, does not remesh); strong references recompute (ADR-0004).
- Every op in the IR must state which affordance it consumes, so the command layer can refuse an illegal gesture before evaluation.
