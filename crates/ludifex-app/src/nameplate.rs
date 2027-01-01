//! Floating character name tags.
//!
//! Generic: any entity with a [`Nameplate`] component gets a screen-space
//! label spawned via [`spawn_nameplate`]; the label is projected above the
//! entity every frame through the 3D viewport camera and hidden when the
//! point leaves the viewport.

use bevy::prelude::*;

use crate::FollowCamera;
use crate::viewport_frame::{ViewportFrame, world_to_frame_screen};

const LABEL_WIDTH: f32 = 150.0;
const LABEL_HEIGHT: f32 = 20.0;

/// A floating name tag attached to an entity (character marker).
#[derive(Component, Clone, Debug)]
pub(crate) struct Nameplate {
    /// World-space height above the entity origin where the tag anchors.
    pub height: f32,
}

#[derive(Component)]
struct NameplateLabel {
    target: Entity,
}

pub struct LudifexNameplatePlugin;

impl Plugin for LudifexNameplatePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sync_nameplates);
    }
}

/// Spawns a persistent UI label for `target`. The owning entity needs a
/// [`Nameplate`] component with the displayed text and anchor height.
pub(crate) fn spawn_nameplate(commands: &mut Commands, target: Entity, text: &str) {
    commands
        .spawn((
            NameplateLabel { target },
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: px(LABEL_WIDTH),
                height: px(LABEL_HEIGHT),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.62)),
            GlobalZIndex(55),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(text),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.97, 1.0)),
            ));
        });
}

#[allow(clippy::type_complexity)]
fn sync_nameplates(
    frame: Res<ViewportFrame>,
    cameras: Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    nameplates: Query<(&Nameplate, &Transform, Option<&Visibility>), Without<NameplateLabel>>,
    mut labels: Query<(Entity, &NameplateLabel, &mut Node, &mut Visibility)>,
    mut commands: Commands,
) {
    let Some((camera, camera_transform)) = cameras.iter().next() else {
        return;
    };
    for (label_entity, label, mut node, mut visibility) in &mut labels {
        let Ok((plate, transform, target_visibility)) = nameplates.get(label.target) else {
            commands.entity(label_entity).despawn();
            continue;
        };
        let hidden = target_visibility.is_some_and(|visibility| *visibility == Visibility::Hidden);
        let projected = (!hidden)
            .then(|| {
                let anchor = transform.translation + Vec3::Y * plate.height;
                world_to_frame_screen(&frame, camera, camera_transform, anchor)
            })
            .flatten();
        match projected {
            Some(screen) => {
                node.left = px(screen.x - LABEL_WIDTH * 0.5);
                node.top = px(screen.y - LABEL_HEIGHT);
                *visibility = Visibility::Inherited;
            }
            None => {
                *visibility = Visibility::Hidden;
            }
        }
    }
}
