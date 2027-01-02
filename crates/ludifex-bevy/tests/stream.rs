//! Stream-processing event-trace tests (ADR-0039): deterministic golden traces
//! over ticks of source events/commands, asserting commands, moves/stat
//! domain events, mirrors and reset semantics without Bevy systems.

use bevy::input::keyboard::KeyCode;
use ludifex_bevy::locomotion::PhysicsWorld;
use ludifex_bevy::stream::{LudifexStream, StreamEnv, StreamRuntime};
use ludifex_bevy::vocabulary::StreamOutput;
use ludifex_bevy::vocabulary::{
    Command, DomainEvent, InputProjection, MoveEndReason, MoveId, PointerObservation, RawInput,
    StatId, StreamKey,
};
use ludifex_bevy::{ActionState, CameraMode, ControlMode, MoveAction};

struct FlatPhysics {
    ground: f32,
}

impl PhysicsWorld for FlatPhysics {
    fn has_heightmap(&self) -> bool {
        true
    }
    fn height_at(&self, _x: f32, _z: f32) -> f32 {
        self.ground
    }
    fn clamp_point(&self, x: f32, z: f32) -> [f32; 2] {
        [x, z]
    }
    fn resolve(
        &self,
        _from: [f32; 2],
        desired: [f32; 2],
        _feet_y: f32,
        _radius: f32,
        _body_height: f32,
    ) -> [f32; 2] {
        desired
    }
    fn support_height(&self, _x: f32, _z: f32, _radius: f32, _up_to: f32, terrain: f32) -> f32 {
        terrain
    }
    fn climbable_top(
        &self,
        _x: f32,
        _z: f32,
        _feet_y: f32,
        _radius: f32,
        _stand_height: f32,
    ) -> Option<f32> {
        None
    }
}

fn key_name(key: StreamKey) -> String {
    match key {
        StreamKey::World => "world".to_string(),
        StreamKey::Character(id) => format!("char{id}"),
    }
}

fn fmt_f32(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 {
        "0.00".to_string()
    } else {
        format!("{rounded:.2}")
    }
}

fn fmt_command(command: &Command) -> String {
    match command {
        Command::Select {
            ids,
            additive,
            toggle,
        } => format!("command select ids={ids:?} additive={additive} toggle={toggle}"),
        Command::MoveTo { key, point } => format!(
            "command move_to {} [{}]",
            key_name(*key),
            point.map(fmt_f32).join(",")
        ),
        other => format!("command {other:?}"),
    }
}

fn fmt_domain(event: &DomainEvent) -> String {
    match event {
        DomainEvent::MoveStarted { key, move_id } => {
            format!(
                "domain move_started {} {}",
                key_name(*key),
                move_name(*move_id)
            )
        }
        DomainEvent::MoveEnded {
            key,
            move_id,
            reason,
        } => format!(
            "domain move_ended {} {} {}",
            key_name(*key),
            move_name(*move_id),
            move_reason(*reason)
        ),
        DomainEvent::StatChanged {
            key,
            stat,
            delta,
            value,
        } => format!(
            "domain stat_changed {} {} {}{} {}",
            key_name(*key),
            stat_name(*stat),
            if *delta >= 0.0 { "+" } else { "" },
            fmt_f32(*delta),
            fmt_f32(*value)
        ),
    }
}

fn move_name(id: MoveId) -> &'static str {
    match id {
        MoveId::FlyingKick => "FlyingKick",
        MoveId::SpinKick => "SpinKick",
        MoveId::WalkOrder => "WalkOrder",
        MoveId::Dash => "Dash",
        MoveId::SideStep => "SideStep",
        MoveId::Slide => "Slide",
        MoveId::Crawl => "Crawl",
        MoveId::Air => "Air",
        MoveId::Climb => "Climb",
    }
}

fn move_reason(reason: MoveEndReason) -> &'static str {
    match reason {
        MoveEndReason::Finished => "finished",
        MoveEndReason::Grounded => "grounded",
        MoveEndReason::Interrupted => "interrupted",
    }
}

fn stat_name(stat: StatId) -> &'static str {
    match stat {
        StatId::Rage => "rage",
    }
}

fn fmt_input(projection: &InputProjection) -> Option<String> {
    if *projection == InputProjection::default() {
        return None;
    }
    Some(format!(
        "input move=[{}] look=[{}] jump={}/{} crouch={}/{} fwd={} left={} right={} attack={} steer={}",
        projection.move_axis.map(fmt_f32).join(","),
        projection.look_delta.map(fmt_f32).join(","),
        projection.jump_pressed,
        projection.jump_held,
        projection.crouch_pressed,
        projection.crouch_held,
        projection.forward_pressed,
        projection.left_pressed,
        projection.right_pressed,
        projection.attack_pressed,
        fmt_f32(projection.wheel_steps),
    ))
}

struct TraceStep {
    final_locomotion: Option<ludifex_bevy::locomotion::LocomotionMirror>,
    final_action: Option<ludifex_bevy::LudifexAction>,
}

/// Scripted runtime harness: feeds ticks of raw events/commands, formats a
/// compact event trace (input edges, outbound commands, moves/stats, mirror
/// changes) and feeds locomotion observations back into `StreamEnv`.
struct Harness {
    runtime: StreamRuntime,
    env: StreamEnv,
    physics: FlatPhysics,
    tick: u64,
    trace: Vec<String>,
    last_action: Option<ActionState>,
    last_locomotion: Option<(MoveAction, bool, Option<[f32; 2]>)>,
    sync_observations: bool,
}

impl Harness {
    fn new(env: StreamEnv) -> Self {
        Self {
            runtime: LudifexStream::default().runtime,
            env,
            physics: FlatPhysics { ground: 10.0 },
            tick: 0,
            trace: Vec::new(),
            last_action: None,
            last_locomotion: None,
            sync_observations: true,
        }
    }

    fn step(&mut self, raw: Vec<RawInput>, commands: Vec<Command>) -> TraceStep {
        self.tick += 1;
        let outputs =
            self.runtime
                .tick_with_inputs(self.tick, &self.env, raw, commands, Some(&self.physics));
        let mut lines = Vec::new();
        for output in &outputs {
            match output {
                StreamOutput::Input(projection) => {
                    if let Some(line) = fmt_input(projection) {
                        lines.push(line);
                    }
                }
                StreamOutput::Command(command) => lines.push(fmt_command(command)),
                StreamOutput::Domain(event) => lines.push(fmt_domain(event)),
                StreamOutput::MoveOrder { point, .. } => lines.push(format!(
                    "order {}",
                    match point {
                        Some(point) => format!("[{}]", point.map(fmt_f32).join(",")),
                        None => "none".to_string(),
                    }
                )),
                StreamOutput::Action(action) => {
                    let changed = self.last_action.is_some_and(|last| last != action.state);
                    if changed {
                        lines.push(format!("action {:?}", action.state));
                    }
                    self.last_action = Some(action.state);
                }
                StreamOutput::Locomotion(mirror) => {
                    let summary = (mirror.action, mirror.grounded, mirror.click_target);
                    if self.last_locomotion != Some(summary) {
                        lines.push(format!(
                            "loco {:?} grounded={} click={}",
                            mirror.action,
                            mirror.grounded,
                            match mirror.click_target {
                                Some(point) => {
                                    format!("[{}]", point.map(fmt_f32).join(","))
                                }
                                None => "none".to_string(),
                            }
                        ));
                        self.last_locomotion = Some(summary);
                    }
                }
            }
        }
        let step = TraceStep {
            final_locomotion: outputs.iter().rev().find_map(|output| match output {
                StreamOutput::Locomotion(mirror) => Some(mirror.clone()),
                _ => None,
            }),
            final_action: outputs.iter().rev().find_map(|output| match output {
                StreamOutput::Action(action) => Some(action.clone()),
                _ => None,
            }),
        };
        for line in &lines {
            self.trace.push(format!("{}: {line}", self.tick));
        }
        if let (true, Some(mirror)) = (self.sync_observations, &step.final_locomotion) {
            self.env.grounded = mirror.grounded;
            self.env.airborne = mirror.action == MoveAction::Air;
            self.env.protagonist_position = Some(mirror.position);
            self.env.protagonist_yaw = mirror.yaw;
            self.env.protagonist_pitch = mirror.pitch;
        }
        step
    }

    fn reset(&mut self) {
        self.runtime.reset();
        self.last_action = None;
        self.last_locomotion = None;
        self.tick = 0;
        self.trace.clear();
    }
}

fn embodied_env() -> StreamEnv {
    StreamEnv {
        protagonist: Some(0),
        protagonist_position: Some([0.0, 11.7, 0.0]),
        player_speed: 3.2,
        camera_eye_height: 1.7,
        camera_mode: CameraMode::Roam,
        dt_seconds: 0.05,
        ..Default::default()
    }
}

fn command_env() -> StreamEnv {
    StreamEnv {
        control: ControlMode::Command,
        selection_locked: false,
        selected: vec![0, 2],
        protagonist: Some(0),
        protagonist_position: Some([0.0, 11.7, 0.0]),
        player_speed: 3.2,
        camera_eye_height: 1.7,
        camera_mode: CameraMode::Roam,
        dt_seconds: 0.05,
        ..Default::default()
    }
}

#[test]
fn pointer_selection_and_move_order_golden_trace() {
    let mut h = Harness::new(command_env());
    let box_select = h.step(
        vec![RawInput::Pointer(PointerObservation::BoxSelect {
            ids: vec![0, 2],
            additive: false,
        })],
        vec![],
    );
    assert_eq!(
        h.trace,
        vec![
            "1: command select ids=[0, 2] additive=false toggle=false",
            "1: loco Walk grounded=true click=none",
        ]
    );
    assert!(box_select.final_locomotion.is_some());

    h.step(
        vec![RawInput::Pointer(PointerObservation::Click {
            target: Some(1),
            ground: Some([1.0, 2.0]),
            additive: true,
        })],
        vec![],
    );
    assert_eq!(
        h.trace[2],
        "2: command select ids=[1] additive=true toggle=true"
    );

    // Empty-ground click sends every selected character there; character 0 is
    // the protagonist, so its order enters the locomotion operator.
    let ground_click = h.step(
        vec![RawInput::Pointer(PointerObservation::Click {
            target: None,
            ground: Some([0.5, 0.0]),
            additive: false,
        })],
        vec![],
    );
    assert!(
        h.trace
            .iter()
            .any(|line| line == "3: command move_to char0 [0.50,0.00]")
    );
    assert!(
        h.trace
            .iter()
            .any(|line| line == "3: command move_to char2 [0.50,0.00]")
    );
    assert!(h.trace.iter().any(|line| line == "3: order [0.50,0.00]"));
    assert!(
        h.trace
            .iter()
            .any(|line| line == "3: domain move_started world WalkOrder")
    );
    assert_eq!(
        ground_click.final_locomotion.unwrap().click_target,
        Some([0.5, 0.0])
    );

    // Walking 0.16 m/tick at 0.05 s: 0.16, 0.32, then arrival (< 0.25 m) on
    // the next tick clears the mirror and finishes the order.
    h.step(vec![], vec![]);
    let arrival = h.step(vec![], vec![]);
    assert!(h.trace.iter().any(|line| line == "5: order none"));
    assert!(
        h.trace
            .iter()
            .any(|line| line == "5: domain move_ended world WalkOrder finished")
    );
    let arrival_mirror = arrival.final_locomotion.unwrap();
    assert_eq!(arrival_mirror.click_target, None);
    let position = arrival_mirror.position;
    assert!((position[0] - 0.32).abs() < 0.01, "{position:?}");
}

#[test]
fn locked_observer_click_orders_the_protagonist() {
    let mut env = command_env();
    env.selection_locked = true;
    env.selected.clear();
    let mut h = Harness::new(env);
    h.step(
        vec![RawInput::Pointer(PointerObservation::Click {
            target: None,
            ground: Some([1.0, 2.0]),
            additive: false,
        })],
        vec![],
    );
    assert_eq!(h.trace[0], "1: command move_to char0 [1.00,2.00]");
    assert_eq!(h.trace[1], "1: loco Walk grounded=true click=[1.00,2.00]");
    assert_eq!(h.trace[2], "1: order [1.00,2.00]");
    assert_eq!(h.trace[3], "1: domain move_started world WalkOrder");
}

#[test]
fn combat_and_locomotion_golden_trace_is_deterministic() {
    fn run() -> (Vec<String>, TraceStep, Option<ActionState>, f32) {
        let mut h = Harness::new(embodied_env());
        // Walk forward one tick.
        h.step(vec![RawInput::KeyDown(KeyCode::KeyW)], vec![]);
        // Jump: locomotion enters Air.
        h.step(vec![RawInput::KeyDown(KeyCode::Space)], vec![]);
        // Attack while airborne: combat action enters FlyingKick.
        let kick = h.step(vec![RawInput::KeyDown(KeyCode::KeyF)], vec![]);
        // Wheel during the flying kick: SpinKick + rage +10.
        let spin = h.step(vec![RawInput::Wheel { steps: 1.0 }], vec![]);
        // Let gravity land the player, then one extra tick for the grounded
        // observation to reset the action state.
        let mut landed = None;
        for _ in 0..40 {
            let step = h.step(vec![], vec![]);
            if step
                .final_locomotion
                .as_ref()
                .is_some_and(|mirror| mirror.grounded)
            {
                landed = Some(step);
                break;
            }
        }
        let landed = landed.expect("player lands");
        let _ = landed;
        let after_land = h.step(vec![], vec![]);
        (
            h.trace.clone(),
            spin,
            kick.final_action.map(|action| action.state),
            after_land
                .final_action
                .map_or(0.0, |action| action.remaining),
        )
    }
    let first = run();
    let second = run();
    assert_eq!(
        first.0, second.0,
        "identical inputs must produce identical traces"
    );
    assert_eq!(first.2, Some(ActionState::FlyingKick));
    let trace = &first.0;
    assert!(
        trace
            .iter()
            .any(|line| line == "4: domain move_ended world FlyingKick interrupted")
    );
    assert!(
        trace
            .iter()
            .any(|line| line == "4: domain move_started world SpinKick")
    );
    assert!(
        trace
            .iter()
            .any(|line| line == "4: domain stat_changed world rage +10.00 10.00")
    );
    assert!(
        trace
            .iter()
            .any(|line| line.contains("domain move_ended world Air finished"))
    );
    assert!(
        trace
            .iter()
            .any(|line| line.contains("domain move_ended world SpinKick grounded"))
    );
    assert_eq!(first.3, 0.0);
    assert!(first.1.final_locomotion.is_some());
}

#[test]
fn reset_clears_operator_state_and_trace_restarts() {
    let mut h = Harness::new(embodied_env());
    h.step(vec![RawInput::KeyDown(KeyCode::Space)], vec![]);
    let air = h.step(vec![], vec![]);
    assert_eq!(
        air.final_locomotion.unwrap().action,
        MoveAction::Air,
        "jump enters Air before reset"
    );
    h.reset();
    let first_after_reset = h.step(vec![], vec![]);
    assert!(
        first_after_reset.final_locomotion.unwrap().grounded,
        "reset re-seeds locomotion from physics/env"
    );
    assert_eq!(
        first_after_reset.final_action.unwrap().state,
        ActionState::Idle
    );
    assert!(
        h.trace
            .iter()
            .any(|line| line.starts_with("1: loco Walk grounded=true"))
    );
}
