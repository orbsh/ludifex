# 0041 — Teleport targeting modes, spatial potential and combat tempo (beacon retired)

Status: Accepted 2027-01-03 (design ruling; implementation pending — only the Observer ground-cursor teleport is implemented)

## Context

ADR-0035 proposed a beacon anchor (flying-raijin shape) as the main combat teleport: throw a beacon, stick it to a surface or enemy, then teleport onto it with an arrival warning timeline and mark bookkeeping. Since then the Observer ground-cursor teleport skill landed (ADR-0038) and modes became pure input classification with the Duet rhythm (ADR-0040). That opens a different combat-teleport answer built from mode switching and a shared spatial-potential resource instead of a beacon entity, and leaves the role of fixed-point teleport (markers, teleport arrays) to state explicitly.

## Decision

1. **Beacon mode (flying-raijin) is retired.** The beacon anchor mechanism of ADR-0035 (thrown beacon, hand-touched marks, stick-to-enemy, three-mark FIFO cap, arrival warning timeline, perfect-trigger window) is no longer enabled. ADR-0035 is superseded for the combat teleport mechanism.
2. **Combat teleport works through mode rhythm (Duet), not a beacon.**
   - Switching to Observer while the current action has not finished and teleporting then has **no wind-up**: the Observer input classification accepts the teleport cast mid-action without a wind-up phase.
   - On arrival, switching to Embodied **cancels the recovery (后摇) animation** and enters the attack-ready state immediately, so an arrival can flow straight into the next attack.
   - Played fast enough this yields the far-slash: the blade falls while the character appears in front of the opponent. Teleporting still requires spatial potential (item 3).
   - This resolves the problem the beacon was introduced for: combat use of teleport comes from the tempo of switching input channels, not from a launched anchor.
3. **Spatial potential energy (空间势能) is the cost of teleport.** Standing still accumulates it, teleports spend it, and the exact value is hidden from the player (standing still becomes a tactical action rather than a passive state). God mode cancels the spatial-potential restriction (unlimited); God mode has no other special teleport behaviour.
4. **Point-target mode (定点模式).** Teleport has a point-target mode that is not restricted by the visible area (view field). Every arrival point is automatically recorded into history; a point can be saved under a single-letter name (a dedicated quick-action UI is to be added later). Teleport arrays (传送阵) are also point-target teleports and consume no personal spatial potential.
5. **Existing editor teleport tools remain.** Personal markers, built teleport arrays and God-mode airdrop stay as implemented (ADR-0034); their play role follows this ruling: arrays are point-target and free of personal spatial potential, and God mode's only teleport privilege is unlimited spatial potential.
6. **Stream handling (design, unimplemented): one teleport cast command carries both timers, and phases stay inside one keyed operator.**
   - Vocabulary: binding emits one `Command::TeleportCast { target: [f32; 3], grounded: bool, windup_ticks: u32, recovery_ticks: u32 }`; values are content data in ticks at 64 Hz. The effective wind-up is zeroed at the cast tick when `env.main_mode == Observer` and the character's action is still active (derived `action_active` keyed fact maintained from `MoveStarted`/`MoveEnded`, ADR-0039 item 11). Displacement remains the separate world command `Command::Teleport { feet, grounded }`, emitted by the operator at the end of the wind-up phase to `LocomotionOperator`; the cast command and the displacement command are not merged.
   - `TeleportOperator` (keyed by character) owns `Idle -> Windup{remaining} -> Transit -> Recovery{remaining} -> Idle`. The loading wait is an engine source observation `TeleportArrived` (ADR-0039 item 9): it only starts the recovery phase, is not part of either timer and is not a second teleport event. Recovery counts `recovery_ticks`; every tick it reads `env.main_mode`, and the first Embodied tick cancels the remaining recovery (attack gate opens in the same tick; `TeleportOperator` runs before `CombatActionOperator` in the tick order). Under Observer the recovery runs to zero.
   - Mode switching stays outside the stream: there is no `ModeChanged` event. The no-wind-up rule and the recovery cancel are pure reads of the per-tick `StreamEnv` snapshot, which golden traces record for deterministic replay.
   - Teleport does not reset `CombatActionOperator`'s `ActionMachine`; the current reset on `Command::Teleport` is removed in implementation. The ongoing action keeps counting and can resolve at the destination, while the recovery gate blocks new attacks until recovery finishes or is cancelled.
   - Presentation observes phases without splitting the stream event: a per-tick `TeleportMirror { phase, remaining_ticks, windup_ticks, recovery_ticks }` in ECS plus one-shot phase-transition messages (`TeleportStarted`, `TeleportArrived`, `TeleportEnded { reason: Finished | Cancelled }`) projected by the bridge.

## Why not

- *Keep the beacon anchor as the main combat teleport*: it needs a thrown projectile, mark bookkeeping, stick-to-surface/enemy attachment, a warning timeline and a counterplay list to reproduce a tempo interaction that the Duet mode switches already provide; the beacon was solving the previously missing combat application, which this ruling answers directly.
- *Restrict point-target mode by the visible area*: named points, recorded history and teleport arrays are anchors outside the current camera view; restricting them by the visible area would make them unusable as travel points.
- *Give God mode additional teleport rules*: the editor privilege is already the removal of the spatial-potential cost; extra God-only teleport behaviour would fork the rules for no gameplay gain.
- *Split teleport into two stream events (departure and arrival), each carrying its own timer*: that exposes the operator's internal phases as vocabulary and duplicates transitions; one cast event with `windup_ticks` and `recovery_ticks` plus operator-internal phases is smaller. Only arrival readiness needs a separate source observation, because chunk loading is external rather than a gameplay half.

## Consequences

- A design ruling only: the current implementation (Observer `T` ground-cursor skill, markers/arrays/airdrop, God airdrop) is unchanged. Spatial potential accounting, history single-letter saving, the no-wind-up mid-action cast, the arrival recovery cancel, the point-target view exception, and the stream shape above (`Command::TeleportCast` with both timers, `TeleportOperator`, `TeleportArrived` source observation, `TeleportMirror`, phase messages, removal of the action reset on teleport) are pending.
- ADR-0035 is superseded for the combat teleport mechanism; ADR-0038's teleport distance ruling is amended so the point-target mode is not limited by the visible area (the ground-cursor skill's limits remain content data under ADR-0041).
- The Duet selling point (README) now includes the teleport tempo: switch to Observer before the action ends to teleport without wind-up, switch back to Embodied on arrival to cancel recovery and attack immediately.
