//! Combat action types and clash rules (ADR-0032, ADR-0039).
//!
//! The state machine itself lives in the stream operator
//! (`stream::CombatActionOperator`); `LudifexAction` is the read-only ECS
//! mirror written by the stream sink. Locomotion supplies the movement state
//! and action inputs (attack edge, mouse wheel) supply the columns; actions do
//! not rewrite movement, they only decide the active combat state and its
//! angular direction.

use bevy::prelude::*;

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

/// ECS mirror of the player's combat action state (owned by the stream
/// operator; only the stream sink writes it).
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

#[cfg(test)]
mod tests {
    use super::*;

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
