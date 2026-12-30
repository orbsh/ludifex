# 0022 — Humanoid on the creature spec generator with triangle budget

> **Languages:** English (primary) · [中文](0022-humanoid-spec-budget.zh-CN.md)

**Status:** Accepted (2026-12-29).
**Date:** 2026-12-29

## Context

`humanoid.rs` was still the older hardcoded builder while the mannequin and deer had moved to the data-driven `CreatureSpec` generator (ADR-0021). The user asked to move the ordinary humanoid onto the same pattern, improve its roughness, and support a configurable face/triangle budget (for example 5,000, and higher).

## Decision

1. **Extend `CreatureSpec` with blob decorations**: `BlobSpec { parent, side, parent_attach, offset, scale, material }` adds non-tube parts such as nose, chin, hair, eyes and boot toes; `CreatureSpec.blobs` is a data slice (mannequin/deer use `&[]`).
2. **Add triangle budgeting to the generic generator**: `CreatureSpec.triangle_budget: Option<usize>`; `creature::generate_with_budget(spec, budget)` scales each bone's `sides` and `bands` by a detail factor found by binary search plus plateau sampling so the counted triangles (including fixed 20-triangle joint/joint balls and blobs) land as close as possible to the target. Subdivisions never drop below the base data; `generate(spec)` uses `spec.triangle_budget`.
3. **Rewrite `humanoid.rs` as data**: shared `HUMAN_BONES` (pelvis, tunic hem, torso, belt, neck, head, arms, hands, thighs, calves, boot shafts) and `HUMAN_BLOBS` (nose, chin, hair back/fringe, eyes, boot toes); four fixed 5-material palettes (skin, tunic, trousers, hair, leather) selected by id; default budget `5_000`; `generate_humanoid(look, Option<usize>)`. The old hardcoded builder is removed.
4. **Runtime override**: `LUDIFEX_FACE_BUDGET=<faces>` overrides the humanoid budget at startup; e.g. `LUDIFEX_FACE_BUDGET=8000 cargo run -p ludifex-app -- 2026`. Higher values refine sides/bands; lower values are clamped to base data.
5. **Gate**: `nu scripts/gate.nu` green (app 14 tests). New humanoid tests: 4,500–5,500 triangles at default 5k budget, left-right symmetry `min.x + max.x < 0.002`, flat unit normals, height/grounding; 2,500 < 5,000 < 8,000 budgets verified (`2_200..=2_800` and `7_200..=8_800` accepted).

## Consequences

- All three generated characters (ordinary humanoid, wooden mannequin, deer) now use the same data-driven generator; changing shape means editing bone/blob spec data, and changing smoothness means changing a budget number rather than editing every part.
- The mannequin and deer stay on exact data budgets (1,368 / 832 triangles); the humanoids default to 5,000 triangles and can be raised or lowered via spec/invocation/env.
- Blob decorations are 20-triangle icosahedra and do not scale with the budget; hair/eyes/feet stay low-poly while tubes become smoother.
