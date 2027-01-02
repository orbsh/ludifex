//! Tick-based gameplay stream processing (ADR-0039).
//!
//! A small deterministic stream runtime: keyed, tick-stamped events flow
//! through operators (with keyed state, timers and windows); sinks project
//! results back into ECS resources/components or emit commands.
//!
//! Slices: raw device input (keys, mouse, wheel) is an event source;
//! `InputNormalizationOperator` maps it through the active mode into semantic
//! action events, `InputProjectionOperator` projects them into `PlayerInput`,
//! and `CombatActionOperator` runs the combat action state machine (keyed
//! state, tick timers) with `LudifexAction` as its ECS mirror.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::input::ButtonInput;
use bevy::input::mouse::{MouseButton, MouseMotion, MouseWheel};
use bevy::prelude::*;
use ludifex_ext::Tick;

use crate::action::{
    ActionState, FLYING_KICK_TIME, LudifexAction, SPIN_KICK_ENTRY_MIN_REMAINING, SPIN_KICK_SPEED,
    SPIN_KICK_TIME,
};
use crate::{
    CameraRig, CharacterMoveOrders, ClickMoveTarget, ControlMode, LudifexCamera, LudifexCharacters,
    LudifexConsole, LudifexInputCapture, LudifexInputMap, LudifexPlayer, LudifexStats, MoveAction,
    PlayerInput, PlayerLocomotion,
};

use crate::vocabulary::{
    Command, DomainEvent, InputProjection, MoveEndReason, MoveId, PointerObservation, RawInput,
    StatId, StreamEvent, StreamKey, StreamOutput, StreamPayload,
};
/// Per-tick context the ECS bridge hands to the runtime (mode, camera rig,
/// overlay capture and bindings).
#[derive(Debug, Clone)]
pub struct StreamEnv {
    pub control: ControlMode,
    pub rig: CameraRig,
    pub capture: bool,
    pub invert_y: bool,
    pub right_mouse_held: bool,
    pub forward: KeyCode,
    pub back: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub up: KeyCode,
    pub attack: KeyCode,
    pub sensitivity: f32,
    /// Locomotion snapshot for the action state machine.
    pub grounded: bool,
    pub airborne: bool,
    /// Selection/command context snapshot for pointer binding.
    pub selection_locked: bool,
    pub selected: Vec<u32>,
    pub protagonist: Option<u32>,
    /// Protagonist world position snapshot (for move-order arrival checks).
    pub protagonist_position: Option<[f32; 3]>,
}

impl Default for StreamEnv {
    fn default() -> Self {
        Self {
            control: ControlMode::Embodied,
            rig: CameraRig::ThirdPerson,
            capture: false,
            invert_y: false,
            right_mouse_held: false,
            forward: KeyCode::KeyW,
            back: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            up: KeyCode::Space,
            attack: KeyCode::KeyF,
            sensitivity: 0.002,
            grounded: true,
            airborne: false,
            selection_locked: false,
            selected: Vec::new(),
            protagonist: None,
            protagonist_position: None,
        }
    }
}

/// Scheduled events that fire on a future tick.
#[derive(Debug, Default)]
pub struct TimerQueue {
    due: BTreeMap<u64, Vec<StreamEvent>>,
}

impl TimerQueue {
    pub fn schedule(&mut self, tick: u64, key: StreamKey, payload: StreamPayload) {
        self.due
            .entry(tick)
            .or_default()
            .push(StreamEvent { tick, key, payload });
    }

    pub fn take_due(&mut self, tick: u64) -> Vec<StreamEvent> {
        let due_keys: Vec<u64> = self.due.range(..=tick).map(|(due, _)| *due).collect();
        let mut ready = Vec::new();
        for due in due_keys {
            if let Some(mut events) = self.due.remove(&due) {
                for event in &mut events {
                    event.tick = tick;
                }
                ready.append(&mut events);
            }
        }
        ready
    }
}

/// Tumbling tick window: fixed-width buckets drained once closed.
#[derive(Debug)]
pub struct TumblingWindow<T> {
    width: u64,
    buckets: BTreeMap<u64, Vec<(StreamKey, T)>>,
}

impl<T> TumblingWindow<T> {
    pub fn new(width: u64) -> Self {
        Self {
            width: width.max(1),
            buckets: BTreeMap::new(),
        }
    }

    pub fn push(&mut self, tick: u64, key: StreamKey, item: T) {
        let start = tick / self.width * self.width;
        self.buckets.entry(start).or_default().push((key, item));
    }

    pub fn drain_closed(&mut self, tick: u64) -> Vec<(u64, Vec<(StreamKey, T)>)> {
        let closed: Vec<u64> = self
            .buckets
            .keys()
            .copied()
            .filter(|start| start + self.width <= tick)
            .collect();
        let mut out = Vec::new();
        for start in closed {
            if let Some(items) = self.buckets.remove(&start) {
                out.push((start, items));
            }
        }
        out
    }
}

/// Sliding tick window: windows of `width` ticks closing every `step` ticks.
#[derive(Debug)]
pub struct SlidingWindow<T> {
    width: u64,
    step: u64,
    next_end: u64,
    items: Vec<(u64, StreamKey, T)>,
}

impl<T: Clone> SlidingWindow<T> {
    pub fn new(width: u64, step: u64) -> Self {
        let width = width.max(1);
        let step = step.max(1);
        Self {
            width,
            step,
            next_end: width,
            items: Vec::new(),
        }
    }

    pub fn push(&mut self, tick: u64, key: StreamKey, item: T) {
        self.items.push((tick, key, item));
    }

    pub fn drain_closed(&mut self, tick: u64) -> Vec<(u64, Vec<(StreamKey, T)>)> {
        let mut out = Vec::new();
        while self.next_end <= tick {
            let end = self.next_end;
            let start = end.saturating_sub(self.width);
            let window: Vec<(StreamKey, T)> = self
                .items
                .iter()
                .filter(|(t, _, _)| *t >= start && *t < end)
                .map(|(_, key, item)| (*key, item.clone()))
                .collect();
            out.push((start, window));
            self.items.retain(|(t, _, _)| *t >= start);
            self.next_end += self.step;
        }
        out
    }
}

/// Per-key count window: closes every `size` items for a key.
#[derive(Debug)]
pub struct CountWindow<T> {
    size: usize,
    pending: BTreeMap<StreamKey, Vec<T>>,
}

impl<T> CountWindow<T> {
    pub fn new(size: usize) -> Self {
        Self {
            size: size.max(1),
            pending: BTreeMap::new(),
        }
    }

    pub fn push(&mut self, key: StreamKey, item: T) -> Option<Vec<T>> {
        let buffer = self.pending.entry(key).or_default();
        buffer.push(item);
        if buffer.len() >= self.size {
            self.pending.remove(&key)
        } else {
            None
        }
    }
}

/// Keyed operator state helper.
#[derive(Debug, Default)]
pub struct KeyedState<S> {
    entries: BTreeMap<StreamKey, S>,
}

impl<S: Default> KeyedState<S> {
    pub fn get_mut(&mut self, key: StreamKey) -> &mut S {
        self.entries.entry(key).or_default()
    }

    pub fn get(&self, key: StreamKey) -> Option<&S> {
        self.entries.get(&key)
    }

    pub fn remove(&mut self, key: StreamKey) {
        self.entries.remove(&key);
    }
}

pub struct OperatorContext<'a> {
    pub tick: u64,
    pub env: &'a StreamEnv,
    /// Events visible to this operator this tick: inbox + due timers +
    /// feedback delivered at this tick + earlier operators' same-tick output.
    pub events: &'a [StreamEvent],
    /// Same-tick emissions, consumed by downstream operators of this tick.
    pub same_tick: &'a mut Vec<StreamEvent>,
    /// Feedback emissions delivered on tick + 1.
    pub next_tick: &'a mut Vec<StreamEvent>,
    pub timers: &'a mut TimerQueue,
    pub outputs: &'a mut Vec<StreamOutput>,
}

pub trait Operator: Send + Sync {
    fn run(&mut self, ctx: &mut OperatorContext<'_>);
    /// Clear keyed state/windows on a scene or game reset.
    fn reset(&mut self) {}
}

/// Deterministic tick-based stream runtime: operators run in registration
/// order; same-tick emissions flow downstream in topological order; feedback
/// lands on the next tick; due timers enter the tick inbox.
#[derive(Default)]
pub struct StreamRuntime {
    operators: Vec<Box<dyn Operator>>,
    feedback: Vec<StreamEvent>,
    timers: TimerQueue,
}

impl StreamRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_operator(mut self, operator: Box<dyn Operator>) -> Self {
        self.operators.push(operator);
        self
    }

    /// Reset all operator state, pending feedback and timers (scene change).
    pub fn reset(&mut self) {
        for operator in &mut self.operators {
            operator.reset();
        }
        self.feedback.clear();
        self.timers = TimerQueue::default();
    }

    pub fn tick(&mut self, tick: u64, env: &StreamEnv, raw: Vec<RawInput>) -> Vec<StreamOutput> {
        let mut current: Vec<StreamEvent> = Vec::new();
        for input in raw {
            current.push(StreamEvent {
                tick,
                key: StreamKey::World,
                payload: StreamPayload::Raw(input),
            });
        }
        current.extend(std::mem::take(&mut self.feedback));
        current.extend(self.timers.take_due(tick));
        current.sort_by_key(|event| event.key);

        let mut outputs: Vec<StreamOutput> = Vec::new();
        for operator in &mut self.operators {
            let mut same_emit = Vec::new();
            let mut next_emit = Vec::new();
            {
                let mut ctx = OperatorContext {
                    tick,
                    env,
                    events: &current,
                    same_tick: &mut same_emit,
                    next_tick: &mut next_emit,
                    timers: &mut self.timers,
                    outputs: &mut outputs,
                };
                operator.run(&mut ctx);
            }
            for mut event in same_emit {
                event.tick = tick;
                current.push(event);
            }
            for mut event in next_emit {
                event.tick = tick + 1;
                self.feedback.push(event);
            }
        }
        outputs
    }
}

/// Input normalization operator: raw key/mouse events -> semantic action
/// events for the current mode (ADR-0039 input pilot).
#[derive(Default)]
pub struct InputNormalizationOperator {
    held: BTreeSet<KeyCode>,
}

impl Operator for InputNormalizationOperator {
    fn reset(&mut self) {
        self.held.clear();
    }

    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let env = ctx.env;
        let rotate = match env.rig {
            CameraRig::FirstPerson | CameraRig::ThirdPerson => true,
            CameraRig::TopDown => false,
            CameraRig::Free => env.right_mouse_held,
        };
        let mut jump_pressed = false;
        let mut crouch_pressed = false;
        let mut forward_pressed = false;
        let mut left_pressed = false;
        let mut right_pressed = false;
        let mut attack_pressed = false;
        let mut look = [0.0f32; 2];
        let mut wheel = 0.0f32;
        for event in ctx.events {
            match &event.payload {
                StreamPayload::Raw(RawInput::KeyDown(code)) => {
                    let fresh = self.held.insert(*code);
                    if fresh {
                        if *code == env.up {
                            jump_pressed = true;
                        }
                        if *code == KeyCode::ShiftLeft || *code == KeyCode::ShiftRight {
                            crouch_pressed = true;
                        }
                        if *code == env.forward {
                            forward_pressed = true;
                        }
                        if *code == env.left {
                            left_pressed = true;
                        }
                        if *code == env.right {
                            right_pressed = true;
                        }
                        if *code == env.attack {
                            attack_pressed = true;
                        }
                    }
                }
                StreamPayload::Raw(RawInput::KeyUp(code)) => {
                    self.held.remove(code);
                }
                StreamPayload::Raw(RawInput::MouseMotion { dx, dy }) => {
                    if rotate {
                        // Winit deltas are +right / +down.
                        look[0] -= dx * env.sensitivity;
                        let pitch = dy * env.sensitivity;
                        look[1] += if env.invert_y { pitch } else { -pitch };
                    }
                }
                StreamPayload::Raw(RawInput::Wheel { steps }) => {
                    wheel += *steps;
                }
                StreamPayload::Raw(RawInput::Pointer(_))
                | StreamPayload::Command(_)
                | StreamPayload::Domain(_) => {}
            }
        }
        if env.capture {
            return;
        }
        let command_state = env.control == ControlMode::Command;
        if command_state {
            // Command (the unlocked Observer state): WASD pans the camera, the
            // protagonist only takes click orders.
            jump_pressed = false;
            crouch_pressed = false;
            forward_pressed = false;
            left_pressed = false;
            right_pressed = false;
            attack_pressed = false;
        }
        let mut axis = [0.0f32; 3];
        if !command_state {
            if self.held.contains(&env.forward) {
                axis[2] += 1.0;
            }
            if self.held.contains(&env.back) {
                axis[2] -= 1.0;
            }
            if self.held.contains(&env.right) {
                axis[0] += 1.0;
            }
            if self.held.contains(&env.left) {
                axis[0] -= 1.0;
            }
            let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
            if length > 1.0 {
                for value in &mut axis {
                    *value /= length;
                }
            }
        }
        let jump_held = !command_state && self.held.contains(&env.up);
        let crouch_held = !command_state
            && (self.held.contains(&KeyCode::ShiftLeft)
                || self.held.contains(&KeyCode::ShiftRight));

        let tick = ctx.tick;
        let key = StreamKey::World;
        let action = |payload: Command| StreamEvent {
            tick,
            key,
            payload: StreamPayload::Command(payload),
        };
        ctx.same_tick.push(action(Command::MoveIntent { axis }));
        ctx.same_tick.push(action(Command::Look { delta: look }));
        ctx.same_tick.push(action(Command::Jump {
            pressed: jump_pressed,
            held: jump_held,
        }));
        ctx.same_tick.push(action(Command::Crouch {
            pressed: crouch_pressed,
            held: crouch_held,
        }));
        ctx.same_tick.push(action(Command::Steer { steps: wheel }));
        if forward_pressed {
            ctx.same_tick.push(action(Command::ForwardPressed));
        }
        if left_pressed {
            ctx.same_tick.push(action(Command::LeftPressed));
        }
        if right_pressed {
            ctx.same_tick.push(action(Command::RightPressed));
        }
        if attack_pressed {
            ctx.same_tick.push(action(Command::Attack));
        }
    }
}

/// Mode-aware pointer binding: turns picked pointer observations into
/// `Select` and `MoveTo` commands. Locked Observer clicks order the
/// protagonist; unlocked Command clicks/boxes select, and a ground click sends
/// every selected character there.
#[derive(Default)]
pub struct PointerBindingOperator;

impl Operator for PointerBindingOperator {
    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let env = ctx.env;
        if env.capture || env.control != ControlMode::Command {
            return;
        }
        let mut commands: Vec<Command> = Vec::new();
        for event in ctx.events {
            let StreamPayload::Raw(RawInput::Pointer(observation)) = &event.payload else {
                continue;
            };
            match observation {
                PointerObservation::Click {
                    target,
                    ground,
                    additive,
                } => {
                    if env.selection_locked {
                        let (Some(point), Some(protagonist)) = (*ground, env.protagonist) else {
                            continue;
                        };
                        commands.push(Command::MoveTo {
                            key: StreamKey::Character(protagonist),
                            point,
                        });
                    } else if let Some(id) = *target {
                        commands.push(Command::Select {
                            ids: vec![id],
                            additive: *additive,
                            toggle: true,
                        });
                    } else if let Some(point) = *ground {
                        for id in &env.selected {
                            commands.push(Command::MoveTo {
                                key: StreamKey::Character(*id),
                                point,
                            });
                        }
                    }
                }
                PointerObservation::BoxSelect { ids, additive } => {
                    if !env.selection_locked {
                        commands.push(Command::Select {
                            ids: ids.clone(),
                            additive: *additive,
                            toggle: false,
                        });
                    }
                }
            }
        }
        let tick = ctx.tick;
        for command in commands {
            ctx.same_tick.push(StreamEvent {
                tick,
                key: StreamKey::World,
                payload: StreamPayload::Command(command.clone()),
            });
            ctx.outputs.push(StreamOutput::Command(command));
        }
    }
}

/// Click-to-move order state for the protagonist (`drive_player` side):
/// `MoveTo` commands set the point, direct Embodied input or arrival clears
/// it, and `WalkOrder` move events plus a `MoveOrder` mirror are emitted.
#[derive(Default)]
pub struct ClickMoveOperator {
    order: KeyedState<Option<[f32; 2]>>,
}

impl Operator for ClickMoveOperator {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let env = ctx.env;
        let Some(protagonist) = env.protagonist else {
            return;
        };
        let key = StreamKey::World;
        let position = env.protagonist_position;
        let mut direct_move = false;
        let mut direct_jump = false;
        let mut direct_attack = false;
        let mut new_order: Option<[f32; 2]> = None;
        for event in ctx.events {
            match &event.payload {
                StreamPayload::Command(Command::MoveTo {
                    key: StreamKey::Character(id),
                    point,
                }) if *id == protagonist => {
                    new_order = Some(*point);
                }
                StreamPayload::Command(Command::MoveIntent { axis }) => {
                    if env.control != ControlMode::Command
                        && axis.iter().any(|axis| axis.abs() > 1e-3)
                    {
                        direct_move = true;
                    }
                }
                StreamPayload::Command(Command::Jump { pressed: true, .. })
                    if env.control != ControlMode::Command =>
                {
                    direct_jump = true;
                }
                StreamPayload::Command(Command::Attack) if env.control != ControlMode::Command => {
                    direct_attack = true;
                }
                _ => {}
            }
        }
        let state = self.order.get_mut(key);
        let mut domain: Vec<DomainEvent> = Vec::new();
        let mut changed = false;
        if let Some(point) = new_order {
            let was_active = state.is_some();
            *state = Some(point);
            changed = true;
            if !was_active {
                domain.push(DomainEvent::MoveStarted {
                    key,
                    move_id: MoveId::WalkOrder,
                });
            }
        }
        if state.is_some() {
            let arrived = position.is_some_and(|position| {
                let point = state.unwrap();
                let dx = point[0] - position[0];
                let dz = point[1] - position[2];
                (dx * dx + dz * dz).sqrt() < 0.25
            });
            let cancelled = env.control != ControlMode::Command
                && (direct_move || direct_jump || direct_attack);
            if arrived || cancelled {
                *state = None;
                changed = true;
                domain.push(DomainEvent::MoveEnded {
                    key,
                    move_id: MoveId::WalkOrder,
                    reason: if arrived {
                        MoveEndReason::Finished
                    } else {
                        MoveEndReason::Interrupted
                    },
                });
            }
        }
        if changed {
            ctx.outputs
                .push(StreamOutput::MoveOrder { key, point: *state });
        }
        for event in domain {
            ctx.same_tick.push(StreamEvent {
                tick: ctx.tick,
                key,
                payload: StreamPayload::Domain(event.clone()),
            });
            ctx.outputs.push(StreamOutput::Domain(event));
        }
    }
}

/// Projects semantic action events into the per-tick `InputProjection` sink.
#[derive(Default)]
pub struct InputProjectionOperator;

impl Operator for InputProjectionOperator {
    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let mut projection = InputProjection::default();
        for event in ctx.events {
            let StreamPayload::Command(action) = &event.payload else {
                continue;
            };
            match action {
                Command::MoveIntent { axis } => projection.move_axis = *axis,
                Command::Look { delta } => projection.look_delta = *delta,
                Command::Jump { pressed, held } => {
                    projection.jump_pressed = *pressed;
                    projection.jump_held = *held;
                }
                Command::Crouch { pressed, held } => {
                    projection.crouch_pressed = *pressed;
                    projection.crouch_held = *held;
                }
                Command::ForwardPressed => projection.forward_pressed = true,
                Command::LeftPressed => projection.left_pressed = true,
                Command::RightPressed => projection.right_pressed = true,
                Command::Attack => projection.attack_pressed = true,
                Command::Steer { steps } => projection.wheel_steps += *steps,
                Command::Select { .. } | Command::MoveTo { .. } => {}
            }
        }
        ctx.outputs.push(StreamOutput::Input(projection));
    }
}

/// Fixed tick rate of the stream / ECS fixed tick (Bevy default).
pub const FIXED_TICK_HZ: f32 = 64.0;

fn duration_ticks(seconds: f32) -> u32 {
    (seconds * FIXED_TICK_HZ).ceil().max(1.0) as u32
}

#[derive(Debug, Default)]
struct ActionMachine {
    state: ActionState,
    remaining_ticks: u32,
    spin_direction: i8,
    spin_angle: f32,
}

/// Combat action state machine as a keyed stream operator (ADR-0032/0039).
/// Airborne attack edge enters `FlyingKick`; wheel inside the remaining-time
/// window enters `SpinKick` and steers its direction; timers count ticks.
#[derive(Default)]
pub struct CombatActionOperator {
    machines: KeyedState<ActionMachine>,
}

impl Operator for CombatActionOperator {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let key = StreamKey::World;
        let mut attack = false;
        let mut wheel = 0.0f32;
        for event in ctx.events {
            match &event.payload {
                StreamPayload::Command(Command::Attack) => attack = true,
                StreamPayload::Command(Command::Steer { steps }) => wheel += *steps,
                _ => {}
            }
        }
        let machine = self.machines.get_mut(key);
        let mut domain: Vec<DomainEvent> = Vec::new();
        if ctx.env.grounded {
            if let Some(move_id) = move_id_for(machine.state) {
                domain.push(DomainEvent::MoveEnded {
                    key,
                    move_id,
                    reason: MoveEndReason::Grounded,
                });
            }
            *machine = ActionMachine::default();
        } else {
            match machine.state {
                ActionState::Idle => {
                    if attack && ctx.env.airborne {
                        machine.state = ActionState::FlyingKick;
                        machine.remaining_ticks = duration_ticks(FLYING_KICK_TIME);
                        machine.spin_direction = 0;
                        machine.spin_angle = 0.0;
                        domain.push(DomainEvent::MoveStarted {
                            key,
                            move_id: MoveId::FlyingKick,
                        });
                    }
                }
                ActionState::FlyingKick => {
                    let entry_min_ticks = SPIN_KICK_ENTRY_MIN_REMAINING * FIXED_TICK_HZ;
                    if wheel != 0.0 && machine.remaining_ticks as f32 > entry_min_ticks {
                        domain.push(DomainEvent::MoveEnded {
                            key,
                            move_id: MoveId::FlyingKick,
                            reason: MoveEndReason::Interrupted,
                        });
                        machine.state = ActionState::SpinKick;
                        machine.remaining_ticks = duration_ticks(SPIN_KICK_TIME);
                        machine.spin_direction = if wheel > 0.0 { 1 } else { -1 };
                        machine.spin_angle = 0.0;
                        domain.push(DomainEvent::MoveStarted {
                            key,
                            move_id: MoveId::SpinKick,
                        });
                    } else {
                        machine.remaining_ticks = machine.remaining_ticks.saturating_sub(1);
                        if machine.remaining_ticks == 0 {
                            domain.push(DomainEvent::MoveEnded {
                                key,
                                move_id: MoveId::FlyingKick,
                                reason: MoveEndReason::Finished,
                            });
                            *machine = ActionMachine::default();
                        }
                    }
                }
                ActionState::SpinKick => {
                    if wheel != 0.0 {
                        machine.spin_direction = if wheel > 0.0 { 1 } else { -1 };
                    }
                    machine.spin_angle = (machine.spin_angle
                        + f32::from(machine.spin_direction) * SPIN_KICK_SPEED / FIXED_TICK_HZ)
                        .rem_euclid(std::f32::consts::TAU);
                    machine.remaining_ticks = machine.remaining_ticks.saturating_sub(1);
                    if machine.remaining_ticks == 0 {
                        domain.push(DomainEvent::MoveEnded {
                            key,
                            move_id: MoveId::SpinKick,
                            reason: MoveEndReason::Finished,
                        });
                        *machine = ActionMachine::default();
                    }
                }
            }
        }
        ctx.outputs.push(StreamOutput::Action(LudifexAction {
            state: machine.state,
            remaining: machine.remaining_ticks as f32 / FIXED_TICK_HZ,
            spin_direction: machine.spin_direction,
            spin_angle: machine.spin_angle,
        }));
        for event in domain {
            ctx.same_tick.push(StreamEvent {
                tick: ctx.tick,
                key,
                payload: StreamPayload::Domain(event.clone()),
            });
            ctx.outputs.push(StreamOutput::Domain(event));
        }
    }
}

fn move_id_for(state: ActionState) -> Option<MoveId> {
    match state {
        ActionState::Idle => None,
        ActionState::FlyingKick => Some(MoveId::FlyingKick),
        ActionState::SpinKick => Some(MoveId::SpinKick),
    }
}

/// Keyed gameplay stats operator: turns move events into `StatChanged` deltas
/// (pilot: a spin kick start grants rage +10).
#[derive(Default)]
pub struct StatsOperator {
    rage: KeyedState<f32>,
}

impl Operator for StatsOperator {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let key = StreamKey::World;
        let mut started_spin = false;
        for event in ctx.events {
            if let StreamPayload::Domain(DomainEvent::MoveStarted {
                key: event_key,
                move_id: MoveId::SpinKick,
            }) = &event.payload
                && *event_key == key
            {
                started_spin = true;
            }
        }
        if !started_spin {
            return;
        }
        let rage = self.rage.get_mut(key);
        let delta = 10.0;
        *rage += delta;
        let event = DomainEvent::StatChanged {
            key,
            stat: StatId::Rage,
            delta,
            value: *rage,
        };
        ctx.same_tick.push(StreamEvent {
            tick: ctx.tick,
            key,
            payload: StreamPayload::Domain(event.clone()),
        });
        ctx.outputs.push(StreamOutput::Domain(event));
    }
}

/// Raw input events collected by the Update source system, waiting for the
/// next fixed tick.
#[derive(Resource, Default)]
pub struct RawInputQueue(pub VecDeque<RawInput>);

/// Outbound events from the stream tick, drained by `stream_bridge` in the
/// Update frame (ADR-0039 item 12).
#[derive(Resource, Default, Debug)]
pub struct StreamOutbox(pub Vec<StreamOutput>);

/// Frame-latched input projection: fixed ticks merge here and
/// `commit_stream_input` writes it into `PlayerInput` once per Update frame.
/// Several fixed ticks can run in one frame; later ticks without new events
/// must not erase look/wheel deltas or edges from earlier ticks.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct PendingInput(pub InputProjection);

/// Merge one tick's projection into the frame latch: held states and the move
/// axis are last-tick-wins; look/wheel deltas sum; edges OR across ticks.
fn merge_projection(pending: &mut InputProjection, projection: &InputProjection) {
    pending.move_axis = projection.move_axis;
    pending.look_delta[0] += projection.look_delta[0];
    pending.look_delta[1] += projection.look_delta[1];
    pending.wheel_steps += projection.wheel_steps;
    pending.jump_held = projection.jump_held;
    pending.crouch_held = projection.crouch_held;
    pending.jump_pressed |= projection.jump_pressed;
    pending.crouch_pressed |= projection.crouch_pressed;
    pending.forward_pressed |= projection.forward_pressed;
    pending.left_pressed |= projection.left_pressed;
    pending.right_pressed |= projection.right_pressed;
    pending.attack_pressed |= projection.attack_pressed;
}

/// The engine's stream runtime resource.
#[derive(Resource)]
pub struct LudifexStream {
    pub runtime: StreamRuntime,
}

impl Default for LudifexStream {
    fn default() -> Self {
        Self {
            runtime: StreamRuntime::new()
                .with_operator(Box::new(InputNormalizationOperator::default()))
                .with_operator(Box::new(PointerBindingOperator))
                .with_operator(Box::new(ClickMoveOperator::default()))
                .with_operator(Box::new(InputProjectionOperator))
                .with_operator(Box::new(CombatActionOperator::default()))
                .with_operator(Box::new(StatsOperator::default())),
        }
    }
}

impl LudifexStream {
    /// Clear all operator state (scene switch / respawn).
    pub fn reset(&mut self) {
        self.runtime.reset();
    }
}

/// Source system (Update): collect raw keyboard/mouse events into the queue.
pub fn collect_raw_input_events(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut motion: MessageReader<MouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    mut queue: ResMut<RawInputQueue>,
) {
    if let Some(keys) = keys {
        for code in keys.get_just_pressed() {
            queue.0.push_back(RawInput::KeyDown(*code));
        }
        for code in keys.get_just_released() {
            queue.0.push_back(RawInput::KeyUp(*code));
        }
    }
    let mut dx = 0.0f32;
    let mut dy = 0.0f32;
    for event in motion.read() {
        dx += event.delta.x;
        dy += event.delta.y;
    }
    if dx != 0.0 || dy != 0.0 {
        queue.0.push_back(RawInput::MouseMotion { dx, dy });
    }
    let mut steps = 0.0f32;
    for event in wheel.read() {
        steps += match event.unit {
            bevy::input::mouse::MouseScrollUnit::Line => event.y,
            bevy::input::mouse::MouseScrollUnit::Pixel => event.y / 60.0,
        };
    }
    if steps != 0.0 {
        queue.0.push_back(RawInput::Wheel { steps });
    }
}

/// Bridge system (FixedUpdate, between Emit and Apply): run one stream tick
/// and project the outputs into `PlayerInput`.
#[allow(clippy::too_many_arguments)]
pub fn stream_tick(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    tick: Option<Res<Tick>>,
    camera: Option<Res<LudifexCamera>>,
    map: Option<Res<LudifexInputMap>>,
    capture: Option<Res<LudifexInputCapture>>,
    locomotion: Option<Res<PlayerLocomotion>>,
    characters: Option<Res<LudifexCharacters>>,
    console: Option<Res<LudifexConsole>>,
    players: Query<&Transform, With<LudifexPlayer>>,
    mut queue: ResMut<RawInputQueue>,
    mut stream: ResMut<LudifexStream>,
    mut outbox: ResMut<StreamOutbox>,
) {
    // Headless tests drive `PlayerInput` directly; only the real input stack
    // (InputPlugin) feeds the stream.
    if keys.is_none() && buttons.is_none() {
        return;
    }
    let default_map = LudifexInputMap::default();
    let map = map.as_deref().unwrap_or(&default_map);
    let env = StreamEnv {
        control: camera
            .as_ref()
            .map_or(ControlMode::Embodied, |camera| camera.control),
        rig: camera
            .as_ref()
            .map_or(CameraRig::ThirdPerson, |camera| camera.rig),
        capture: capture.is_some_and(|capture| capture.0),
        invert_y: camera.as_ref().is_some_and(|camera| camera.invert_y),
        right_mouse_held: buttons
            .as_ref()
            .is_some_and(|buttons| buttons.pressed(MouseButton::Right)),
        forward: map.forward,
        back: map.back,
        left: map.left,
        right: map.right,
        up: map.up,
        attack: map.attack,
        sensitivity: map.sensitivity,
        grounded: locomotion
            .as_deref()
            .is_none_or(|locomotion| locomotion.grounded),
        airborne: locomotion
            .as_deref()
            .is_some_and(|locomotion| locomotion.action == MoveAction::Air),
        selection_locked: camera
            .as_ref()
            .is_some_and(|camera| camera.selection_locked),
        selected: console
            .as_ref()
            .map(|console| console.selected_characters.clone())
            .unwrap_or_default(),
        protagonist: characters
            .as_ref()
            .and_then(|characters| characters.protagonist()),
        protagonist_position: players
            .iter()
            .next()
            .map(|transform| transform.translation.to_array()),
    };
    let raw: Vec<RawInput> = queue.0.drain(..).collect();
    let tick_id = tick.map_or(0, |tick| tick.next().0);
    outbox.0.extend(stream.runtime.tick(tick_id, &env, raw));
}

/// Update sink: write the frame-latched projection into `PlayerInput` and
/// consume one-frame fields (look/wheel/edges). Held states persist until the
/// next fixed tick.
pub fn commit_stream_input(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    mut pending: ResMut<PendingInput>,
    mut input: ResMut<PlayerInput>,
) {
    if keys.is_none() && buttons.is_none() {
        return;
    }
    let projection = &mut pending.0;
    input.move_axis = projection.move_axis;
    input.look_delta = projection.look_delta;
    input.jump_pressed = projection.jump_pressed;
    input.jump_held = projection.jump_held;
    input.crouch_pressed = projection.crouch_pressed;
    input.crouch_held = projection.crouch_held;
    input.forward_pressed = projection.forward_pressed;
    input.left_pressed = projection.left_pressed;
    input.right_pressed = projection.right_pressed;
    input.attack_pressed = projection.attack_pressed;
    input.wheel_steps = projection.wheel_steps;
    projection.look_delta = [0.0; 2];
    projection.wheel_steps = 0.0;
    projection.jump_pressed = false;
    projection.crouch_pressed = false;
    projection.forward_pressed = false;
    projection.left_pressed = false;
    projection.right_pressed = false;
    projection.attack_pressed = false;
}

/// The engine-side stream bridge (ADR-0039 items 12–13): maps outbound
/// events to ECS mirrors/resources and messages. UI and gameplay ECS systems
/// read only these mirrors/messages, never operator internals.
#[allow(clippy::too_many_arguments)]
pub fn stream_bridge(
    mut outbox: ResMut<StreamOutbox>,
    mut pending: ResMut<PendingInput>,
    mut action: Option<ResMut<LudifexAction>>,
    characters: Option<Res<LudifexCharacters>>,
    mut console: Option<ResMut<LudifexConsole>>,
    mut click_move: Option<ResMut<ClickMoveTarget>>,
    mut orders: Option<ResMut<CharacterMoveOrders>>,
    mut stats: Option<ResMut<LudifexStats>>,
    mut semantic: MessageWriter<DomainEvent>,
) {
    for output in outbox.0.drain(..) {
        match output {
            StreamOutput::Input(projection) => merge_projection(&mut pending.0, &projection),
            StreamOutput::Action(mirror) => {
                if let Some(action) = action.as_mut() {
                    **action = mirror;
                }
            }
            StreamOutput::Command(Command::Select {
                ids,
                additive,
                toggle,
            }) => {
                if let Some(console) = console.as_mut() {
                    apply_select(console, ids, additive, toggle);
                }
            }
            StreamOutput::Command(Command::MoveTo { key, point }) => {
                let StreamKey::Character(id) = key else {
                    continue;
                };
                let protagonist = characters.as_ref().and_then(|c| c.protagonist());
                if Some(id) == protagonist {
                    if let Some(click_move) = click_move.as_mut() {
                        click_move.0 = Some(point);
                    }
                } else if let Some(orders) = orders.as_mut() {
                    orders.orders.insert(id, point);
                }
            }
            StreamOutput::Command(_) => {}
            StreamOutput::MoveOrder { key, point } => {
                let StreamKey::Character(id) = key else {
                    if let Some(click_move) = click_move.as_mut() {
                        click_move.0 = point;
                    }
                    continue;
                };
                if Some(id) == characters.as_ref().and_then(|c| c.protagonist())
                    && let Some(click_move) = click_move.as_mut()
                {
                    click_move.0 = point;
                }
            }
            StreamOutput::Domain(event) => {
                if let DomainEvent::StatChanged {
                    stat: StatId::Rage,
                    value,
                    ..
                } = &event
                    && let Some(stats) = stats.as_mut()
                {
                    stats.rage = *value;
                }
                semantic.write(event);
            }
        }
    }
}

fn apply_select(console: &mut LudifexConsole, ids: Vec<u32>, additive: bool, toggle: bool) {
    let mut next = if additive {
        console.selected_characters.clone()
    } else {
        Vec::new()
    };
    if toggle {
        for id in ids {
            if additive && next.contains(&id) {
                next.retain(|selected| *selected != id);
            } else if !next.contains(&id) {
                next.push(id);
            }
        }
    } else {
        for id in ids {
            if !next.contains(&id) {
                next.push(id);
            }
        }
    }
    if next != console.selected_characters {
        console.selected_characters = next;
        console.selected = None;
    }
    console.revision = console.revision.wrapping_add(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input_projection(outputs: &[StreamOutput]) -> InputProjection {
        match outputs.first() {
            Some(StreamOutput::Input(projection)) => projection.clone(),
            _ => panic!("no input projection output"),
        }
    }

    #[test]
    fn input_events_flow_through_normalization_into_projection() {
        let mut runtime = LudifexStream::default().runtime;
        let env = StreamEnv::default();
        // Press W: move forward, edge on the same tick.
        let out = runtime.tick(1, &env, vec![RawInput::KeyDown(KeyCode::KeyW)]);
        let p = input_projection(&out);
        assert_eq!(p.move_axis, [0.0, 0.0, 1.0]);
        assert!(p.forward_pressed);
        assert!(!p.jump_pressed);
        // Held state persists without further raw events.
        let out = runtime.tick(2, &env, vec![]);
        assert_eq!(input_projection(&out).move_axis, [0.0, 0.0, 1.0]);
        let out = runtime.tick(3, &env, vec![RawInput::KeyUp(KeyCode::KeyW)]);
        assert_eq!(input_projection(&out).move_axis, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn jump_edge_held_and_mouse_look_respect_mode_and_capture() {
        let mut runtime = LudifexStream::default().runtime;
        let env = StreamEnv::default();
        let out = runtime.tick(
            1,
            &env,
            vec![
                RawInput::KeyDown(KeyCode::Space),
                RawInput::MouseMotion { dx: 10.0, dy: -5.0 },
            ],
        );
        let p = input_projection(&out);
        assert!(p.jump_pressed && p.jump_held);
        assert!(p.look_delta[0] < 0.0 && p.look_delta[1] > 0.0);
        // Next tick: held but no edge.
        let out = runtime.tick(2, &env, vec![]);
        let p = input_projection(&out);
        assert!(!p.jump_pressed && p.jump_held);
        // Capture suppresses everything; Command state zeroes movement/edges.
        let mut captured = env.clone();
        captured.capture = true;
        let out = runtime.tick(3, &captured, vec![RawInput::KeyDown(KeyCode::KeyW)]);
        let p = input_projection(&out);
        assert_eq!(p.move_axis, [0.0; 3]);
        assert!(!p.forward_pressed);
        let mut command = env.clone();
        command.control = ControlMode::Command;
        command.rig = CameraRig::TopDown;
        let out = runtime.tick(
            4,
            &command,
            vec![
                RawInput::KeyDown(KeyCode::KeyW),
                RawInput::MouseMotion { dx: 10.0, dy: 0.0 },
            ],
        );
        let p = input_projection(&out);
        assert_eq!(p.move_axis, [0.0; 3]);
        assert_eq!(p.look_delta, [0.0; 2]);
    }

    #[test]
    fn operator_order_timers_feedback_and_windows() {
        // Downstream same-tick event flow and next-tick feedback.
        struct EmitThenFeedback;
        impl Operator for EmitThenFeedback {
            fn run(&mut self, ctx: &mut OperatorContext<'_>) {
                if ctx.tick == 1 {
                    ctx.same_tick.push(StreamEvent {
                        tick: ctx.tick,
                        key: StreamKey::World,
                        payload: StreamPayload::Command(Command::Attack),
                    });
                    ctx.next_tick.push(StreamEvent {
                        tick: ctx.tick + 1,
                        key: StreamKey::World,
                        payload: StreamPayload::Command(Command::Attack),
                    });
                    ctx.timers.schedule(
                        3,
                        StreamKey::World,
                        StreamPayload::Command(Command::Attack),
                    );
                }
            }
        }
        let mut runtime = StreamRuntime::new()
            .with_operator(Box::new(EmitThenFeedback))
            .with_operator(Box::new(InputProjectionOperator));
        let env = StreamEnv::default();
        assert!(input_projection(&runtime.tick(1, &env, vec![])).attack_pressed);
        // Feedback from tick 1 lands on tick 2; the timer fires on tick 3.
        assert!(input_projection(&runtime.tick(2, &env, vec![])).attack_pressed);
        assert!(input_projection(&runtime.tick(3, &env, vec![])).attack_pressed);

        // Windows close deterministically.
        let mut tumbling = TumblingWindow::new(4);
        tumbling.push(1, StreamKey::World, 1);
        tumbling.push(3, StreamKey::Character(2), 2);
        tumbling.push(4, StreamKey::World, 3);
        assert!(tumbling.drain_closed(3).is_empty());
        let closed = tumbling.drain_closed(4);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].0, 0);
        assert_eq!(closed[0].1.len(), 2);

        let mut count = CountWindow::new(2);
        assert!(count.push(StreamKey::World, 1).is_none());
        assert_eq!(count.push(StreamKey::World, 2), Some(vec![1, 2]));
        assert!(count.push(StreamKey::Character(1), 3).is_none());

        let mut sliding = SlidingWindow::new(4, 2);
        sliding.push(1, StreamKey::World, 'a');
        sliding.push(3, StreamKey::World, 'b');
        let closed = sliding.drain_closed(4);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].1.len(), 2);
        let closed = sliding.drain_closed(6);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].0, 2);
        assert_eq!(closed[0].1.len(), 1);
    }

    fn command_outputs(outputs: &[StreamOutput]) -> Vec<Command> {
        outputs
            .iter()
            .filter_map(|output| match output {
                StreamOutput::Command(command) => Some(command.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn pointer_binding_emits_select_and_move_commands() {
        let mut runtime = LudifexStream::default().runtime;
        let mut env = StreamEnv {
            control: ControlMode::Command,
            selection_locked: false,
            selected: vec![0, 2],
            protagonist: Some(0),
            ..Default::default()
        };
        let out = runtime.tick(
            1,
            &env,
            vec![
                RawInput::Pointer(PointerObservation::Click {
                    target: Some(1),
                    ground: Some([1.0, 2.0]),
                    additive: false,
                }),
                RawInput::Pointer(PointerObservation::Click {
                    target: None,
                    ground: Some([5.0, 6.0]),
                    additive: false,
                }),
            ],
        );
        let commands = command_outputs(&out);
        assert!(commands.contains(&Command::Select {
            ids: vec![1],
            additive: false,
            toggle: true,
        }));
        assert!(commands.contains(&Command::MoveTo {
            key: StreamKey::Character(0),
            point: [5.0, 6.0],
        }));
        assert!(commands.contains(&Command::MoveTo {
            key: StreamKey::Character(2),
            point: [5.0, 6.0],
        }));

        // Locked Observer: ground click orders the protagonist regardless of selection.
        env.selection_locked = true;
        env.selected.clear();
        let out = runtime.tick(
            2,
            &env,
            vec![RawInput::Pointer(PointerObservation::Click {
                target: None,
                ground: Some([8.0, 9.0]),
                additive: false,
            })],
        );
        assert_eq!(
            command_outputs(&out),
            vec![Command::MoveTo {
                key: StreamKey::Character(0),
                point: [8.0, 9.0],
            }]
        );

        // Box selection replaces the selection unless additive.
        env.selection_locked = false;
        let out = runtime.tick(
            3,
            &env,
            vec![RawInput::Pointer(PointerObservation::BoxSelect {
                ids: vec![1, 2],
                additive: true,
            })],
        );
        assert_eq!(
            command_outputs(&out),
            vec![Command::Select {
                ids: vec![1, 2],
                additive: true,
                toggle: false,
            }]
        );

        // Outside Command mode pointer observations are not bound.
        env.control = ControlMode::Embodied;
        let out = runtime.tick(
            4,
            &env,
            vec![RawInput::Pointer(PointerObservation::BoxSelect {
                ids: vec![1],
                additive: false,
            })],
        );
        assert!(command_outputs(&out).is_empty());
    }

    fn domain_outputs(outputs: &[StreamOutput]) -> Vec<DomainEvent> {
        outputs
            .iter()
            .filter_map(|output| match output {
                StreamOutput::Domain(event) => Some(event.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn combat_action_emits_move_and_stat_domain_events() {
        let airborne = StreamEnv {
            grounded: false,
            airborne: true,
            ..Default::default()
        };
        let grounded = StreamEnv::default();
        let mut runtime = LudifexStream::default().runtime;
        let out = runtime.tick(1, &airborne, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        assert!(domain_outputs(&out).contains(&DomainEvent::MoveStarted {
            key: StreamKey::World,
            move_id: MoveId::FlyingKick,
        }));

        let out = runtime.tick(2, &airborne, vec![RawInput::Wheel { steps: 1.0 }]);
        let domains = domain_outputs(&out);
        assert!(domains.contains(&DomainEvent::MoveEnded {
            key: StreamKey::World,
            move_id: MoveId::FlyingKick,
            reason: MoveEndReason::Interrupted,
        }));
        assert!(domains.contains(&DomainEvent::MoveStarted {
            key: StreamKey::World,
            move_id: MoveId::SpinKick,
        }));
        assert!(domains.contains(&DomainEvent::StatChanged {
            key: StreamKey::World,
            stat: StatId::Rage,
            delta: 10.0,
            value: 10.0,
        }));

        let out = runtime.tick(3, &grounded, vec![]);
        assert!(domain_outputs(&out).contains(&DomainEvent::MoveEnded {
            key: StreamKey::World,
            move_id: MoveId::SpinKick,
            reason: MoveEndReason::Grounded,
        }));
    }

    #[test]
    fn click_move_operator_owns_order_events_and_mirror() {
        let mut runtime = LudifexStream::default().runtime;
        let mut env = StreamEnv {
            control: ControlMode::Command,
            selection_locked: true,
            protagonist: Some(0),
            protagonist_position: Some([0.0, 0.0, 0.0]),
            ..Default::default()
        };
        let out = runtime.tick(
            1,
            &env,
            vec![RawInput::Pointer(PointerObservation::Click {
                target: None,
                ground: Some([10.0, 0.0]),
                additive: false,
            })],
        );
        assert!(domain_outputs(&out).contains(&DomainEvent::MoveStarted {
            key: StreamKey::World,
            move_id: MoveId::WalkOrder,
        }));
        assert!(out.iter().any(|output| matches!(
            output,
            StreamOutput::MoveOrder {
                point: Some([10.0, 0.0]),
                ..
            }
        )));

        // Still walking: no state change, no mirror churn on the next tick.
        let out = runtime.tick(2, &env, vec![]);
        assert!(!out.iter().any(|output| matches!(
            output,
            StreamOutput::MoveOrder { .. } | StreamOutput::Domain(_)
        )));

        // Arrival finishes the order and clears the mirror.
        env.protagonist_position = Some([9.9, 0.0, 0.0]);
        let out = runtime.tick(3, &env, vec![]);
        assert!(domain_outputs(&out).contains(&DomainEvent::MoveEnded {
            key: StreamKey::World,
            move_id: MoveId::WalkOrder,
            reason: MoveEndReason::Finished,
        }));
        assert!(
            out.iter()
                .any(|output| matches!(output, StreamOutput::MoveOrder { point: None, .. }))
        );

        // Direct Embodied movement interrupts an active order.
        env.protagonist_position = Some([0.0, 0.0, 0.0]);
        runtime.tick(
            4,
            &env,
            vec![RawInput::Pointer(PointerObservation::Click {
                target: None,
                ground: Some([10.0, 0.0]),
                additive: false,
            })],
        );
        env.control = ControlMode::Embodied;
        let out = runtime.tick(5, &env, vec![RawInput::KeyDown(KeyCode::KeyW)]);
        assert!(domain_outputs(&out).contains(&DomainEvent::MoveEnded {
            key: StreamKey::World,
            move_id: MoveId::WalkOrder,
            reason: MoveEndReason::Interrupted,
        }));
        assert!(
            out.iter()
                .any(|output| matches!(output, StreamOutput::MoveOrder { point: None, .. }))
        );
    }

    fn action_mirror(outputs: &[StreamOutput]) -> LudifexAction {
        outputs
            .iter()
            .find_map(|output| match output {
                StreamOutput::Action(action) => Some(action.clone()),
                StreamOutput::Input(_)
                | StreamOutput::Command(_)
                | StreamOutput::Domain(_)
                | StreamOutput::MoveOrder { .. } => None,
            })
            .expect("no action mirror output")
    }

    #[test]
    fn wheel_flows_into_projection_and_zeroes_on_capture() {
        let mut runtime = LudifexStream::default().runtime;
        let env = StreamEnv::default();
        let out = runtime.tick(
            1,
            &env,
            vec![
                RawInput::Wheel { steps: 2.0 },
                RawInput::Wheel { steps: 0.5 },
            ],
        );
        assert_eq!(input_projection(&out).wheel_steps, 2.5);

        let mut captured = env.clone();
        captured.capture = true;
        let out = runtime.tick(2, &captured, vec![RawInput::Wheel { steps: 2.0 }]);
        assert_eq!(input_projection(&out).wheel_steps, 0.0);
    }

    #[test]
    fn combat_action_operator_runs_flying_and_spin_kicks_on_ticks() {
        let airborne = StreamEnv {
            grounded: false,
            airborne: true,
            ..Default::default()
        };
        let grounded = StreamEnv::default();
        let mut runtime = LudifexStream::default().runtime;
        // Grounded attack does not start a kick.
        let out = runtime.tick(1, &grounded, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        assert_eq!(action_mirror(&out).state, ActionState::Idle);

        let mut runtime = LudifexStream::default().runtime;
        let out = runtime.tick(1, &airborne, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        let mirror = action_mirror(&out);
        assert_eq!(mirror.state, ActionState::FlyingKick);
        assert!(mirror.remaining > 0.5);

        // Wheel during the flying-kick window enters the spin kick.
        let out = runtime.tick(2, &airborne, vec![RawInput::Wheel { steps: 1.0 }]);
        let mirror = action_mirror(&out);
        assert_eq!(mirror.state, ActionState::SpinKick);
        assert_eq!(mirror.spin_direction, 1);
        assert_eq!(mirror.spin_angle, 0.0, "entry tick does not rotate yet");

        // The next tick rotates; a reversed wheel steers the spin the other way.
        let out = runtime.tick(3, &airborne, vec![RawInput::Wheel { steps: -1.0 }]);
        let mirror = action_mirror(&out);
        assert_eq!(mirror.state, ActionState::SpinKick);
        assert_eq!(mirror.spin_direction, -1);
        assert!(mirror.spin_angle > 0.0);

        // Grounded resets any action, mirror included.
        let out = runtime.tick(4, &grounded, vec![]);
        assert_eq!(action_mirror(&out).state, ActionState::Idle);

        // A spin kick expires back to idle on its own.
        let mut runtime = LudifexStream::default().runtime;
        runtime.tick(1, &airborne, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        runtime.tick(2, &airborne, vec![RawInput::Wheel { steps: 1.0 }]);
        let mut expired = false;
        for next in 0..40 {
            let out = runtime.tick(3 + next, &airborne, vec![]);
            if action_mirror(&out).state == ActionState::Idle {
                expired = true;
                break;
            }
        }
        assert!(expired, "spin kick must expire without input");

        // Late wheel inside the flying kick cannot open a spin kick, and the
        // flying kick expires on its own.
        let mut runtime = LudifexStream::default().runtime;
        runtime.tick(1, &airborne, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        let mut tick = 2;
        loop {
            let out = runtime.tick(tick, &airborne, vec![]);
            let mirror = action_mirror(&out);
            if mirror.remaining <= SPIN_KICK_ENTRY_MIN_REMAINING {
                assert_eq!(mirror.state, ActionState::FlyingKick);
                break;
            }
            tick += 1;
        }
        tick += 1;
        let out = runtime.tick(tick, &airborne, vec![RawInput::Wheel { steps: 1.0 }]);
        assert_eq!(action_mirror(&out).state, ActionState::FlyingKick);
        let mut expired = false;
        for next in 0..40 {
            let out = runtime.tick(tick + 1 + next, &airborne, vec![]);
            if action_mirror(&out).state == ActionState::Idle {
                expired = true;
                break;
            }
        }
        assert!(expired, "flying kick must expire without a spin kick");
    }

    #[test]
    fn reset_clears_action_state_and_held_keys() {
        let airborne = StreamEnv {
            grounded: false,
            airborne: true,
            ..Default::default()
        };
        let mut runtime = LudifexStream::default().runtime;
        runtime.tick(1, &airborne, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        assert_eq!(
            action_mirror(&runtime.tick(2, &airborne, vec![])).state,
            ActionState::FlyingKick
        );
        runtime.reset();
        let out = runtime.tick(3, &airborne, vec![]);
        assert_eq!(action_mirror(&out).state, ActionState::Idle);
        // Held keys were cleared too: the same key press is a fresh edge.
        let out = runtime.tick(4, &airborne, vec![RawInput::KeyDown(KeyCode::KeyF)]);
        assert!(input_projection(&out).attack_pressed);
        assert_eq!(action_mirror(&out).state, ActionState::FlyingKick);
    }

    #[test]
    fn keyed_state_keeps_per_character_values() {
        let mut state: KeyedState<u32> = KeyedState::default();
        *state.get_mut(StreamKey::Character(1)) += 1;
        *state.get_mut(StreamKey::Character(2)) += 5;
        *state.get_mut(StreamKey::Character(1)) += 1;
        assert_eq!(state.get(StreamKey::Character(1)), Some(&2));
        assert_eq!(state.get(StreamKey::Character(2)), Some(&5));
        state.remove(StreamKey::Character(1));
        assert_eq!(state.get(StreamKey::Character(1)), None);
    }
}
