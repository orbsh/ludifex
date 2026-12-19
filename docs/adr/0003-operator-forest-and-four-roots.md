# 0003 — Operator forest, item trees, and four root origins

> **Languages:** [English](0003-operator-forest-and-four-roots.md) (primary) · [中文](0003-operator-forest-and-four-roots.zh-CN.md)

**Status:** Accepted (2026-12-16).
**Date:** 2026-12-16

## Context

"Nothing is created from the void" holds for the world tree, but a workshop that crafts a car item cannot start from a wheel already lying in the world: that is what makes building an item inconvenient. A DCC-style editor also needs to start from a fresh primitive. The model has to separate three situations that all look like "creating a shape" without loosening the rule inside the world.

## Decision

1. **The model is a forest, not one tree.** A world tree is rooted in terrain and scene entities. An item tree (a workshop, an inventory, a held object) is a separate tree of the same node schema.
2. **Placement is one edge.** An instance node on the world tree references an item tree plus a transform and an anchor. Entering and leaving the world never edits the item tree.
3. **Roots have four origins.**
   - World seed: terrain chunk, harvested block, picked-up object. The only legal root inside the running world.
   - Recipe root: a fresh primitive inside a workshop, paid for by an item definition plus materials and work. Geometrically new; economically not.
   - Author root: cost-free in extension mode — the DCC flow.
   - Import root: the output of an external tool (Blender), with anchors and publish semantics (ADR-0002).
4. **The rule is a permission table, not a geometry axiom.** The world tree refuses any root that is not a world seed; the workshop requires a recipe and materials; author mode allows the root. The kernel supplies ops and the capability check; who may do what lives in the extension layer.
5. **Negative accumulation is a node.** A cut, a hole, a break is a negative op node on the current shape; the node is not deleted. Parts taken apart return to the world as seeds, closing the forest. (See ADR-0005 for why player-view negatives are baked instead of re-editable parametric history.)
6. **Blueprint and instance delta.** An item definition is a shared blueprint tree; each instance carries only its own delta (durability, damage, modification). A save holds the blueprint id plus the instance delta. Republishing a blueprint migrates instances by anchors.
7. **Persistence lives in okm.** The rows are fixed-key rows (`TreeId(u64)`, `NodeId(u64)`); open-ended names resolve through registry tables, never through hand-rolled byte keys.

## Why not

- **One rooted world tree only.** It forces a workshop item to start from something already in the world, and blocks the free primitive that DCC-style authoring needs.
- **Clone the whole tree per instance.** State and storage grow with instance count; a repair on one item would fork its blueprint.
- **Destroy the node on destruction.** Deleting the op erases the history and breaks non-destructive editing; a negative node keeps the operation editable and reversible.
- **A real-time merge of two editors on one document.** Two writers on one forest need a merge rule for every op; publish semantics plus anchor migration is cheaper and matches the network model (one write domain per island).

## Consequences

- Three modes (world, workshop, author) are one engine path: the same forest schema, same ops, same placement edge; only root origin and cost table differ.
- Item trees are shallow and small (a car is a few dozen ops), so chunking and compaction (ADR-0004) are not needed for them; the world tree only ever sees one instance node.
- Authority checks are a kernel capability plus extension policy; a player ability such as a grab-and-weld hand is an ordinary command emitter with range and cost limits, not an editor mode.
