# PLAN

[中文版](PLAN.zh-CN.md)

Status: pre-alpha. This is the work order as a multi-level checklist wiki: completed items stay as one-sentence summaries, pending items are unchecked; decisions and details live in the linked ADRs (see [adr/](adr/README.md)). Gate: `scripts/gate.nu`.

## 1. Gameplay / Camera (high priority)

How the player sees and moves through the world: the two play modes, their cameras, aiming grammar and teleport mobility. Code: `crates/ludifex-bevy/src/modes.rs`, `crates/ludifex-app/src/{main,selection}.rs`; ruling ADR-0038.

### Modes and cameras
- [x] Terminology: the two play modes are Embodied (代入, internal alias ARPG) and Observer (旁观, internal alias MOBA); the ranged-weapon state is Aim (瞄准), the unlocked top-down state is Command (指挥), the build sub-mode is Build (建造) — docs may use ARPG/MOBA/RTS as explanatory aliases (ADR-0038).
- [x] Embodied/Observer plus editor modes God/Assets live in `LudifexModes`, each owning its camera/control preset (ADR-0038).
- [x] Embodied (ARPG) merges FPS and RPG: third-person camera 4.5 m behind and 0.55 m above the head at level view, pulled in along the head ray to clear terrain + 0.35 m when looking up, with the Aim (瞄准) state pulling it forward to first-person-like framing (ADR-0038).
- [x] Observer (MOBA) is 45° top-down with a manual viewport lock (`V`, `mode lock on|off`): locked follows the hero, unlocked is Command (指挥, `mode rts`) with free pan, selection and box-select; Alt+wheel orbit distance zoom and Alt+mouse orbit (pitch clamped 45–85°, orbit distance constant when pitch changes; ADR-0038).
- [x] Tab switches Embodied <-> Observer (the only main-mode switch key), Esc exits the active auxiliary mode (Build/Aim); old FPS/RTS modes, lock axes and the top-centre lock HUD are removed (ADR-0038).
- [x] Click-to-move walks the protagonist to clicked targets/ground and Command selection/box orders walk the selection; direct input cancels the order (ADR-0038).
- [x] Fix: switching modes no longer interrupts a walking order — click-move orders survive the Observer -> Embodied switch and keep walking to arrival; only WASD/jump/attack cancels (mouse look does not, since the cursor-grab change emits synthetic motion) (ADR-0038).
- [x] World streaming center follows the unlocked top-down focus (ADR-0038).
- [ ] Spell aiming grammar by mode: Embodied aims along the camera/character line (crosshair with pitch; projectile and facing-direction ground wave, no area targeting), Observer aims with the cursor on the ground plane (directional wave, designated area, plane projectile) (ADR-0038).
- [ ] Teleport as a normal skill: Observer ground-cursor skill restricted to the visible area plus time limit; point-target mode not limited by view (auto-recorded history, single-letter names, quick UI later); teleport arrays are point-target and cost no personal spatial potential; spatial potential is spent on teleports, God mode removes the limit with no other special rules; combat tempo = no wind-up when cast mid-action in Observer, Embodied switch on arrival cancels recovery (far-slash); beacon mode retired; teleport is magic's counter to melee with view asymmetry (ADR-0038, ADR-0041, ADR-0034).
- [ ] Weapon-type camera coupling: ranged weapons enter the Aim state automatically instead of the manual `fps` auxiliary style (ADR-0038).
- [ ] Pathfinding for click-move (A*/navmesh/grid search); currently straight-line walk with obstacle sliding (ADR-0038).

## 2. Event streams (high priority)

Gameplay event-stream platform: input, character events and environment events flow as tick-stamped keyed events through operators, windows and timers; world mutation stays on the command bus (ADR-0039). Code: `ludifex-bevy/src/{stream,action}.rs`, driven by the `ludifex-bevy` fixed-tick chain.

- [x] Core runtime (first slice): typed keyed events, per-tick inbox, keyed state, tumbling/sliding/count windows, timers, operator pipeline, same-tick downstream flow and next-tick feedback (`ludifex-bevy/src/stream.rs`) (ADR-0039).
- [x] Input source normalization (first slice): raw key/mouse events -> mode-aware semantic action events -> `PlayerInput` projection, replacing `read_keyboard_mouse`; mode rename applied (`MainMode::{Embodied, Observer}`, `ControlMode::{Embodied, Command}`, `AuxMode::Aim`) (ADR-0039, ADR-0038).
- [x] Wheel input slice: `RawInput::Wheel` -> `ActionCommand::Wheel` -> `PlayerInput.wheel_steps`; camera zoom (`apply_wheel_zoom`) stays an Update presentation system reading `MouseWheel` directly (ADR-0039, ADR-0032).
- [x] Pilot migration (combat actions): `CombatActionOperator` runs the flying-kick/spin-kick state machine as keyed stream state with tick timers; `LudifexAction` is the ECS mirror written by the stream sink; `drive_actions`/`read_mouse_wheel` removed; scene switches reset stream state via `LudifexStream::reset` (ADR-0032, ADR-0039).
- [ ] Sinks and state ownership: sinks mutate the world via command envelopes; gameplay state lives in keyed stream state and ECS mirrors it for presentation/physics (ADR-0039).
- [x] Stream vocabulary and sink bridge: `crates/ludifex-bevy/src/vocabulary.rs` (keys, raw/pointer sources, commands, move/stat domain events, outputs); `StreamOutbox` + `stream_bridge` maps outputs to ECS mirrors, `LudifexStats` and Bevy `DomainEvent` messages; combat actions emit `MoveStarted`/`MoveEnded` and pilot `StatChanged` (rage +10 on spin kick); world-mutation command envelopes still pending (ADR-0039 item 12).
- [x] Pointer source + `MoveTo`/`Select` commands: app `selection.rs` is sensor/UI only (raycast + drag box, pushes `PointerObservation` into the stream queue); `PointerBindingOperator` binds mode-aware `Select`/`MoveTo`; bridge writes console selection, `ClickMoveTarget` and `CharacterMoveOrders` (ADR-0039 items 12–13).
- [x] Locomotion slice 1: protagonist click-move order owned by `ClickMoveOperator` (keyed state; `MoveTo` sets, direct Embodied input cancels, arrival finishes using the protagonist position snapshot), emitting `WalkOrder` move events and a `MoveOrder` mirror written to `ClickMoveTarget` (ADR-0039).
- [x] Locomotion migration: `drive_player` removed from ECS; `LocomotionOperator` owns position/yaw/pitch, action buffer, timers (dash/side/slide/jump buffer/crawl/climb), click-move order and gravity/landing state on the fixed tick, calling engine physics through the `PhysicsWorld` trait (`BevyPhysics` adapter); emits `LocomotionMirror` to Transform/PlayerLocomotion/ChunkVisibility, `MoveStarted`/`MoveEnded` for Dash/SideStep/Slide/Crawl/Air/Climb/WalkOrder, and the stats operator emits `StatChanged` (rage pilot) (ADR-0039).
- [ ] Spells and elements migration (ADR-0036, ADR-0038) on top of the action pilot (ADR-0039).
- [ ] Extension registration: modules/content packs register operators and streams; cross-process logic extensions bridge via command envelopes/stream frames (ADR-0039).
- [x] Golden event-trace tests (`crates/ludifex-bevy/tests/stream.rs`): deterministic runtime harness with physics stub, pointer selection/move-order traces, locked observer click, combat + locomotion move/stat trace and reset semantics (ADR-0039).
- [ ] Performance and verification: batching, static operator graph, typed buffers; per-tick cost measurements (ADR-0039).

## 3. Actions (spells, melee)

Combat and movement: spells (element magic) and melee/action moves. Code: `ludifex-bevy` action/locomotion; rulings ADR-0030, ADR-0032, ADR-0035, ADR-0036, ADR-0037.

### Spells
- [ ] Element magic implementation: combat attributes, qi, four elements, mixed spells and per-spell element recipes, per-element slots capped by field activity, affinity and proficiency, no class table (ADR-0036).
- [ ] Spell aiming kinds wired to the per-mode aiming grammar (ADR-0038).

### Melee and movement
- [x] Action system first slice: state-derived flying kick, wheel steering/spin kick and leg clash, with `PlayerInput.wheel_steps` as a first-class input (ADR-0032).
- [x] Melee lock and qi-track duel (ADR-0030).
- [x] Locomotion: walk/run/jump/dash/side-step/slide/crawl/climb with double-tap and buffer timers; Embodied wheel is the leg action input and no longer zooms (ADR-0032, ADR-0038). Climbing applies to tree trunks/canopy only; built walls, enclosures, roofs and streamed buildings block without being climbable.
- [ ] Combat hit detection split (ADR-0042): fixed-tick ECS sensors emit geometry observations (`LegContactObserved`/`RayHit`/`ProjectileContact`) into the stream inbox; keyed stream operators judge melee `Cancel/Bounce/Hit` (calling pure `resolve_leg_clash`), shooting hitscan/projectile lifecycle, iframes/cooldowns/costs and damage; no hit judgement or health writes in ECS/app; teleport curtain blocking moves into stream rules.
- [ ] Combat teleport implementation: spatial potential accounting, point-target view exception and single-letter history names, no-wind-up mid-action cast in Observer, arrival Embodied switch cancelling recovery; stream shape = one `Command::TeleportCast` carrying `windup_ticks`/`recovery_ticks`, keyed `TeleportOperator` with internal phases, `TeleportArrived` source observation, `TeleportMirror` + phase messages, teleport no longer resets the action state; beacon mode retired (ADR-0041, ADR-0035 superseded).
- [ ] Canopy cushion and rebound: solid bounce surfaces from all sides, chained rebounds rise higher, lateral rebound; rebound math is game-feel tuned and need not obey strict physics (ADR-0037, not implemented).
- [ ] Remaining action-system slices beyond the first slice (ADR-0032).

## 4. Building (建造)

Player-built structures and terrain editing, from plans to persisted stage inputs. Code: `crates/ludifex-app/src/{build,build_kind,build_wall,build_enclosure,build_roof}.rs`; ruling ADR-0028.

- [x] Build (建造) is the Observer auxiliary mode: `B` opens the radial, `Ctrl+B` edits terrain, `Esc` exits, and brushes are disabled in top-down modes (ADR-0038).
- [x] Dynamic build kinds: `BuildRegistry` of `BuildKind` factories with stage-typed plans (wall / fence Curve/Frame/Volume/Filled, enclosure Outline/Frame/Hollow/Hollowed, select Empty/Box, roof Base/Frame/Volume/Filled with ridge length, height and thickness) (ADR-0028). Build thickness controls all use the wheel with wheel-up = thicker.
- [x] Staged building user data: per-stage inputs (`StagedBuildingInputs`) persist and plans rebuild geometry/colliders on load (ADR-0034).
- [x] Ground tools, Blender-style 1 px wireframe, ground-projected cross and box tools; personal markers and scene buildings both persist (ADR-0023, ADR-0028, ADR-0034).
- [x] Teleport arrays as special buildings with pad-plus-posts geometry and `array add|list|remove|teleport` commands (ADR-0034).
- [ ] Teleport arrays become gameplay objects with build cost, activation/charge and fixed anchors (ADR-0038).
- [ ] Decoration stage inputs exist as empty placeholders; decorations are not built yet (ADR-0034).
- [ ] Blueprint vs instant and module vs free building flows are designed in the wiki but not implemented (wiki `game-design-logic.md`).

## 5. Input

How keyboard, mouse and wheel reach the game: bindings, capture, hotkeys and cursor. Code: `ludifex-bevy` `PlayerInput`, `read_keyboard_mouse`, `LudifexInputMap`; rulings ADR-0010, ADR-0032, ADR-0038.

- [x] Keyboard/mouse player input and voxel picking (WASD, mouse look, jump/crouch, LMB/RMB tools) (Phase 14).
- [x] Input capture (`LudifexInputCapture`) blocks world input while console/help overlays are open (ADR-0010).
- [x] Mode hotkeys and pointer handling: Tab Embodied <-> Observer, Esc exits auxiliary mode, V Observer lock, per-mode cursor shapes (ADR-0038).
- [x] Unified mode state machine: `LudifexModes::apply(ModeTransition)` is the single transition entry with guards and `ModeChange`; app `mode_control.rs` is the single mode-key translator (Tab/Esc/V/B/Ctrl+B) including the Build auxiliary; modes classify input and stay outside the gameplay stream; the sword-and-spell two-channel play pattern is named Duet (双重奏) (ADR-0040).
- [x] Main-mode round trip (Tab twice) changes nothing: aux lists are parked/restored per main mode (`aux_by_main`), Build editor state is suspended and resumed (systems gated by `build_active`), explicit Esc/aux command is the only clear, lock/view state (view_distance, topdown orbit, focus, per-mode selection) is preserved (ADR-0040).
- [x] Wheel as a first-class two-direction input feeding the action system and Observer camera zoom (ADR-0032, ADR-0038).
- [x] Per-mode virtual-keyboard HUD lists only the valid keys with keycaps (ADR-0024, revised by ADR-0038).
- [ ] Complete the leg-action wheel wiring in Embodied beyond the first slice (ADR-0032).

## 6. UI

On-screen UI: help, console, HUD, panels and overlays. Code: `crates/ludifex-app/src/{ui,hud_keys,asset_mode}.rs`; rulings ADR-0010, ADR-0025.

- [x] Help overlay with config tabs and a command console (ADR-0010).
- [x] God-only asset management panel with amiibo-style asset drops (ADR-0025).
- [x] Full-window viewport frame and removal of the old top-centre lock HUD (ADR-0038).
- [ ] Spell aiming UI: Embodied crosshair aim, Observer ground direction line and area ring previews (ADR-0038).
- [ ] UI unification and Chinese/English wording sync across camera tab, help text and mode wording (ADR-0038).
- [ ] Unique, concise, high-performance design language: one distinctive, unified design and visual language for the UI; HUD prefers abstract icons over text labels — the earlier four-layer lock glyphs (crosshair, square, circle, wings, procedural SDF icons) are the reference example (the lock HUD itself was removed, the icon language can be reused).
- [ ] HUD/help shows the official terms (代入/旁观/瞄准/指挥/建造); needs a bundled CJK font because Bevy's default font has no CJK glyphs.

## 7. Vegetation

Procedural plants and trees from scatter to canopy platforms and destruction; canopy rebound is still pending. Code: `crates/ludifex-app/src/{canopy,tree_lifecycle,grass}.rs`, `crates/ludifex-world/src/heightmap.rs`; rulings ADR-0026, ADR-0027, ADR-0029, ADR-0031, ADR-0037.

- [x] Heightfield vegetation scatter by moisture/sun/slope (reeds, willow, broadleaf, conifer, fern, flower, grass tuft) (Phase 16).
- [x] Tall hiding grass and tree felling destruction (ADR-0029).
- [x] Tree canopy as interactive plank platforms with tier floors, leaf-layer BSP split and LOD (ADR-0026, ADR-0027).
- [x] Tree defense modes: omni-directional default and directional defensive trees (ADR-0031).
- [ ] Canopy cushion and rebound (ADR-0037, not implemented; game-feel formulas allowed, not strict physics).

## 8. Performance

Streaming, visibility and startup costs; GPU timing still unmeasured. Code: `ludifex-world` heightmap/streaming, `ludifex-bevy` visibility; rulings ADR-0007, ADR-0033.

- [x] Chunk visibility, distance culling, HLOD proxies, greedy meshing and shared mesh handles (ADR-0007).
- [x] 2 km map streaming fixes: candidate chunks around the streaming focus, per-chunk deterministic scatter, progressive chunk generation (ADR-0033, ADR-0034).
- [x] Startup cost profile: world startup ~5.4 s on one compute thread dominated by `HeightMap::large` in debug, window at ~6.8 s, full scene at ~13.6 s (analysis).
- [ ] Startup time optimization: cache or optimize heightfield generation (the world scene file is 43 bytes until sculpted/applied).
- [ ] GPU frame timing and draw-call counters are measured headlessly only; first profiled build pending (ADR-0007).

## 9. Extensions

Content packs and logic extensions that plug into the engine command bus. Rulings ADR-0001, ADR-0006.

- [x] Module manifests, selection resolution and kernel schedule sets (ADR-0006).
- [x] Versioned command envelope on the journal wire and the command bus as the only mutation API (ADR-0002, Phase 9a).
- [x] Scoped rule sources, field/tag queries and the reaction table (ADR-0002, Phase 9b).
- [x] Wasm logic extension host with per-tick fuel limits and the shared content-pack contract (Phase 9c).
- [x] Induction-shaped resident child logic host (Phase 18).
- [ ] Per-tick timeout/epoch budget and replacing the JSON-line subset with the async `induction-host` crate (Phase 18.4).

## 10. Parametric modeling

The geometry authoring kernel: op IR, operator forest, evaluator, glTF bridge and parametric generators. Crates `ludifex-{op,kernel,eval,store,world,ext,blender}`; rulings ADR-0002, ADR-0003, ADR-0004, ADR-0005, ADR-0023.

- [x] Op IR, operator DAG with subtree hashes and the evaluator cache keyed by hash x kernel version (ADR-0002, ADR-0004).
- [x] Kernel op set and geometry backend seam; the mesh backend on boolmesh covers booleans and authoring ops (ADR-0005).
- [x] Operator forest, item trees and four root origins with reference strength and chunk deltas (ADR-0003).
- [x] glTF import with anchor extras and publish migration/drop records (Phase 8).
- [x] Parametric generator modeling and staged structured input; creature spec generator for mannequins/animals and humanoid triangle budget (ADR-0023, ADR-0021, ADR-0022).
- [x] CC0 wooden mannequin GLB, procedural mannequin/humanoid/deer and low-poly models (ADR-0018, ADR-0019, ADR-0020, ADR-0016).
- [ ] B-rep kernels are deferred until exact curved surfaces or CAD import are needed (ADR-0005).

## 11. Characters / Modeling

Characters and their visual modeling, procedural by default like trees. Code: `crates/ludifex-app/src/{creature,wooden,humanoid,mannequin,lowpoly}.rs`; rulings ADR-0018, ADR-0019, ADR-0020, ADR-0021, ADR-0022, ADR-0023, ADR-0034.

- [x] The protagonist currently uses the 2.7k wooden mannequin GLB as a placeholder; the 27k tier is removed and the 1k comparison stays in camp (ADR-0034).
- [x] Procedural low-poly models and a data-driven creature spec generator (mannequin, deer, humanoid triangle budget) (ADR-0016, ADR-0021, ADR-0022).
- [ ] The final protagonist is not necessarily a mannequin — the mannequin is only a placeholder; like trees, the final character should have its own distinctive modeling style (a dedicated procedural/style generator).

## 12. Other open items

Cross-cutting leftovers that do not fit a theme.

- [x] Terrain chunk names fixed as `terrain/<x>/<z>` (ADR-0008).
- [ ] Reference naming: anchor names are stable ids across republish (ADR-0008).
- [ ] Scene persistence beyond built user data: infinite map and journal/voxel persistence pending (ADR-0033).
- [ ] `PointerMode::Shoot` (the `cursor shoot` crosshair) naming still uses the retired mode name; rename or fold into the per-mode cursor rules.

## 13. Ideas (design-note index)

Uncommitted ideas and open design questions; index only, details stay in the linked note.

- Teleport energy and modes: standing still accumulates "spatial potential energy" spent on teleports; the exact value is hidden from the player; teleport arrays are point-target and cost no personal spatial potential; God mode removes the limit and has no other special teleport rules; point-target mode is not view-limited, auto-records arrival history, single-letter names with a quick-action UI later (ADR-0041; wiki `game-teleport-markers-and-build-data.md`).
- Bounded progression: leveling is an auxiliary module with a cap (10 levels is reasonable); reject infinite leveling and unbounded number growth — the first principle is fun, not addiction; runaway numbers are hard to balance and break the player's mental model (wiki `game-design-logic.md` 平衡).
- Home-field advantage extension: range buff items refuelled by energy buildings become permanent, and energy buildings can be networked (wiki `game-design-logic.md` 核心玩法框架).
- Map structure: region grid on the map with personal level (per-chunk levels); ideas: glider gameplay, contour map (wiki `game-design-logic.md` 核心玩法框架).
- Core gameplay framework (wiki `game-design-logic.md` 核心玩法框架): spells (global levels) and martial arts are combat abilities; teleport is neither — it has its own spatial-potential-energy system; summon skills are barracks/RTS gameplay; attributes have levels and each level grants reallocatable attribute points; player level is independent per small map chunk (cap 10); home-field advantage is mainly about buildings plus the local level: a defender who has played in their chunk is leveled while an arriving attacker starts at level 1, encouraging players to clear monsters in their own region so outsiders cannot level up there; terrain knowledge is the player's own understanding; vision is fair, local advantage comes from terrain.
- Open world design questions (wiki `open-world-arpg-design.md` §待定): bridge capacity and rebuild ownership; reclamation minimum island size and enclave rules; building debris rules; naval restriction tiers; monster-island contribution formula; spawn-point rewards; defeat rule tiers; plain defense cost curve; stardust transferability; island movement energy curve; how intelligence is shown; contact-width formula; wall-hit recovery frames; stealth/probe ratios.
- Technical open items (same §待定): era thresholds and server-merge order; world pack format; terrain chunk storage tiers; physics tick vs batch-commit boundary.
- Operations open items (same §待定): federation asset boundary (copyable vs unique); chain form (registry only vs token); final gameplay form.
- Later direction notes (wiki `game-design-logic.md` 后续方向): deepen the shooting/mode work first, then vegetation, UI, asset management.
