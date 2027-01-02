//! Locomotion stream operator (ADR-0039): the movement state machine and
//! timers of the old `drive_player` run as keyed stream state on the fixed
//! tick; engine physics is queried through `PhysicsWorld`, and the resulting
//! state is mirrored to ECS by the stream bridge.

use crate::stream::{KeyedState, Operator, OperatorContext};
use crate::vocabulary::{
    Command, DomainEvent, MoveEndReason, MoveId, StreamEvent, StreamKey, StreamOutput,
    StreamPayload,
};
use crate::{CameraMode, MoveAction, PLAYER_RADIUS};

const DOUBLE_TAP_WINDOW: f32 = 0.28;
const ACTION_BUFFER_WINDOW: f32 = 0.22;
const INPUT_HISTORY: f32 = 0.6;
const STAND_HEIGHT: f32 = 1.7;
const CROUCH_HEIGHT: f32 = 1.15;
const SLIDE_HEIGHT: f32 = 0.65;
const CRAWL_HEIGHT: f32 = 0.55;
const RUN_MULT: f32 = 1.8;
const DASH_MULT: f32 = 2.7;
const SIDE_MULT: f32 = 2.2;
const SLIDE_MULT: f32 = 2.4;
const CROUCH_MULT: f32 = 0.5;
const CRAWL_MULT: f32 = 0.35;
const DASH_TIME: f32 = 0.18;
const SIDE_TIME: f32 = 0.22;
const SLIDE_TIME: f32 = 0.75;
const GRAVITY: f32 = 18.0;
const JUMP_SPEED: f32 = 5.2;
const LONG_JUMP_SPEED: f32 = 6.3;
const DOUBLE_JUMP_SPEED: f32 = 4.9;
const CLIMB_SPEED: f32 = 2.0;
const AIR_CONTROL: f32 = 2.4;
const MAX_PITCH: f32 = 1.553_343;

/// Engine physics service queried by the locomotion operator.
pub trait PhysicsWorld {
    fn has_heightmap(&self) -> bool;
    fn height_at(&self, x: f32, z: f32) -> f32;
    fn clamp_point(&self, x: f32, z: f32) -> [f32; 2];
    fn resolve(
        &self,
        from: [f32; 2],
        desired: [f32; 2],
        feet_y: f32,
        radius: f32,
        body_height: f32,
    ) -> [f32; 2];
    fn support_height(&self, x: f32, z: f32, radius: f32, up_to: f32, terrain: f32) -> f32;
    fn climbable_top(
        &self,
        x: f32,
        z: f32,
        feet_y: f32,
        radius: f32,
        stand_height: f32,
    ) -> Option<f32>;
}

/// ECS mirror of the stream-owned locomotion state (written by the bridge).
#[derive(Debug, Clone, PartialEq)]
pub struct LocomotionMirror {
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub action: MoveAction,
    pub feet_y: f32,
    pub vertical_velocity: f32,
    pub grounded: bool,
    pub horizontal_velocity: [f32; 2],
    pub eye_height: f32,
    pub body_height: f32,
    pub dash_timer: f32,
    pub side_timer: f32,
    pub side_sign: f32,
    pub slide_timer: f32,
    pub slide_direction: [f32; 2],
    pub jumps_used: u8,
    pub crawl_toggled: bool,
    pub clock: f32,
    pub click_target: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Forward,
    Left,
    Right,
    Crouch,
    Jump,
}

#[derive(Debug, Clone, Default)]
struct ActionBuffer {
    events: Vec<(ActionKind, f32)>,
}

impl ActionBuffer {
    fn record(&mut self, kind: ActionKind, time: f32) {
        self.events.push((kind, time));
        self.events.retain(|(_, at)| time - *at <= INPUT_HISTORY);
    }

    fn count_in(&self, kind: ActionKind, time: f32, window: f32) -> usize {
        self.events
            .iter()
            .filter(|(event, at)| *event == kind && time - *at <= window)
            .count()
    }

    fn consume_in(&mut self, kind: ActionKind, time: f32, window: f32) -> bool {
        if let Some(index) = self
            .events
            .iter()
            .position(|(event, at)| *event == kind && time - *at <= window)
        {
            self.events.remove(index);
            true
        } else {
            false
        }
    }

    fn consume_all_in(&mut self, kind: ActionKind, time: f32, window: f32) {
        self.events
            .retain(|(event, at)| !(*event == kind && time - *at <= window));
    }
}

fn body_height_for(action: MoveAction) -> f32 {
    match action {
        MoveAction::Crouch => CROUCH_HEIGHT,
        MoveAction::Slide => SLIDE_HEIGHT,
        MoveAction::Crawl => CRAWL_HEIGHT,
        _ => STAND_HEIGHT,
    }
}

fn eye_height_for(action: MoveAction, base: f32) -> f32 {
    match action {
        MoveAction::Crouch => base * 0.70,
        MoveAction::Slide => base * 0.52,
        MoveAction::Crawl => base * 0.32,
        _ => base,
    }
}

#[derive(Debug, Clone)]
struct LocomotionState {
    position: [f32; 3],
    yaw: f32,
    pitch: f32,
    action: MoveAction,
    feet_y: f32,
    vertical_velocity: f32,
    grounded: bool,
    horizontal_velocity: [f32; 2],
    eye_height: f32,
    body_height: f32,
    dash_timer: f32,
    side_timer: f32,
    side_sign: f32,
    slide_timer: f32,
    slide_direction: [f32; 2],
    jumps_used: u8,
    crawl_toggled: bool,
    clock: f32,
    initialized: bool,
    buffer: ActionBuffer,
    click_order: Option<[f32; 2]>,
}

impl Default for LocomotionState {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            action: MoveAction::Walk,
            feet_y: 0.0,
            vertical_velocity: 0.0,
            grounded: true,
            horizontal_velocity: [0.0; 2],
            eye_height: 1.7,
            body_height: STAND_HEIGHT,
            dash_timer: 0.0,
            side_timer: 0.0,
            side_sign: 1.0,
            slide_timer: 0.0,
            slide_direction: [0.0; 2],
            jumps_used: 0,
            crawl_toggled: false,
            clock: 0.0,
            initialized: false,
            buffer: ActionBuffer::default(),
            click_order: None,
        }
    }
}

/// Gameplay movement state machine (keyed by `StreamKey::World`). Consumes
/// commands and emits the locomotion mirror plus move/order domain events.
#[derive(Default)]
pub struct LocomotionOperator {
    players: KeyedState<LocomotionState>,
}

impl Operator for LocomotionOperator {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn run(&mut self, ctx: &mut OperatorContext<'_>) {
        let env = ctx.env;
        let key = StreamKey::World;
        let mut axis = [0.0f32; 3];
        let mut look = [0.0f32; 2];
        let mut jump_pressed = false;
        let mut crouch_pressed = false;
        let mut crouch_held = false;
        let mut forward_pressed = false;
        let mut left_pressed = false;
        let mut right_pressed = false;
        let mut attack_pressed = false;
        let mut new_order: Option<[f32; 2]> = None;
        let mut teleport: Option<([f32; 3], bool)> = None;
        for event in ctx.events {
            match &event.payload {
                StreamPayload::Command(Command::MoveIntent { axis: command_axis }) => {
                    axis = *command_axis;
                }
                StreamPayload::Command(Command::Look { delta }) => look = *delta,
                StreamPayload::Command(Command::Jump { pressed, held }) => {
                    jump_pressed |= *pressed;
                    if *held {
                        // held is not used by locomotion beyond edges
                    }
                }
                StreamPayload::Command(Command::Crouch { pressed, held }) => {
                    crouch_pressed |= *pressed;
                    crouch_held |= *held;
                }
                StreamPayload::Command(Command::ForwardPressed) => forward_pressed = true,
                StreamPayload::Command(Command::LeftPressed) => left_pressed = true,
                StreamPayload::Command(Command::RightPressed) => right_pressed = true,
                StreamPayload::Command(Command::Attack) => attack_pressed = true,
                StreamPayload::Command(Command::Teleport { feet, grounded }) => {
                    teleport = Some((*feet, *grounded));
                }
                StreamPayload::Command(Command::MoveTo {
                    key: StreamKey::Character(id),
                    point,
                }) if env.protagonist == Some(*id) => new_order = Some(*point),
                _ => {}
            }
        }
        let physics = ctx.physics;
        let dt = env.dt_seconds.max(0.0);
        let state = self.players.get_mut(key);
        if !state.initialized {
            if let Some(position) = env.protagonist_position {
                state.position = position;
            }
            state.yaw = env.protagonist_yaw;
            state.pitch = env.protagonist_pitch;
            if env.camera_mode == CameraMode::Roam
                && let Some(physics) = physics
                && physics.has_heightmap()
            {
                let x = state.position[0];
                let z = state.position[2];
                state.feet_y = physics.height_at(x, z);
                state.grounded = true;
                state.action = MoveAction::Walk;
                state.eye_height = env.camera_eye_height;
                state.body_height = STAND_HEIGHT;
                state.clock = 0.0;
                state.initialized = true;
            }
        }
        let old_action = state.action;
        let mut domain: Vec<DomainEvent> = Vec::new();
        let mut order_changed = false;

        // A teleport command sets the authoritative feet position directly;
        // pending orders, velocities and action timers are dropped so the
        // mirror written this tick already carries the new pose.
        if let Some((feet, grounded)) = teleport {
            if state.click_order.take().is_some() {
                domain.push(DomainEvent::MoveEnded {
                    key,
                    move_id: MoveId::WalkOrder,
                    reason: MoveEndReason::Interrupted,
                });
            }
            state.position = [feet[0], feet[1] + state.eye_height, feet[2]];
            state.feet_y = feet[1];
            state.grounded = grounded;
            state.action = if grounded {
                MoveAction::Walk
            } else {
                MoveAction::Air
            };
            state.vertical_velocity = 0.0;
            state.horizontal_velocity = [0.0, 0.0];
            state.dash_timer = 0.0;
            state.side_timer = 0.0;
            state.slide_timer = 0.0;
            state.jumps_used = if grounded { 0 } else { 1 };
            state.buffer = ActionBuffer::default();
        }

        // Click-move order bookkeeping: set from MoveTo commands, cancel on
        // direct Embodied input, finish on arrival.
        if let Some(point) = new_order {
            let was_active = state.click_order.is_some();
            state.click_order = Some(point);
            order_changed = true;
            if !was_active {
                domain.push(DomainEvent::MoveStarted {
                    key,
                    move_id: MoveId::WalkOrder,
                });
            }
        }
        if state.click_order.is_some() {
            let point = state.click_order.unwrap();
            let dx = point[0] - state.position[0];
            let dz = point[1] - state.position[2];
            let arrived = (dx * dx + dz * dz).sqrt() < 0.25;
            let direct = env.control != crate::ControlMode::Command
                && (axis.iter().any(|value| value.abs() > 1e-3) || jump_pressed || attack_pressed);
            if arrived || direct {
                state.click_order = None;
                order_changed = true;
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

        if env.control != crate::ControlMode::Command {
            state.yaw += look[0];
            state.pitch = (state.pitch + look[1]).clamp(-MAX_PITCH, MAX_PITCH);
        }
        let roam = env.camera_mode == CameraMode::Roam
            && physics.is_some_and(|physics| physics.has_heightmap());
        if roam {
            let physics = physics.expect("roam requires physics");
            let forward = [(-state.yaw.sin()), (-state.yaw.cos())];
            let right = [state.yaw.cos(), (-state.yaw.sin())];
            state.clock += dt;
            state.dash_timer = (state.dash_timer - dt).max(0.0);
            state.side_timer = (state.side_timer - dt).max(0.0);
            state.slide_timer = (state.slide_timer - dt).max(0.0);
            let clock = state.clock;
            if forward_pressed {
                state.buffer.record(ActionKind::Forward, clock);
            }
            if left_pressed {
                state.buffer.record(ActionKind::Left, clock);
            }
            if right_pressed {
                state.buffer.record(ActionKind::Right, clock);
            }
            if crouch_pressed {
                state.buffer.record(ActionKind::Crouch, clock);
            }
            if jump_pressed {
                state.buffer.record(ActionKind::Jump, clock);
            }

            if state.grounded && !matches!(state.action, MoveAction::Crawl | MoveAction::Slide) {
                if state
                    .buffer
                    .count_in(ActionKind::Forward, clock, DOUBLE_TAP_WINDOW)
                    >= 2
                {
                    state
                        .buffer
                        .consume_all_in(ActionKind::Forward, clock, DOUBLE_TAP_WINDOW);
                    state.action = MoveAction::Dash;
                    state.dash_timer = DASH_TIME;
                } else if state
                    .buffer
                    .count_in(ActionKind::Right, clock, DOUBLE_TAP_WINDOW)
                    >= 2
                {
                    state
                        .buffer
                        .consume_all_in(ActionKind::Right, clock, DOUBLE_TAP_WINDOW);
                    state.action = MoveAction::SideStep;
                    state.side_timer = SIDE_TIME;
                    state.side_sign = 1.0;
                } else if state
                    .buffer
                    .count_in(ActionKind::Left, clock, DOUBLE_TAP_WINDOW)
                    >= 2
                {
                    state
                        .buffer
                        .consume_all_in(ActionKind::Left, clock, DOUBLE_TAP_WINDOW);
                    state.action = MoveAction::SideStep;
                    state.side_timer = SIDE_TIME;
                    state.side_sign = -1.0;
                }
            }

            if state
                .buffer
                .count_in(ActionKind::Crouch, clock, DOUBLE_TAP_WINDOW)
                >= 2
            {
                state
                    .buffer
                    .consume_all_in(ActionKind::Crouch, clock, DOUBLE_TAP_WINDOW);
                state.crawl_toggled = !state.crawl_toggled;
                if state.crawl_toggled {
                    state.action = MoveAction::Crawl;
                } else if state.action == MoveAction::Crawl {
                    state.action = MoveAction::Walk;
                }
            } else if crouch_pressed && state.crawl_toggled {
                state.crawl_toggled = false;
                if state.action == MoveAction::Crawl {
                    state.action = MoveAction::Walk;
                }
            }

            if crouch_pressed
                && state.grounded
                && state.action == MoveAction::Run
                && !state.crawl_toggled
            {
                let raw = [
                    right[0] * axis[0] + forward[0] * axis[2],
                    right[1] * axis[0] + forward[1] * axis[2],
                ];
                let length = (raw[0] * raw[0] + raw[1] * raw[1]).sqrt();
                let direction = if length > 0.05 {
                    [raw[0] / length, raw[1] / length]
                } else {
                    forward
                };
                state.action = MoveAction::Slide;
                state.slide_timer = SLIDE_TIME;
                state.slide_direction = direction;
            }

            match state.action {
                MoveAction::Dash if state.dash_timer <= 0.0 => {
                    state.action = if axis[2] > 0.3 {
                        MoveAction::Run
                    } else {
                        MoveAction::Walk
                    };
                }
                MoveAction::SideStep if state.side_timer <= 0.0 => {
                    state.action = MoveAction::Walk;
                }
                MoveAction::Slide if state.slide_timer <= 0.0 => {
                    state.action = if crouch_held {
                        MoveAction::Crouch
                    } else {
                        MoveAction::Walk
                    };
                }
                MoveAction::Crawl if !state.crawl_toggled => {
                    state.action = MoveAction::Walk;
                }
                MoveAction::Crouch if !crouch_held && !state.crawl_toggled => {
                    state.action = MoveAction::Walk;
                }
                MoveAction::Run if axis[2] <= 0.15 => {
                    state.action = MoveAction::Walk;
                }
                MoveAction::Walk if crouch_held && state.grounded && !state.crawl_toggled => {
                    state.action = MoveAction::Crouch;
                }
                _ => {}
            }

            if state
                .buffer
                .consume_in(ActionKind::Jump, clock, ACTION_BUFFER_WINDOW)
            {
                let grounded_action = state.grounded
                    && matches!(
                        state.action,
                        MoveAction::Walk
                            | MoveAction::Run
                            | MoveAction::Dash
                            | MoveAction::SideStep
                            | MoveAction::Slide
                            | MoveAction::Crouch
                            | MoveAction::Crawl
                    );
                if grounded_action {
                    let was_running = matches!(state.action, MoveAction::Run | MoveAction::Dash);
                    let raw = [
                        right[0] * axis[0] + forward[0] * axis[2],
                        right[1] * axis[0] + forward[1] * axis[2],
                    ];
                    let length = (raw[0] * raw[0] + raw[1] * raw[1]).sqrt();
                    let direction = if length > 0.05 {
                        [raw[0] / length, raw[1] / length]
                    } else {
                        forward
                    };
                    if state.action == MoveAction::Crawl {
                        state.crawl_toggled = false;
                    }
                    if was_running {
                        state.vertical_velocity = LONG_JUMP_SPEED;
                        let speed = env.player_speed * RUN_MULT * 1.15;
                        state.horizontal_velocity = [direction[0] * speed, direction[1] * speed];
                    } else {
                        state.vertical_velocity = JUMP_SPEED;
                        let speed = env.player_speed;
                        state.horizontal_velocity = [direction[0] * speed, direction[1] * speed];
                    }
                    state.grounded = false;
                    state.action = MoveAction::Air;
                    state.jumps_used = 1;
                } else if state.action == MoveAction::Climb {
                    state.vertical_velocity = JUMP_SPEED;
                    state.grounded = false;
                    state.action = MoveAction::Air;
                    state.jumps_used = 1;
                } else if !state.grounded && state.action == MoveAction::Air && state.jumps_used < 2
                {
                    state.vertical_velocity = DOUBLE_JUMP_SPEED;
                    state.jumps_used = 2;
                } else {
                    state.buffer.record(ActionKind::Jump, clock);
                }
            }

            let raw = [
                right[0] * axis[0] + forward[0] * axis[2],
                right[1] * axis[0] + forward[1] * axis[2],
            ];
            let raw_len = (raw[0] * raw[0] + raw[1] * raw[1]).sqrt();
            let move_dir = if raw_len > 1.0 {
                [raw[0] / raw_len, raw[1] / raw_len]
            } else {
                raw
            };
            let click_dir = match state.click_order {
                Some(target) => {
                    let dx = target[0] - state.position[0];
                    let dz = target[1] - state.position[2];
                    let dist = (dx * dx + dz * dz).sqrt();
                    if dist < 0.25 {
                        state.click_order = None;
                        order_changed = true;
                        domain.push(DomainEvent::MoveEnded {
                            key,
                            move_id: MoveId::WalkOrder,
                            reason: MoveEndReason::Finished,
                        });
                        None
                    } else {
                        let dir = [dx / dist, dz / dist];
                        state.yaw = (-dir[0]).atan2(-dir[1]);
                        Some(dir)
                    }
                }
                None => None,
            };
            let body_height = body_height_for(state.action);
            let mut horizontal_velocity = if let Some(dir) = click_dir {
                [dir[0] * env.player_speed, dir[1] * env.player_speed]
            } else {
                match state.action {
                    MoveAction::Dash => [
                        forward[0] * env.player_speed * DASH_MULT,
                        forward[1] * env.player_speed * DASH_MULT,
                    ],
                    MoveAction::SideStep => [
                        right[0] * state.side_sign * env.player_speed * SIDE_MULT,
                        right[1] * state.side_sign * env.player_speed * SIDE_MULT,
                    ],
                    MoveAction::Slide => {
                        let ratio = (state.slide_timer / SLIDE_TIME).clamp(0.0, 1.0);
                        let factor = env.player_speed * SLIDE_MULT * (0.35 + 0.65 * ratio);
                        [
                            state.slide_direction[0] * factor,
                            state.slide_direction[1] * factor,
                        ]
                    }
                    MoveAction::Run => [
                        move_dir[0] * env.player_speed * RUN_MULT,
                        move_dir[1] * env.player_speed * RUN_MULT,
                    ],
                    MoveAction::Crouch => [
                        move_dir[0] * env.player_speed * CROUCH_MULT,
                        move_dir[1] * env.player_speed * CROUCH_MULT,
                    ],
                    MoveAction::Crawl => [
                        move_dir[0] * env.player_speed * CRAWL_MULT,
                        move_dir[1] * env.player_speed * CRAWL_MULT,
                    ],
                    MoveAction::Air => {
                        let mut velocity = state.horizontal_velocity;
                        if move_dir[0] * move_dir[0] + move_dir[1] * move_dir[1] > 1e-6 {
                            velocity[0] += move_dir[0] * env.player_speed * AIR_CONTROL * dt;
                            velocity[1] += move_dir[1] * env.player_speed * AIR_CONTROL * dt;
                            let limit = env.player_speed * RUN_MULT * 1.15;
                            let length =
                                (velocity[0] * velocity[0] + velocity[1] * velocity[1]).sqrt();
                            if length > limit {
                                velocity[0] = velocity[0] / length * limit;
                                velocity[1] = velocity[1] / length * limit;
                            }
                        }
                        velocity
                    }
                    MoveAction::Climb => [
                        move_dir[0] * env.player_speed * 0.15,
                        move_dir[1] * env.player_speed * 0.15,
                    ],
                    MoveAction::Walk => [
                        move_dir[0] * env.player_speed,
                        move_dir[1] * env.player_speed,
                    ],
                }
            };
            if !horizontal_velocity[0].is_finite() || !horizontal_velocity[1].is_finite() {
                horizontal_velocity = [0.0; 2];
            }
            state.horizontal_velocity = horizontal_velocity;

            let from = [state.position[0], state.position[2]];
            let desired = [
                from[0] + horizontal_velocity[0] * dt,
                from[1] + horizontal_velocity[1] * dt,
            ];
            let resolved = physics.resolve(from, desired, state.feet_y, PLAYER_RADIUS, body_height);
            let [next_x, next_z] = physics.clamp_point(resolved[0], resolved[1]);
            let forward_held = axis[2] > 0.3;
            let climb_top =
                physics.climbable_top(next_x, next_z, state.feet_y, PLAYER_RADIUS, STAND_HEIGHT);

            if state.action == MoveAction::Climb {
                if !forward_held || climb_top.is_none() {
                    state.action = MoveAction::Air;
                    state.grounded = false;
                    state.vertical_velocity = 0.0;
                } else {
                    state.feet_y += CLIMB_SPEED * dt;
                    state.vertical_velocity = 0.0;
                    state.grounded = false;
                    state.jumps_used = 1;
                }
            } else if forward_held
                && !matches!(
                    state.action,
                    MoveAction::Crouch | MoveAction::Crawl | MoveAction::Slide
                )
                && let Some(top) = climb_top
                && top > state.feet_y + 0.05
            {
                state.action = MoveAction::Climb;
                state.vertical_velocity = 0.0;
                state.grounded = false;
                state.feet_y += CLIMB_SPEED * dt;
            }

            if state.action != MoveAction::Climb {
                if state.grounded {
                    let terrain = physics.height_at(next_x, next_z);
                    let support = physics.support_height(
                        next_x,
                        next_z,
                        PLAYER_RADIUS,
                        state.feet_y + 0.05,
                        terrain,
                    );
                    if state.feet_y > support + 0.5 {
                        state.grounded = false;
                        state.action = MoveAction::Air;
                        state.vertical_velocity = 0.0;
                    } else {
                        state.feet_y = support;
                        state.vertical_velocity = 0.0;
                    }
                }
                if !state.grounded && state.action == MoveAction::Air {
                    let steps = ((dt / 0.05).ceil() as usize).clamp(1, 16);
                    let step_dt = dt / steps as f32;
                    for _ in 0..steps {
                        let previous = state.feet_y;
                        state.vertical_velocity -= GRAVITY * step_dt;
                        let next = previous + state.vertical_velocity * step_dt;
                        let terrain = physics.height_at(next_x, next_z);
                        let support = physics.support_height(
                            next_x,
                            next_z,
                            PLAYER_RADIUS,
                            previous + 0.05,
                            terrain,
                        );
                        let hit_terrain = next <= terrain;
                        let hit_support = state.vertical_velocity <= 0.0 && next <= support;
                        if hit_terrain || hit_support {
                            state.feet_y = support.max(terrain);
                            state.vertical_velocity = 0.0;
                            state.grounded = true;
                            state.jumps_used = 0;
                            state.action = if state.crawl_toggled {
                                MoveAction::Crawl
                            } else if crouch_held {
                                MoveAction::Crouch
                            } else {
                                MoveAction::Walk
                            };
                            break;
                        }
                        state.feet_y = next;
                    }
                }
            }

            state.body_height = body_height_for(state.action);
            state.eye_height = eye_height_for(state.action, env.camera_eye_height);
            state.position[0] = next_x;
            state.position[2] = next_z;
            state.position[1] = state.feet_y + state.eye_height;
        } else {
            let local = [axis[0], axis[1], -axis[2]];
            let world_direction = rotate_y(state.yaw, local);
            let speed = env.player_speed * dt;
            state.position[0] += world_direction[0] * speed;
            state.position[1] += world_direction[1] * speed;
            state.position[2] += world_direction[2] * speed;
        }

        if state.action != old_action {
            if let Some(move_id) = move_id_for_action(old_action) {
                domain.push(DomainEvent::MoveEnded {
                    key,
                    move_id,
                    reason: MoveEndReason::Finished,
                });
            }
            if let Some(move_id) = move_id_for_action(state.action) {
                domain.push(DomainEvent::MoveStarted { key, move_id });
            }
        }

        let mirror = LocomotionMirror {
            position: state.position,
            yaw: state.yaw,
            pitch: state.pitch,
            action: state.action,
            feet_y: state.feet_y,
            vertical_velocity: state.vertical_velocity,
            grounded: state.grounded,
            horizontal_velocity: state.horizontal_velocity,
            eye_height: state.eye_height,
            body_height: state.body_height,
            dash_timer: state.dash_timer,
            side_timer: state.side_timer,
            side_sign: state.side_sign,
            slide_timer: state.slide_timer,
            slide_direction: state.slide_direction,
            jumps_used: state.jumps_used,
            crawl_toggled: state.crawl_toggled,
            clock: state.clock,
            click_target: state.click_order,
        };
        ctx.outputs.push(StreamOutput::Locomotion(mirror));
        if order_changed {
            ctx.outputs.push(StreamOutput::MoveOrder {
                key,
                point: state.click_order,
            });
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

fn rotate_y(yaw: f32, v: [f32; 3]) -> [f32; 3] {
    let (sin_y, cos_y) = yaw.sin_cos();
    // Quat::from_euler(YXZ, yaw, pitch, 0) on a local vector with pitch=0.
    [
        v[0] * cos_y + v[2] * sin_y,
        v[1],
        -v[0] * sin_y + v[2] * cos_y,
    ]
}

fn move_id_for_action(action: MoveAction) -> Option<MoveId> {
    match action {
        MoveAction::Dash => Some(MoveId::Dash),
        MoveAction::SideStep => Some(MoveId::SideStep),
        MoveAction::Slide => Some(MoveId::Slide),
        MoveAction::Crawl => Some(MoveId::Crawl),
        MoveAction::Air => Some(MoveId::Air),
        MoveAction::Climb => Some(MoveId::Climb),
        _ => None,
    }
}
