# 0028 — Dynamic build kinds: trait + registry with stage-typed plans

Status: Accepted 2026-12-31

## Context

The build system originally hardcoded `BuildMode::{Wall, House, Select}`,
typed `WallPlan`/`HousePlan` structs and a `stage: u8` number. Every rendering,
collision, handle, prompt and pointer function branched on the stage number, so
stage content leaked across stages (for example the wall curve stayed visible
in the frame stage) and adding a build kind meant editing many unrelated
places. The earlier recorded direction was an open-ended extension: a build
kind boundary with a trait plus registry, and stages as enum variants whose
variants carry only their own data and rendering (ADR-0023 is the modeling
ruling this implements).

## Decision

1. **Dynamic kind registry.** `BuildRegistry` is a Bevy resource holding
   `Box<dyn BuildKind>` factories. `BuildKind` exposes only metadata and a
   plan factory: `id() -> &'static str`, `label()`, `ground_pointer()` and
   `create_plan() -> Box<dyn BuildPlan>`. The plugin registers the built-in
   kinds (wall, house, select) in `register_builtin_kinds`; any other plugin
   can call `registry.register(Box::new(MyKind))`. Duplicate ids are refused.
   Radial menu labels and 1-based hotkeys follow registration order, so a new
   registered kind appears without touching `build.rs`.
2. **BuildPlan is the complete plan interface.** Object-safe `BuildPlan`
   covers lifecycle (`stage`, `confirm`, `delete_latest`, cancel hooks), keys
   (`key(BuildKey)`), pointer hooks (`hit_test`, `pre_click`, `select_click`,
   `handle_press`, `pointer(&mut PointerCtx)`), presentation and collision
   (`wire`, `fill`, `obstacles`, `handles`, `prompt`, `banner`, `hints`).
   `PointerCtx` carries raw input plus ground/plane projection closures so
   plans never query Bevy cameras directly. `BuildState` owns
   `Vec<Box<dyn BuildPlan>>`, a selected index and the active kind id;
   `BuildMode` is reduced to `Idle | Radial | Terrain | Kind`.
3. **Stages are enum variants carrying only their own data.** Each kind owns
   its stage enum: wall `Curve → Frame → Volume → Filled`; house
   `Outline → Frame → Hollow → Hollowed`; select `Empty → Box`. Wireframe
   rendering matches only the current variant (curve stage draws the ground
   line, frame/volume draw frame edges, filled draws none; house outline draws
   ground outlines, frame/hollow draw outer edges, hollowed adds the cavity;
   select draws the ground box). Solid fill exists only in `Filled`; collision
   and handles derive from the variants that own them. Confirm/deletion consume
   one variant and construct the next, so undo restores the previous stage's
   data without a numeric stage flag.
4. **Generic orchestration in `build.rs`.** One pointer pipeline handles every
   kind: screen-space handles → selected plan `pre_click` → `hit_test` over all
   plans (select existing instance) → create a plan from the active kind when
   nothing is selected → `pointer`. Mesh fill, line wire, obstacle collection,
   handles, HUD hints, prompt and banner iterate plans through the trait. Keys
   are routed as generic `BuildKey` values; terrain editing stays its own
   special mode (a sculpt brush, not a build kind).
5. **Module layout.** `build_kind.rs` owns the traits, registry, shared
   human-scale constants, line/triangle helpers and obstacle sink;
   `build_wall.rs`, `build_house.rs`, `build_select.rs` each own one kind's
   stage enum, geometry and plan implementation; `build.rs` keeps visual
   entities, pointer input, terrain editing and generic system orchestration.

## Why not

- *Keep `stage: u8` plus more branches:* each new stage still requires checks
  in every rendering/collision/prompt function and allows illegal states; the
  enum variant per stage makes missing or leaked stage content impossible.
- *A closed `enum BuildKind`:* simpler but requires editing core dispatch for
  every new kind; the registry lets plugins/kinds be added as modules.
- *Trait methods with associated plan types:* not object-safe; `BuildPlan` as
  a trait object plus per-kind stage enums keeps dynamic dispatch at the kind
  instance level while preserving typed stage data.
- *Keeping selection/house-handle logic in `build.rs` with downcasts:* makes
  extension fake; pointer and handle hooks belong to the plan.

## Consequences

- `crates/ludifex-app/src/build_kind.rs` defines `BuildKind`, `BuildPlan`,
  `BuildRegistry`, `PointerCtx`, `BuildKey`, `LineSegments`, shared units and
  geometry helpers. `build_wall.rs`/`build_house.rs`/`build_select.rs` are the
  built-in kinds; `build.rs` is the generic orchestrator plus terrain.
- App tests grew to 38: wall/house/select stage contracts, pointer/selection
  cancellation, collision wire separation, foundation geometry, human-scale
  units, and a test-only `PingKind` registered through `BuildRegistry` that
  confirms, renders and reports HUD hints without touching `build.rs`.
- The earlier PLAN note "build stage model refactor, not started" is landed by
  this ADR. ADR-0023 remains the generator/parameter modeling ruling.
