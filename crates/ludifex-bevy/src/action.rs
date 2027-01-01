//! Action system: state-derived combat actions layered on top of locomotion.
//!
//! Locomotion (`MoveAction`) supplies the current movement state; action
//! inputs (attack edge and the first-class mouse wheel) supply the columns.
//! Actions do not rewrite movement, they only decide the active combat state
//! and its angular direction.

use bevy::prelude::*;

use crate::{MoveAction, PlayerInput, PlayerLocomotion};

/// Duration of a flying kick before it ends into the idle action state.
pub const FLYING_KICK_TIME: f32 = 0.55;
/// Duration of a spin kick once entered from a flying kick.
pub const SPIN_KICK_TIME: f32 = 0.45;
/// Late part of a flying kick where the wheel no longer opens a spin kick.
/// The wheel is only accepted while the flying kick still has more than this
/// much time left (the effective window prerequisite).
pub const SPIN_KICK_ENTRY_MIN_REMAINING: f32 = 0.15;
/// Angular speed of a spin kick, radians per second.
pub const SPIN_KICK_SPEED: f32 = 14.0;

/// Active combat action. `Idle` is the neutral state that leaves locomotion
/// fully in control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionState {
    #[default]
    Idle,
    FlyingKick,
    SpinKick,
}

/// Persistent action state for the player.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct LudifexAction {
    pub state: ActionState,
    /// Time left in the current action, seconds.
    pub remaining: f32,
    /// Spin kick direction: -1 or +1 (0 when not spinning).
    pub spin_direction: i8,
    /// Current visual spin angle in radians, wrapped to `[0, TAU)`.
    pub spin_angle: f32,
}

impl LudifexAction {
    /// Whether an action currently owns the mouse wheel (so the wheel steers
    /// the action instead of zooming the camera).
    pub fn owns_wheel(&self) -> bool {
        self.state != ActionState::Idle
    }

    /// Whether the action can currently enter a spin kick from a flying kick.
    pub fn can_enter_spin_kick(&self) -> bool {
        self.state == ActionState::FlyingKick && self.remaining > SPIN_KICK_ENTRY_MIN_REMAINING
    }

    fn reset(&mut self) {
        self.state = ActionState::Idle;
        self.remaining = 0.0;
        self.spin_direction = 0;
        self.spin_angle = 0.0;
    }

    /// Advance the action state machine one frame from locomotion and input.
    pub fn step(&mut self, input: &PlayerInput, locomotion: &PlayerLocomotion, dt: f32) {
        let dt = dt.max(0.0);
        if locomotion.grounded {
            if self.state != ActionState::Idle {
                self.reset();
            }
            return;
        }
        match self.state {
            ActionState::Idle => {
                if input.attack_pressed && locomotion.action == MoveAction::Air {
                    self.state = ActionState::FlyingKick;
                    self.remaining = FLYING_KICK_TIME;
                    self.spin_direction = 0;
                    self.spin_angle = 0.0;
                }
            }
            ActionState::FlyingKick => {
                if input.wheel_steps != 0.0 && self.can_enter_spin_kick() {
                    self.state = ActionState::SpinKick;
                    self.remaining = SPIN_KICK_TIME;
                    self.spin_direction = if input.wheel_steps > 0.0 { 1 } else { -1 };
                    self.spin_angle = 0.0;
                } else {
                    self.remaining -= dt;
                    if self.remaining <= 0.0 {
                        self.reset();
                    }
                }
            }
            ActionState::SpinKick => {
                if input.wheel_steps != 0.0 {
                    self.spin_direction = if input.wheel_steps > 0.0 { 1 } else { -1 };
                }
                self.spin_angle = (self.spin_angle
                    + f32::from(self.spin_direction) * SPIN_KICK_SPEED * dt)
                    .rem_euclid(std::f32::consts::TAU);
                self.remaining -= dt;
                if self.remaining <= 0.0 {
                    self.reset();
                }
            }
        }
    }
}

/// One leg participating in a kick clash. `spin_direction` is the angular
/// direction of the kick: -1, 0 or +1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegContact {
    pub actor: u8,
    pub spin_direction: i8,
    /// If this leg reaches the opponent's effective body part, the victim id.
    pub hits_effective_part: Option<u8>,
    /// Whether this leg is physically in contact with the opponent's leg.
    pub legs_collide: bool,
}

/// Result of resolving a leg-to-leg kick contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClashOutcome {
    Miss,
    /// Opposite angular directions: both kicks cancel and stop.
    Cancel,
    /// Same angular direction: both kicks bounce apart.
    Bounce,
    /// Otherwise the leg hitting an effective body part scores a hit.
    Hit {
        attacker: u8,
        victim: u8,
    },
}

/// Resolve a kick clash by angular direction first, then effective-part hit.
///
/// - Legs colliding with opposite directions (`a * b < 0`) cancel both actions.
/// - Legs colliding with the same direction (`a * b > 0`) bounce apart.
/// - Other cases (no leg collision or a zero direction) fall back to whether a
///   leg reaches an effective body part.
pub fn resolve_leg_clash(a: LegContact, b: LegContact) -> ClashOutcome {
    if a.legs_collide && b.legs_collide {
        let product = i16::from(a.spin_direction.signum()) * i16::from(b.spin_direction.signum());
        if product < 0 {
            return ClashOutcome::Cancel;
        }
        if product > 0 {
            return ClashOutcome::Bounce;
        }
    }
    if let Some(victim) = a.hits_effective_part {
        return ClashOutcome::Hit {
            attacker: a.actor,
            victim,
        };
    }
    if let Some(victim) = b.hits_effective_part {
        return ClashOutcome::Hit {
            attacker: b.actor,
            victim,
        };
    }
    ClashOutcome::Miss
}

/// Advances the player action state once per frame from the locomotion state
/// and input edges.
pub fn drive_actions(
    time: Option<Res<Time>>,
    input: Res<PlayerInput>,
    locomotion: Res<PlayerLocomotion>,
    mut action: ResMut<LudifexAction>,
) {
    let dt = time
        .map_or(input.delta_seconds, |time| time.delta_secs())
        .max(0.0);
    action.step(&input, &locomotion, dt);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn airborne_locomotion() -> PlayerLocomotion {
        PlayerLocomotion {
            action: MoveAction::Air,
            grounded: false,
            ..Default::default()
        }
    }

    #[test]
    fn flying_kick_requires_air_and_wheel_enters_spin_kick_only_during_flying_kick() {
        let mut action = LudifexAction::default();
        let mut input = PlayerInput::default();
        let mut locomotion = PlayerLocomotion::default();
        input.attack_pressed = true;
        action.step(&input, &locomotion, 0.016);
        assert_eq!(
            action.state,
            ActionState::Idle,
            "grounded attack cannot kick"
        );

        locomotion = airborne_locomotion();
        action.step(&input, &locomotion, 0.016);
        assert_eq!(action.state, ActionState::FlyingKick);

        input.attack_pressed = false;
        input.wheel_steps = 1.0;
        action.step(&input, &locomotion, 0.016);
        assert_eq!(action.state, ActionState::SpinKick);
        assert_eq!(action.spin_direction, 1);

        // A wheel input outside flying/spin kick does not start anything.
        let mut idle = LudifexAction::default();
        idle.step(&input, &locomotion, 0.016);
        assert_eq!(idle.state, ActionState::Idle);

        // Spin kick expires back to idle.
        input.wheel_steps = 0.0;
        for _ in 0..40 {
            action.step(&input, &locomotion, 0.05);
        }
        assert_eq!(action.state, ActionState::Idle);
    }

    #[test]
    fn leg_clash_resolves_direction_first_then_effective_part_hit() {
        let base = LegContact {
            actor: 0,
            spin_direction: 1,
            hits_effective_part: None,
            legs_collide: true,
        };
        let other = LegContact {
            actor: 1,
            spin_direction: -1,
            hits_effective_part: Some(0),
            legs_collide: true,
        };
        assert_eq!(resolve_leg_clash(base, other), ClashOutcome::Cancel);
        assert_eq!(
            resolve_leg_clash(
                base,
                LegContact {
                    spin_direction: 1,
                    ..other
                }
            ),
            ClashOutcome::Bounce
        );
        let hit = LegContact {
            actor: 0,
            spin_direction: 1,
            hits_effective_part: Some(1),
            legs_collide: false,
        };
        assert_eq!(
            resolve_leg_clash(
                hit,
                LegContact {
                    legs_collide: false,
                    ..other
                }
            ),
            ClashOutcome::Hit {
                attacker: 0,
                victim: 1
            }
        );
        assert_eq!(
            resolve_leg_clash(
                LegContact {
                    hits_effective_part: None,
                    ..hit
                },
                LegContact {
                    hits_effective_part: None,
                    ..other
                }
            ),
            ClashOutcome::Miss
        );
    }
}
