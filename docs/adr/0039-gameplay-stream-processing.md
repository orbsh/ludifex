# 0039 — Gameplay stream processing: keyed events, operators and tick windows

Status: Accepted 2027-01-02 (design ruling; landed: runtime core, input/pointer normalization, wheel, combat-action pilot, vocabulary + StreamBridge, locomotion operator)

## Context

Gameplay interactions grow combinatorially: mixed Embodied/Observer modes (ADR-0038), fighting moves (ADR-0032), qi and element magic (ADR-0036), combat teleport (ADR-0035), statuses and buffs. Input reading is scattered across `read_keyboard_mouse`, UI key handling, build hotkeys, selection and the console; time logic is hand-written in locomotion and action timers (`dash_timer`, `side_timer`, `slide_timer`, buffer, action state). Every new mechanic adds ad-hoc timers, counters and branches that are hard to modify and duplicate each other. Extension is a core capability of the game, so the gameplay layer should be composed of reusable stream operators rather than bespoke state machines.

## Decision

1. **Adopt stream processing as the gameplay platform layer** (design option B): a simple, deterministic, tick-based event stream runtime owned by the engine; extensibility is the reason it exists. It is not a full Flink: no watermarks, event-time disorder handling, distributed state backends or checkpointing.
2. **Events are keyed records stamped with the fixed tick.** The tick is event time; windows and timers are measured in ticks (tumbling/sliding/count windows, per-key timers); bounded drain per tick so feedback loops cannot run away.
3. **Operators** consume typed sources and produce typed sinks: map/filter, stateful, keyed-state, window, timer and join operators. A simple event can have its own small operator ("jump" being an operator is fine and cheap). A cohesive per-character state machine (e.g. a fighting style) stays cohesive inside one stateful operator; external interaction between systems goes through events.
4. **Input is an event source.** Raw device events are mapped through a mode/context-aware binding table into semantic action-command events; gameplay systems never read keys directly.
5. **World mutation stays on the command bus.** Stream sinks emit world commands (envelopes, authority, journal); gameplay state lives in stream keyed state (or inside an operator's state machine) and ECS components are presentation/physics proxies. There is no second mutation path and no split source of truth.
6. **Determinism and inspection.** Operators are deterministic functions of (state, events, tick); an event trace makes behaviour computable from the model. Tests default to golden event-trace scenarios (feed ticks of events, assert outputs/state) rather than bespoke harnesses.
7. **Performance stance.** Batching per tick, typed lanes and a static operator graph (dispatch per batch, not per event; no per-event heap allocation or `dyn Any`) keep the cost bounded; a roughly 1–2x gameplay-layer cost against direct calls is accepted because hand-written duplicated logic is not actually faster. Numbers are captured later.
8. **Extension.** Modules/content packs can register operators and streams (module trait/pack contract); cross-process logic extensions bridge through command envelopes/stream frames later.
9. **ECS integration is a one-way bridge in four stages, not two sources of truth.**
   - ECS is sensors plus physics and presentation. Fixed-tick source systems collect raw input and world observations (collision overlaps, ground contact, area enter/leave, teleport arrival, hazards) and push keyed events stamped with tick T into the stream inbox.
   - The stream runtime runs once per fixed tick between the sources and the kernel Apply stage; it consumes the tick-T inbox, evaluates operators/windows/timers in deterministic order and updates keyed state.
   - Sinks drain outputs: world mutations become command envelopes through the existing command bus (Emit -> Apply -> Publish); gameplay-state projections are written into ECS mirror components/resources; one-shot reactions become Bevy messages for VFX/SFX/UI.
   - Keys are stable gameplay ids (character id / world / area), not Bevy `Entity`; keyed state survives entity respawn and chunk unload, and the ECS entity carries a mirror key component.
   - Gameplay state has one owner (stream keyed state or an operator's state machine); ECS mirror components are read-only projections written only by bridge systems; ECS systems never write gameplay fields directly.
   - Tick order per fixed tick: sources gather -> stream tick -> command bus Apply -> projection/presentation sinks. Events emitted during tick T may flow to downstream operators in the same tick in topological order; feedback goes to tick T+1 (no unbounded same-tick cascade). Gameplay systems migrate from `Update` to the fixed tick; camera smoothing, animation, rendering and UI stay in `Update` reading mirrors with interpolation.
10. **Tick is the only batch boundary; intra-tick batching, grouping and pruning are allowed.**
    - Stream ticks coincide with ECS fixed ticks; each tick hands the runtime one batch (raw input queue + ECS observations + due timers + feedback). Operators run once per batch, not once per event.
    - Inside a tick the runtime may sort/partition events by stream type and key, fetch keyed state once per key group, coalesce only idempotent updates (last-writer-wins projection fields, repeated modifier updates), and never coalesce edge/trigger events (a press and release in the same tick still produce their edges).
    - Operators declare which input streams they consume, so the runtime can skip operators with no input events and no due timers this tick (dirty propagation) and prune closed/expired window entries.
    - Optimizations must preserve observable semantics: same events, same relative order class, same outputs; the tick batch is the unit of determinism.

11. **Shared preconditions are derived state, not per-action windows.**
    - A precondition such as "a dash just happened" is one derived value owned by a single operator: e.g. a `DashWindow` keyed state storing the dash tick or expiry timer, updated once from `DashStarted` events. Slide, ram and long jump consume the same derived state and apply their own guards/thresholds as read parameters; they do not each declare a sliding window over the same event stream.
    - A sliding/tumbling/count window is used only when an aggregate over multiple events is needed; a simple "within N ticks" precondition is a keyed last-seen tick or expiry timer, which is cheaper and avoids duplicate state.
    - A distinct aggregate computation (different source, filter or aggregate function) is its own named operator shared by all its consumers. When several actions are eligible in the same tick, conflicting actions resolve by deterministic precedence.


12. **Vocabulary is explicit on both sides; ECS is a sink of typed outbound events, not a peer authority.**
    - The stream owns one fixed vocabulary: inbound sources, mode-aware binding commands, gameplay moves, and domain state changes. Every event is `(tick, key, payload)` defined as enums/records in one vocabulary module, never strings or `Any`.
      - **In (sources):** raw device events (`KeyDown`, `KeyUp`, `MouseMotion`, `Wheel`, pointer button/move) and scene observations (grounded/airborne, contact, area enter/leave, teleport arrival, damage/hazards, build completion — added as fixed-tick source systems).
      - **Commands (binding):** what a physical input resolves to under the current mode and keymap. The keymap is rebindable data; the mode picks the mapping, so the same key can resolve to different commands or to none (`WASD` = `MoveIntent` in Embodied, while movement in Observer is ordered by pointer click; `WASD` in the unlocked Command state is camera pan, not a gameplay command). Examples: `MoveIntent{axis}`, `MoveTo{point}`, `Select{target, additive}`, `Look{delta}`, `Jump`, `Crouch`, `Dash`, `Attack`, `Steer{steps}`, later `Cast{spell, aim}`.
      - **Moves:** stateful operators combine commands with keyed protagonist state and emit move events: `MoveStarted{key, move, params}`, `MoveEnded{key, move, reason}` (e.g. flying kick into spin kick). Moves are ordinary keyed events so hit detection, cooldowns and shared preconditions observe the same vocabulary.
      - **State changes:** gameplay stats live in keyed stream state; operators emit semantic deltas such as `StatChanged{key, stat, delta, value}` (e.g. rage +10). Move events and stat deltas are the abstract semantic layer ECS/UI observe: ECS computes neither moves nor stats.
    - **Outbound sink bridge:** one dedicated bridge component/system (`StreamBridge`) owns the event→ECS mapping: input projection → `PlayerInput` frame latch; action mirror → `LudifexAction`; domain events → ECS mirror component/resource plus Bevy messages for UI/animation/VFX/audio; world mutations → command envelopes through the kernel Apply stage. UI and gameplay ECS systems read only mirrors and typed messages from the bridge, never internal operator events.
    - **One owner:** gameplay state lives in stream keyed/operator state; ECS mirrors are written only by the bridge. ECS may feed facts back to the stream only as source events (or the per-tick env snapshot for presentation-side facts such as camera rig/capture), never as gameplay truth.
    - **Current status:** raw device source, pointer click/selection binding, input projection, locomotion operator/timers, combat-action operator, move events, stats vocabulary and the `StreamBridge` mirrors are landed; `drive_player` is removed from ECS. World-mutation command envelopes from sinks remain to be wired.

13. **Engine frontends are adapters over the same stream core; parametric modeling sits in the model core, not in StreamBridge.**
    - The stream runtime, vocabulary, operators and the world/model layers are engine-neutral. A frontend (Bevy, Unreal, ...) is an adapter crate providing: fixed-tick source systems (input and scene observations), StreamBridge mappings (mirrors, typed messages, command envelopes through the kernel), presentation (render, animation, VFX, audio, UI) and physics stepping as a service. Swapping frontends replaces that adapter crate, not just one bridge component; the stream core and vocabulary stay.
    - Current gap: `stream.rs` lives in `ludifex-bevy` and uses Bevy input types (`KeyCode`, `MouseMotion`, `MouseWheel`, Bevy resources). Before a second frontend it moves to an engine-neutral crate with engine-specific raw-input adapters and Bevy/Unreal bridges on top. The op/kernel/eval/world/store crates are already engine-neutral.
    - Two frontends over one core are intended: a Bevy frontend for the standard/lightweight client and an Unreal frontend for AAA rendering. Gameplay authority, tick, stream state and world state stay in the core; Unreal supplies rendering, input and physics/sensor observations, which return to the stream only as source events. Tick alignment, input latency and deterministic replay across a process boundary are adapter obligations to measure, not assumptions.
    - Parametric modeling is not part of StreamBridge. Model data, op IR, operator forest, evaluation/cache, geometry kernels and generators live in the modeling/core crates; the stream carries commands/events (and may emit command envelopes) that trigger model edits, while evaluated geometry reaches frontends through geometry/mesh backend adapters, not through the gameplay stream bridge.

14. **Mode switching and camera state stay module-local, outside the stream.** Mode transitions go through the unified mode state machine (`LudifexModes::apply`, driven by the app `mode_control` module; ADR-0040), not through stream events; Observer camera zoom/orbit (Alt+wheel, Alt+mouse) mutate the module-local `LudifexCamera` resource. Neither is a stream event. The stream only reads the current mode/camera rig/capture as the per-tick `StreamEnv` snapshot to choose bindings and gates, and raw modifier input claimed by the camera is filtered out before entering the stream queue (e.g. Alt+wheel in Observer never becomes a `Steer` command).

## Why not

- *Keep hand-written state machines and timers everywhere*: the interactions (modes x spells x elements x combat) make duplicated ad-hoc code unmaintainable and hard to change; windows and aggregation should be expressed once.
- *Full Flink*: watermarks, event-time disorder, checkpointing and distributed operators are unnecessary in a single deterministic fixed-tick loop; only the useful core (keyed events, operators, windows, timers) is adopted.
- *Event layer as a second mutation path*: bypassing the command bus/envelopes breaks authority, journaling and determinism; sinks must emit commands instead.
- *Split gameplay state between streams and ECS*: two sources of truth make debugging and replay ambiguous; gameplay state lives in keyed stream state, ECS mirrors it.

## Consequences

- New stream runtime module driven by the fixed tick; input normalization migrates there; existing ad-hoc timers (dash/side/slide/buffer, action state) migrate incrementally.
- Pilot slices: (1) input -> action events, (2) a fighting/combat vertical slice as operators/windows, (3) spells and element interactions.
- ECS bridge systems: fixed-tick event sources, the stream-tick system, command sinks (via the existing command bus) and mirror-component projections; gameplay systems currently in `Update` (`read_keyboard_mouse`, `drive_player`, `drive_actions`, timers) move to the fixed tick while frame-local systems stay in `Update`.
- Tests become event-trace scenarios in addition to existing unit tests.
- Numbers to capture: gameplay-layer cost per tick vs direct calls, per-event allocations, operator count per combat scenario.
