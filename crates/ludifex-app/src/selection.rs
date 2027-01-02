//! Click-to-move, mouse character picking and box selection for the RTS/MOBA
//! control mode.
//!
//! Both top-down modes use the left mouse button for orders:
//! - MOBA locks selection and focus to the protagonist: clicking the ground
//!   or a character issues a walk order for the protagonist.
//! - RTS frees selection: clicking a character selects it (Shift toggles),
//!   dragging draws a selection box, and clicking empty ground sends every
//!   selected character walking to that point (the protagonist through
//!   `ClickMoveTarget`, other actors through `CharacterMoveOrders`).
//!
//! Because Bevy UI coordinates, `Window::cursor_position`, and camera
//! projections share the top-left viewport origin, the selection box is
//! directly usable for both projection filtering and UI drawing.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{
    ClickMoveTarget, ControlMode, LudifexCamera, LudifexCharacters, LudifexConsole,
    LudifexInputCapture, LudifexObstacles, LudifexWorld,
};

use crate::viewport_frame::{ViewportFrame, ray_from_screen, screen_to_viewport_uv, world_to_frame_screen};
use crate::{CharacterActor, FollowCamera};

const DRAG_THRESHOLD: f32 = 6.0;
const TORSO_HEIGHT: f32 = 0.95;
const CHARACTER_WALK_SPEED: f32 = 3.2;
const ARRIVE_DISTANCE: f32 = 0.25;
const GROUND_RAY_DISTANCE: f32 = 400.0;

#[derive(Resource, Default, Debug, Clone)]
pub(crate) struct SelectionDrag {
    pub start: Option<Vec2>,
    pub current: Vec2,
    pub dragging: bool,
    pub additive: bool,
}

/// Pending click-to-move orders for non-protagonist characters (RTS multi
/// selection). The protagonist walks through `ClickMoveTarget` instead.
#[derive(Resource, Default, Debug, Clone)]
pub(crate) struct CharacterMoveOrders {
    pub orders: std::collections::HashMap<u32, [f32; 2]>,
}

#[derive(Component)]
struct SelectionBoxUi;

pub struct LudifexSelectionPlugin;

impl Plugin for LudifexSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelectionDrag>()
            .init_resource::<CharacterMoveOrders>()
            .add_systems(Startup, spawn_selection_box)
            .add_systems(
                Update,
                (
                    mouse_character_selection,
                    drive_character_move_orders,
                    update_selection_box_ui,
                )
                    .chain(),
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

/// Ground point under the cursor via the heightmap raycast.
fn ground_hit(
    world: &LudifexWorld,
    origin: Vec3,
    direction: Vec3,
) -> Option<[f32; 2]> {
    let hit = world
        .0
        .heightmap()?
        .raycast(origin.to_array(), direction.to_array(), GROUND_RAY_DISTANCE)?;
    Some([hit[0], hit[2]])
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
    world: Res<LudifexWorld>,
    characters: Res<LudifexCharacters>,
    mut console: ResMut<LudifexConsole>,
    mut drag: ResMut<SelectionDrag>,
    mut move_target: ResMut<ClickMoveTarget>,
    mut orders: ResMut<CharacterMoveOrders>,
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
    let actor_list: Vec<(u32, Vec3)> = actors
        .iter()
        .map(|(actor, transform)| (actor.id, transform.translation))
        .collect();
    if camera_cfg.selection_locked {
        // MOBA: selection is locked to the protagonist; every left click is a
        // walk order (character target or ground point).
        drag.start = None;
        drag.dragging = false;
        if !buttons.just_pressed(MouseButton::Left) {
            return;
        }
        let Some((camera, camera_transform)) = cameras.iter().next() else {
            return;
        };
        let Some((origin, direction)) = ray_from_screen(&frame, camera, camera_transform, cursor)
        else {
            return;
        };
        if let Some((id, _)) = pick_character(origin, direction, &actor_list)
            && let Some((_, transform)) = actors.iter().find(|(actor, _)| actor.id == id)
        {
            move_target.0 = Some([transform.translation.x, transform.translation.z]);
            return;
        }
        if let Some(point) = ground_hit(&world, origin, direction) {
            move_target.0 = Some(point);
        }
        return;
    }
    if buttons.just_pressed(MouseButton::Left) {
        // Clicks outside the viewport do not start selection.
        if screen_to_viewport_uv(&frame, cursor).is_none() {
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
    if dragging {
        let min = start.min(cursor);
        let max = start.max(cursor);
        let ids = box_selected(&frame, camera, camera_transform, &actor_list, min, max);
        apply_choice(&mut console, ids, drag_additive);
        return;
    }
    let Some((origin, direction)) = ray_from_screen(&frame, camera, camera_transform, cursor) else {
        return;
    };
    let picked = pick_character(origin, direction, &actor_list);
    if picked.is_some() {
        toggle_choice(&mut console, picked.map(|(id, _)| id), drag_additive);
        return;
    }
    // Empty ground click: send the current selection walking there.
    let Some(point) = ground_hit(&world, origin, direction) else {
        return;
    };
    let protagonist = characters.protagonist();
    for id in &console.selected_characters {
        if Some(*id) == protagonist {
            move_target.0 = Some(point);
        } else {
            orders.orders.insert(*id, point);
        }
    }
}

/// Walks non-protagonist characters toward their click-move orders on the
/// heightmap with obstacle resolution; the protagonist is driven by
/// `drive_player` through `ClickMoveTarget`.
fn drive_character_move_orders(
    time: Option<Res<Time>>,
    camera: Res<LudifexCamera>,
    world: Res<LudifexWorld>,
    obstacles: Res<LudifexObstacles>,
    mut orders: ResMut<CharacterMoveOrders>,
    mut actors: Query<(&CharacterActor, &mut Transform)>,
) {
    if camera.control != ControlMode::Rts {
        if !orders.orders.is_empty() {
            orders.orders.clear();
        }
        return;
    }
    if orders.orders.is_empty() {
        return;
    }
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let dt = time
        .map(|time| time.delta_secs())
        .unwrap_or(0.016)
        .clamp(0.0, 0.1);
    let mut arrived = Vec::new();
    for (actor, mut transform) in &mut actors {
        if actor.id == 0 {
            continue;
        }
        let Some(&target) = orders.orders.get(&actor.id) else {
            continue;
        };
        let from = [transform.translation.x, transform.translation.z];
        let dx = target[0] - from[0];
        let dz = target[1] - from[1];
        let dist = (dx * dx + dz * dz).sqrt();
        if dist < ARRIVE_DISTANCE {
            arrived.push(actor.id);
            continue;
        }
        let step = (CHARACTER_WALK_SPEED * dt).min(dist);
        let desired = [from[0] + dx / dist * step, from[1] + dz / dist * step];
        let resolved = obstacles.resolve(
            from,
            desired,
            transform.translation.y,
            ludifex_bevy::PLAYER_RADIUS,
            1.7,
        );
        let [x, z] = map.clamp_point(resolved[0], resolved[1]);
        transform.translation.x = x;
        transform.translation.z = z;
        transform.translation.y = map.height_at(x, z);
        transform.rotation = Quat::from_rotation_y((-dx).atan2(-dz));
    }
    for id in arrived {
        orders.orders.remove(&id);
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

    #[test]
    fn other_characters_walk_toward_their_order_and_arrive() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<LudifexCamera>()
            .init_resource::<LudifexWorld>()
            .init_resource::<LudifexObstacles>()
            .init_resource::<CharacterMoveOrders>()
            .add_systems(Update, drive_character_move_orders);
        app.world_mut()
            .resource_mut::<LudifexWorld>()
            .0
            .set_heightmap(ludifex_world::HeightMap::new_flat(64, 1.0, 0.0));
        let mut camera = app.world_mut().resource_mut::<LudifexCamera>();
        camera.control = ControlMode::Rts;
        let actor = app
            .world_mut()
            .spawn((CharacterActor { id: 2 }, Transform::from_xyz(10.0, 0.0, 10.0)))
            .id();
        app.world_mut()
            .resource_mut::<CharacterMoveOrders>()
            .orders
            .insert(2, [12.0, 10.0]);
        for _ in 0..4 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(100));
            app.update();
        }
        let transform = app.world().get::<Transform>(actor).unwrap();
        assert!(transform.translation.x > 10.5, "{:?}", transform.translation);
        assert!((transform.translation.z - 10.0).abs() < 1e-3);
        for _ in 0..12 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(100));
            app.update();
        }
        let transform = app.world().get::<Transform>(actor).unwrap();
        assert!((transform.translation.x - 12.0).abs() <= 0.26, "{:?}", transform.translation);
        assert!(
            app.world()
                .resource::<CharacterMoveOrders>()
                .orders
                .is_empty()
        );
    }
}
