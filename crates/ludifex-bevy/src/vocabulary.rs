//! Stream vocabulary (ADR-0039 items 12–13): source events, commands, moves,
//! state changes and outbound sink events.
//!
//! Every event is `(tick, key, payload)` and every payload is one of the
//! enums here — no strings, no `Any`. Operators and engine frontends agree on
//! this module; engine adapters (Bevy now, others later) translate their raw
//! input and scene observations into these types and map outbound outputs
//! back through a bridge.

use bevy::prelude::{KeyCode, Message};

use crate::action::LudifexAction;
use crate::locomotion::LocomotionMirror;

/// Stable gameplay key (never a Bevy `Entity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamKey {
    World,
    Character(u32),
}

/// Device-level raw input event.
#[derive(Debug, Clone, PartialEq)]
pub enum RawInput {
    KeyDown(KeyCode),
    KeyUp(KeyCode),
    MouseMotion {
        dx: f32,
        dy: f32,
    },
    Wheel {
        steps: f32,
    },
    /// Scene observation resolved by the engine sensor layer (for example the
    /// pointer raycast picking a character or the ground).
    Pointer(PointerObservation),
}

/// Pointer observation after the engine picked the scene under the cursor.
#[derive(Debug, Clone, PartialEq)]
pub enum PointerObservation {
    /// Left click: `target` is the picked character, `ground` is the clicked
    /// ground point (or the target's foot position when a character was hit).
    Click {
        target: Option<u32>,
        ground: Option<[f32; 2]>,
        additive: bool,
    },
    /// Selection box released with the characters inside it.
    BoxSelect { ids: Vec<u32>, additive: bool },
}

/// Semantic command produced by mode-aware binding (and pointer binding).
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    MoveIntent {
        axis: [f32; 3],
    },
    Look {
        delta: [f32; 2],
    },
    Jump {
        pressed: bool,
        held: bool,
    },
    Crouch {
        pressed: bool,
        held: bool,
    },
    ForwardPressed,
    LeftPressed,
    RightPressed,
    Attack,
    /// Mouse wheel / steering input steps (positive = up).
    Steer {
        steps: f32,
    },
    /// Pointer selection: `toggle` is the single-click toggle semantics,
    /// otherwise it is the box-selection replace/union semantics.
    Select {
        ids: Vec<u32>,
        additive: bool,
        toggle: bool,
    },
    /// Click-to-move order for one character key.
    MoveTo {
        key: StreamKey,
        point: [f32; 2],
    },
    /// Teleport the protagonist to an explicit feet position; the operator
    /// owns position/feet_y, so teleports enter through the stream instead of
    /// writing ECS mirrors the next fixed tick would overwrite.
    Teleport {
        feet: [f32; 3],
        grounded: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamPayload {
    Raw(RawInput),
    Command(Command),
    Domain(DomainEvent),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamEvent {
    pub tick: u64,
    pub key: StreamKey,
    pub payload: StreamPayload,
}

/// Move vocabulary emitted when a stateful operator turns commands plus
/// character state into a combat move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveId {
    FlyingKick,
    SpinKick,
    /// Click-to-move order walking the protagonist toward a ground point.
    WalkOrder,
    Dash,
    SideStep,
    Slide,
    Crawl,
    Air,
    Climb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveEndReason {
    Finished,
    Grounded,
    Interrupted,
}

/// Gameplay stats owned by keyed stream state; ECS/UI only observe mirrors
/// and these deltas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatId {
    Rage,
}

/// Abstract semantic events outbound to presentation/state sinks (ADR-0039
/// item 12): "protagonist used spin kick", "rage +10".
#[derive(Message, Debug, Clone, PartialEq)]
pub enum DomainEvent {
    MoveStarted {
        key: StreamKey,
        move_id: MoveId,
    },
    MoveEnded {
        key: StreamKey,
        move_id: MoveId,
        reason: MoveEndReason,
    },
    StatChanged {
        key: StreamKey,
        stat: StatId,
        delta: f32,
        value: f32,
    },
}

/// Projection written into `PlayerInput` by the ECS sink.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputProjection {
    pub move_axis: [f32; 3],
    pub look_delta: [f32; 2],
    pub jump_pressed: bool,
    pub jump_held: bool,
    pub crouch_pressed: bool,
    pub crouch_held: bool,
    pub forward_pressed: bool,
    pub left_pressed: bool,
    pub right_pressed: bool,
    pub attack_pressed: bool,
    pub wheel_steps: f32,
}

/// Outbound sink events drained by the engine bridge.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamOutput {
    Input(InputProjection),
    Action(LudifexAction),
    /// Commands that need an engine-side effect (selection, move orders).
    Command(Command),
    /// Semantic move/stat events for mirrors, UI and state management.
    Domain(DomainEvent),
    /// Move-order mirror for the protagonist (None clears the order).
    MoveOrder {
        key: StreamKey,
        point: Option<[f32; 2]>,
    },
    /// Locomotion state mirror written to PlayerLocomotion/Transform.
    Locomotion(LocomotionMirror),
}
