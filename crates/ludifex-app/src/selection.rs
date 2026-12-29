//! Mouse character picking and box selection for the RTS control mode.
//!
//! RPG fixes one protagonist; selection clicks and drag boxes are ignored there
//! (left click remains the terrain sculpt tool). In RTS mode left click picks a
//! character, drag draws a screen-space selection box and selects every
//! character whose torso projection falls inside; Shift toggles/adds. Because
//! Bevy UI coordinates, `Window::cursor_position`, and camera
//! `viewport_to_world`/`world_to_viewport` share the top-left viewport origin,
//! the box rectangle is directly usable for both projection filtering and UI
//! drawing.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{ControlMode, LudifexCamera, LudifexConsole, LudifexInputCapture};

use crate::viewport_frame::{
    ViewportFrame, frame_hit, ray_from_screen, screen_to_viewport_uv, world_to_frame_screen,
};
use crate::{CharacterActor, FollowCamera};

const DRAG_THRESHOLD: f32 = 6.0;
const TORSO_HEIGHT: f32 = 0.95;

#[derive(Resource, Default, Debug, Clone)]
pub(crate) struct SelectionDrag {
    pub start: Option<Vec2>,
    pub current: Vec2,
    pub dragging: bool,
    pub additive: bool,
}

#[derive(Component)]
struct SelectionBoxUi;

pub struct LudifexSelectionPlugin;

impl Plugin for LudifexSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelectionDrag>()
            .add_systems(Startup, spawn_selection_box)
            .add_systems(
                Update,
                (mouse_character_selection, update_selection_box_ui).chain(),
            );
    }
}

fn spawn_selection_box(mut commands: Commands) {
    commands.spawn((
        SelectionBoxUi,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: px(0),
            height: px(0),
            border: UiRect::all(px(1)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.42, 0.76, 1.0, 0.12)),
        BorderColor::all(Color::srgba(0.68, 0.90, 1.0, 0.9)),
        GlobalZIndex(60),
        Visibility::Hidden,
    ));
}

fn update_selection_box_ui(
    drag: Res<SelectionDrag>,
    mut boxes: Query<(&mut Node, &mut Visibility), With<SelectionBoxUi>>,
) {
    for (mut node, mut visibility) in &mut boxes {
        let Some(start) = drag.start else {
            *visibility = Visibility::Hidden;
            continue;
        };
        if !drag.dragging {
            *visibility = Visibility::Hidden;
            continue;
        }
        let min = start.min(drag.current);
        let max = start.max(drag.current);
        node.left = px(min.x);
        node.top = px(min.y);
        node.width = px((max.x - min.x).max(0.0));
        node.height = px((max.y - min.y).max(0.0));
        *visibility = Visibility::Inherited;
    }
}

/// Sphere pick around the torso: returns the nearest character hit by the ray.
pub(crate) fn pick_character(
    origin: Vec3,
    direction: Vec3,
    actors: &[(u32, Vec3)],
) -> Option<(u32, f32)> {
    let direction = direction.normalize_or_zero();
    if direction == Vec3::ZERO {
        return None;
    }
    let mut best: Option<(u32, f32)> = None;
    for &(id, position) in actors {
        let center = position + Vec3::Y * TORSO_HEIGHT;
        let offset = origin - center;
        let b = offset.dot(direction);
        let c = offset.dot(offset) - 0.78 * 0.78;
        let discriminant = b * b - c;
        if discriminant < 0.0 {
            continue;
        }
        let root = discriminant.sqrt();
        let near = -b - root;
        let far = -b + root;
        let t = if near >= 0.0 {
            near
        } else if far >= 0.0 {
            0.0
        } else {
            continue;
        };
        if best.is_none_or(|(_, best_t)| t < best_t) {
            best = Some((id, t));
        }
    }
    best
}

/// Projects characters through the camera and the viewport frame transform,
/// returning those whose torso lies inside the inclusive screen rectangle.
pub(crate) fn box_selected(
    frame: &ViewportFrame,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    actors: &[(u32, Vec3)],
    rect_min: Vec2,
    rect_max: Vec2,
) -> Vec<u32> {
    let mut selected = Vec::new();
    for &(id, position) in actors {
        let center = position + Vec3::Y * TORSO_HEIGHT;
        let Some(screen) = world_to_frame_screen(frame, camera, camera_transform, center) else {
            continue;
        };
        if screen.x >= rect_min.x
            && screen.x <= rect_max.x
            && screen.y >= rect_min.y
            && screen.y <= rect_max.y
        {
            selected.push(id);
        }
    }
    selected.sort_unstable();
    selected
}

fn apply_choice(console: &mut LudifexConsole, picked: Vec<u32>, additive: bool) {
    let mut next = if additive {
        console.selected_characters.clone()
    } else {
        Vec::new()
    };
    for id in picked {
        if !next.contains(&id) {
            next.push(id);
        }
    }
    if next != console.selected_characters {
        console.selected_characters = next;
        console.selected = None;
    }
    console.revision = console.revision.wrapping_add(1);
}

fn toggle_choice(console: &mut LudifexConsole, id: Option<u32>, additive: bool) {
    let mut next = if additive {
        console.selected_characters.clone()
    } else {
        Vec::new()
    };
    if let Some(id) = id {
        if additive && next.contains(&id) {
            next.retain(|selected| *selected != id);
        } else if !next.contains(&id) {
            next.push(id);
        }
    }
    if next != console.selected_characters {
        console.selected_characters = next;
        console.selected = None;
    }
    console.revision = console.revision.wrapping_add(1);
}

#[allow(clippy::too_many_arguments)]
fn mouse_character_selection(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    camera_cfg: Res<LudifexCamera>,
    capture: Res<LudifexInputCapture>,
    window: Single<&Window, With<PrimaryWindow>>,
    frame: Res<ViewportFrame>,
    cameras: Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    actors: Query<(&CharacterActor, &Transform)>,
    mut console: ResMut<LudifexConsole>,
    mut drag: ResMut<SelectionDrag>,
) {
    let active = camera_cfg.control == ControlMode::Rts && !capture.0;
    if !active {
        drag.start = None;
        drag.dragging = false;
        return;
    }
    let Some(cursor) = window.cursor_position() else {
        drag.start = None;
        drag.dragging = false;
        return;
    };
    let additive = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if buttons.just_pressed(MouseButton::Left) {
        if frame_hit(&frame, cursor).is_some() || screen_to_viewport_uv(&frame, cursor).is_none() {
            // Frame border/handles are for moving/scaling/rotating the
            // viewport; clicks outside the viewport do not select characters.
            drag.start = None;
            drag.dragging = false;
            return;
        }
        drag.start = Some(cursor);
        drag.current = cursor;
        drag.dragging = false;
        drag.additive = additive;
        return;
    }
    let Some(start) = drag.start else {
        return;
    };
    drag.current = cursor;
    if cursor.distance(start) > DRAG_THRESHOLD {
        drag.dragging = true;
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    let dragging = drag.dragging;
    let drag_additive = drag.additive || additive;
    drag.start = None;
    drag.dragging = false;
    let Some((camera, camera_transform)) = cameras.iter().next() else {
        return;
    };
    let actor_list: Vec<(u32, Vec3)> = actors
        .iter()
        .map(|(actor, transform)| (actor.id, transform.translation))
        .collect();
    if dragging {
        let min = start.min(cursor);
        let max = start.max(cursor);
        let ids = box_selected(&frame, camera, camera_transform, &actor_list, min, max);
        apply_choice(&mut console, ids, drag_additive);
    } else {
        let Some((origin, direction)) = ray_from_screen(&frame, camera, camera_transform, cursor)
        else {
            return;
        };
        let picked = pick_character(origin, direction, &actor_list);
        toggle_choice(&mut console, picked.map(|(id, _)| id), drag_additive);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_pick_prefers_the_nearest_torso_and_misses_empty_space() {
        let actors = vec![
            (0, Vec3::new(0.0, 0.0, 0.0)),
            (1, Vec3::new(0.0, 0.0, -5.0)),
        ];
        let hit = pick_character(Vec3::new(0.0, 1.0, 10.0), Vec3::NEG_Z, &actors);
        assert_eq!(hit.map(|(id, _)| id), Some(0));
        let miss = pick_character(Vec3::new(10.0, 1.0, 10.0), Vec3::NEG_Z, &actors);
        assert_eq!(miss, None);
        let behind = pick_character(Vec3::new(0.0, 1.0, 10.0), Vec3::Z, &actors);
        assert_eq!(behind, None);
    }
}
