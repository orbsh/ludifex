# 0039 — Gameplay stream processing: keyed events, operators and tick windows

Status: Accepted 2027-01-02 (design ruling; implementation pending)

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

## Why not

- *Keep hand-written state machines and timers everywhere*: the interactions (modes x spells x elements x combat) make duplicated ad-hoc code unmaintainable and hard to change; windows and aggregation should be expressed once.
- *Full Flink*: watermarks, event-time disorder, checkpointing and distributed operators are unnecessary in a single deterministic fixed-tick loop; only the useful core (keyed events, operators, windows, timers) is adopted.
- *Event layer as a second mutation path*: bypassing the command bus/envelopes breaks authority, journaling and determinism; sinks must emit commands instead.
- *Split gameplay state between streams and ECS*: two sources of truth make debugging and replay ambiguous; gameplay state lives in keyed stream state, ECS mirrors it.

## Consequences

- New stream runtime module driven by the fixed tick; input normalization migrates there; existing ad-hoc timers (dash/side/slide/buffer, action state) migrate incrementally.
- Pilot slices: (1) input -> action events, (2) a fighting/combat vertical slice as operators/windows, (3) spells and element interactions.
- Tests become event-trace scenarios in addition to existing unit tests.
- Numbers to capture: gameplay-layer cost per tick vs direct calls, per-event allocations, operator count per combat scenario.
