# 0021 — Data-driven creature spec generator for mannequins and animals

> **Languages:** English (primary) · [中文](0021-creature-spec-generator.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

The first procedural wooden mannequin hardcoded every coordinate in Rust and looked blocky; the user asked whether parts, proportions and curves are data-driven so limb lengths etc. can be adjusted, and whether the same generation algorithm can make other animals. The earlier mannequin had hidden waist joints, a boxy head and fixed limb formulas.

## Decision

1. **Add `crates/ludifex-app/src/creature.rs`**: one generic generator that instantiates a `CreatureSpec` (plain data). Each `BoneSpec` carries `parent` / `parent_attach` (0–1 along parent), `offset`, `direction`, `length`, `radii` (Catmull-Rom radius control curve), `sides`, `bands`, `width_scale` / `depth_scale`, `material`, `joint: Option<JointSpec>` and `side: Center | Both`. All geometry is symmetric, flat-shaded, zero jitter, fixed ring phase; `Side::Both` builds the positive-X side and appends an exact X-mirrored copy. The same builder supports any number of limbs, spine segments, neck/head/tail/ears.
2. **Mannequin as data** (`wooden.rs` `WOODEN_MANNEQUIN`): pelvis/torso with curved radius profiles, visible waist/neck/shoulder/elbow/wrist/hip/knee/ankle walnut balls, egg head via Catmull-Rom curve, 8-sided 4-band limbs, ~1.8 m tall, **1,784 triangles** across wood + walnut parts. To adjust, change e.g. `thigh.length`, `calf.length`, `radii`, `width_scale`, `sides` or `bands` in the spec.
3. **Same algorithm makes an animal** (`DEER` spec): body torso along +Z, neck/head/ears/tail and four two-segment legs with angled hooves; brown fur, cream tail, dark hooves; **832 triangles**. Spawned as id 5 `Doe` near the protagonist so the shared generator is demonstrated in-engine; Ash (id 4) remains the procedural mannequin comparison, Hero remains the CC0 GLB.
4. **Gate**: `nu scripts/gate.nu` green (app 13 tests; mannequin and deer symmetry, unit flat normals, triangle budgets and animal dimensions).
5. **Tuning guide**: lengths/positions are data; radius curves are control-point lists (`&[f32]`) interpolated per band; thickness/aspect is `width_scale`/`depth_scale`; surface density is `sides`/`bands`; joint visibility is `JointSpec.radius` versus adjacent radii.

## Consequences

- Model shapes are now editable without touching generator code; adding a new animal means adding one `CreatureSpec` table.
- The older dedicated `humanoid.rs` builder still exists for its clothing/hair/eyes blobs; porting it onto `CreatureSpec` (adding blob decorations) is the next unification step.
- Previous 920-triangle mannequin layout from ADR-0020 is superseded by the curved, improved 1,784-triangle spec; the CC0 GLB protagonist remains unchanged.
