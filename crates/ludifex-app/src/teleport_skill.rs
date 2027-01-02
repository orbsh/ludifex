//! Observer-mode teleport skill: a ground cursor skill.
//!
//! Default key `LudifexInputMap::teleport` (T) arms the skill in Observer mode;
//! a ground cursor appears under the mouse (a circle with a short vertical
//! centre line, world-sized from the camera so its screen size does not change
//! with camera distance) and a left click teleports the protagonist to the
//! clicked ground point through the normal staged teleport (ADR-0034,
//! ADR-0038). Esc, T again, a right click, switching mode or entering Build
//! cancels it.

use bevy::camera::RenderTarget;
use bevy::image::Image;
use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{
    AuxMode, LudifexConsole, LudifexInputMap, LudifexModes, LudifexWorld, MainMode,
    PlayerLocomotion,
};

use crate::build_kind::{LineSegments, push_ground_line};
use crate::screen_lines::{screen_line_mesh, view_line_metrics, world_units_per_pixel};
use crate::viewport_frame::{ViewportFrame, ray_from_screen};
use crate::{CHARACTER_RING_RGB, FollowCamera, LudifexPlayer, MarkerRegistry, TeleportState};

/// Ground cursor circle radius and centre-line length, in render-target pixels
/// (constant on-screen size at any camera distance).
const CURSOR_RADIUS_PIXELS: f32 = 15.0;
const CURSOR_CENTER_LINE_PIXELS: f32 = 14.0;
const CURSOR_CIRCLE_SEGMENTS: usize = 40;
const CURSOR_LINE_WIDTH_PIXELS: f32 = 1.4;
const CURSOR_LIFT: f32 = 0.16;
const GROUND_RAY_DISTANCE: f32 = 400.0;

#[derive(Resource, Default)]
pub(crate) struct TeleportSkill {
    pub active: bool,
    pub cursor_ground: Option<[f32; 2]>,
}

#[derive(Resource)]
struct TeleportCursorVisual {
    entity: Entity,
    handle: Option<Handle<BevyMesh>>,
}

pub struct LudifexTeleportSkillPlugin;

impl Plugin for LudifexTeleportSkillPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TeleportSkill>()
            .add_systems(Startup, spawn_teleport_cursor)
            .add_systems(
                Update,
                (
                    teleport_skill_hotkeys,
                    sync_teleport_cursor,
                    teleport_skill_click.after(crate::selection::collect_pointer_observations),
                )
                    .chain(),
            );
    }
}

fn spawn_teleport_cursor(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        metallic: 0.0,
        perceptual_roughness: 0.8,
        reflectance: 0.0,
        ..default()
    });
    let entity = commands
        .spawn((
            MeshMaterial3d(material),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    commands.insert_resource(TeleportCursorVisual {
        entity,
        handle: None,
    });
}

fn teleport_skill_hotkeys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    input_map: Option<Res<LudifexInputMap>>,
    console: Res<LudifexConsole>,
    modes: Res<LudifexModes>,
    mut skill: ResMut<TeleportSkill>,
) {
    let available = modes.main == MainMode::Observer && !modes.has_aux(AuxMode::Build);
    if !available {
        if skill.active {
            skill.active = false;
        }
        return;
    }
    if console.open || console.help_open {
        return;
    }
    let Some(keys) = keys else {
        return;
    };
    let key = input_map
        .map(|map| map.teleport)
        .unwrap_or(KeyCode::KeyT);
    if keys.just_pressed(key) {
        skill.active = !skill.active;
        skill.cursor_ground = None;
        return;
    }
    if skill.active && keys.just_pressed(KeyCode::Escape) {
        skill.active = false;
        skill.cursor_ground = None;
    }
}

/// Circle plus centre line on the ground, sized from the camera so the
/// on-screen size is constant across camera distances. `line_dir` is the
/// horizontal unit direction of the camera forward (screen-up on the ground).
pub(crate) fn cursor_marker_segments(
    center: [f32; 2],
    map: &ludifex_world::HeightMap,
    eye: Vec3,
    target_height: f32,
    fov_y: f32,
    line_dir: [f32; 2],
) -> Vec<(Vec3, Vec3)> {
    let mut mesh = LineSegments::default();
    let center_world = Vec3::new(
        center[0],
        map.height_at(center[0], center[1]),
        center[1],
    );
    let units_per_pixel = world_units_per_pixel(center_world, eye, target_height, fov_y);
    let radius = CURSOR_RADIUS_PIXELS * units_per_pixel;
    let point = |angle: f32| -> [f32; 2] {
        [
            center[0] + angle.cos() * radius,
            center[1] + angle.sin() * radius,
        ]
    };
    for index in 0..CURSOR_CIRCLE_SEGMENTS {
        let a0 = index as f32 / CURSOR_CIRCLE_SEGMENTS as f32 * std::f32::consts::TAU;
        let a1 = (index + 1) as f32 / CURSOR_CIRCLE_SEGMENTS as f32 * std::f32::consts::TAU;
        push_ground_line(&mut mesh, point(a0), point(a1), CURSOR_LIFT, map);
    }
    let half = CURSOR_CENTER_LINE_PIXELS * 0.5 * units_per_pixel;
    let a = [
        center[0] - line_dir[0] * half,
        center[1] - line_dir[1] * half,
    ];
    let b = [
        center[0] + line_dir[0] * half,
        center[1] + line_dir[1] * half,
    ];
    push_ground_line(&mut mesh, a, b, CURSOR_LIFT, map);
    mesh.segments
}

#[allow(clippy::too_many_arguments)]
fn sync_teleport_cursor(
    mut skill: ResMut<TeleportSkill>,
    world: Res<LudifexWorld>,
    frame: Res<ViewportFrame>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    metrics: Query<(&GlobalTransform, &Projection, &RenderTarget), With<FollowCamera>>,
    images: Res<Assets<Image>>,
    time: Option<Res<Time>>,
    mut visual: ResMut<TeleportCursorVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut commands: Commands,
) {
    let hide = |commands: &mut Commands| {
        commands
            .entity(visual.entity)
            .insert(Visibility::Hidden);
    };
    if !skill.active {
        skill.cursor_ground = None;
        hide(&mut commands);
        return;
    }
    let Some(window) = windows.iter().next() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        skill.cursor_ground = None;
        hide(&mut commands);
        return;
    };
    let Some((camera, camera_transform)) = cameras.iter().next() else {
        return;
    };
    let ground = ray_from_screen(&frame, camera, camera_transform, cursor).and_then(
        |(origin, direction)| {
            let hit = world.0.heightmap()?.raycast(
                origin.to_array(),
                direction.to_array(),
                GROUND_RAY_DISTANCE,
            )?;
            Some([hit[0], hit[2]])
        },
    );
    if skill.cursor_ground != ground {
        skill.cursor_ground = ground;
    }
    let Some(center) = ground else {
        hide(&mut commands);
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let Some((global, projection, target)) = metrics.iter().next() else {
        return;
    };
    let (eye, target_height, fov_y) = view_line_metrics(global, projection, target, &images);
    let forward = camera_transform.rotation() * Vec3::NEG_Z;
    let horizontal = [forward.x, forward.z];
    let horizontal_length = (horizontal[0] * horizontal[0] + horizontal[1] * horizontal[1]).sqrt();
    let line_dir = if horizontal_length > 1e-3 {
        [
            horizontal[0] / horizontal_length,
            horizontal[1] / horizontal_length,
        ]
    } else {
        [0.0, 1.0]
    };
    let segments = cursor_marker_segments(center, map, eye, target_height, fov_y, line_dir);
    if segments.is_empty() {
        hide(&mut commands);
        return;
    }
    let elapsed = time.map(|time| time.elapsed_secs()).unwrap_or(0.0);
    let [r, g, b] = CHARACTER_RING_RGB;
    let mesh = screen_line_mesh(
        &segments,
        eye,
        target_height,
        fov_y,
        CURSOR_LINE_WIDTH_PIXELS,
        Color::srgb(r, g, b),
        elapsed,
    );
    let needs_new = visual
        .handle
        .as_ref()
        .is_none_or(|handle| !meshes.contains(handle));
    if needs_new {
        let handle = meshes.add(mesh);
        visual.handle = Some(handle.clone());
        commands
            .entity(visual.entity)
            .insert((Mesh3d(handle), Visibility::Inherited));
    } else if let Some(handle) = visual.handle.clone() {
        if let Some(mut existing) = meshes.get_mut(&handle) {
            *existing = mesh;
        }
        commands
            .entity(visual.entity)
            .insert((Mesh3d(handle), Visibility::Inherited));
    }
}

#[allow(clippy::too_many_arguments)]
fn teleport_skill_click(
    mut skill: ResMut<TeleportSkill>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut console: ResMut<LudifexConsole>,
    world: Res<LudifexWorld>,
    modes: Res<LudifexModes>,
    mut teleport: ResMut<TeleportState>,
    mut markers: ResMut<MarkerRegistry>,
    locomotion: Res<PlayerLocomotion>,
    players: Query<(&Transform, &LudifexPlayer)>,
) {
    if !skill.active || console.open || console.help_open {
        return;
    }
    if modes.main != MainMode::Observer || modes.has_aux(AuxMode::Build) {
        skill.active = false;
        return;
    }
    if buttons.just_pressed(MouseButton::Right) {
        skill.active = false;
        skill.cursor_ground = None;
        return;
    }
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    if teleport.phase.is_some() {
        return;
    }
    let Some([x, z]) = skill.cursor_ground else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    if !map.contains_point(x, z) {
        return;
    }
    let target = Vec3::new(x, map.height_at(x, z), z);
    let source = players
        .iter()
        .next()
        .map(|(transform, _)| {
            Vec3::new(
                transform.translation.x,
                transform.translation.y - locomotion.eye_height.max(1.7),
                transform.translation.z,
            )
        })
        .unwrap_or(target);
    markers.record_teleport(target.to_array());
    crate::begin_teleport(
        &mut teleport,
        source,
        target,
        false,
        world.0.heightmap(),
    );
    crate::push_console_line(
        &mut console,
        "teleport",
        &format!(
            "teleporting to cursor @({:.1},{:.1},{:.1})",
            target.x, target.y, target.z
        ),
    );
    skill.active = false;
    skill.cursor_ground = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludifex_world::HeightMap;

    #[test]
    fn cursor_marker_keeps_constant_screen_size_across_camera_distances() {
        let map = HeightMap::new_flat(64, 1.0, 0.0);
        let center = [30.0, 30.0];
        let fov = 0.785;
        let height = 900.0;
        let near_eye = Vec3::new(30.0, 20.0, 50.0);
        let far_eye = Vec3::new(30.0, 40.0, 100.0);
        let reach = |segments: &[(Vec3, Vec3)]| {
            segments
                .iter()
                .flat_map(|(a, b)| [*a, *b])
                .map(|point| {
                    ((point.x - center[0]).powi(2) + (point.z - center[1]).powi(2)).sqrt()
                })
                .fold(0.0f32, f32::max)
        };
        let center_world = Vec3::new(center[0], 0.0, center[1]);
        for eye in [near_eye, far_eye] {
            let segments =
                cursor_marker_segments(center, &map, eye, height, fov, [0.0, 1.0]);
            let radius_pixels =
                reach(&segments) / world_units_per_pixel(center_world, eye, height, fov);
            assert!(
                (radius_pixels - CURSOR_RADIUS_PIXELS).abs() < 0.2,
                "cursor circle radius in screen pixels should be constant, got {radius_pixels}"
            );
            // Circle plus centre line.
            assert!(segments.len() > CURSOR_CIRCLE_SEGMENTS);
        }
    }

    #[test]
    fn teleport_skill_hotkey_arms_and_click_teleports_to_the_cursor() {
        let mut app = App::new();
        app.init_resource::<TeleportSkill>()
            .init_resource::<TeleportState>()
            .init_resource::<MarkerRegistry>()
            .init_resource::<PlayerLocomotion>()
            .init_resource::<LudifexConsole>()
            .init_resource::<LudifexModes>()
            .init_resource::<LudifexWorld>()
            .init_resource::<LudifexInputMap>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, (teleport_skill_hotkeys, teleport_skill_click));
        app.world_mut()
            .resource_mut::<LudifexWorld>()
            .0
            .set_heightmap(HeightMap::new_flat(64, 1.0, 2.0));
        app.world_mut()
            .resource_mut::<LudifexModes>()
            .set_main(MainMode::Observer)
            .unwrap();

        // T arms the skill.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyT);
        app.update();
        assert!(app.world().resource::<TeleportSkill>().active);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();

        // A left click on the ground cursor starts the staged teleport there.
        app.world_mut()
            .resource_mut::<TeleportSkill>()
            .cursor_ground = Some([10.0, 12.0]);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        let skill = app.world().resource::<TeleportSkill>();
        assert!(!skill.active);
        let teleport = app.world().resource::<TeleportState>();
        assert!(matches!(teleport.phase, Some(crate::TeleportPhase::Exit)));
        let target = teleport.target.expect("teleport target");
        assert!((target.x - 10.0).abs() < 1e-4);
        assert!((target.y - 2.0).abs() < 1e-4);
        assert!((target.z - 12.0).abs() < 1e-4);
    }

    #[test]
    fn teleport_skill_cancels_on_escape_and_without_observer_mode() {
        let mut app = App::new();
        app.init_resource::<TeleportSkill>()
            .init_resource::<TeleportState>()
            .init_resource::<MarkerRegistry>()
            .init_resource::<PlayerLocomotion>()
            .init_resource::<LudifexConsole>()
            .init_resource::<LudifexModes>()
            .init_resource::<LudifexWorld>()
            .init_resource::<LudifexInputMap>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, (teleport_skill_hotkeys, teleport_skill_click));
        app.world_mut()
            .resource_mut::<LudifexModes>()
            .set_main(MainMode::Observer)
            .unwrap();
        app.world_mut().resource_mut::<TeleportSkill>().active = true;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert!(!app.world().resource::<TeleportSkill>().active);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();

        // Switching to Build or another main mode disarms the skill.
        app.world_mut().resource_mut::<TeleportSkill>().active = true;
        app.world_mut()
            .resource_mut::<LudifexModes>()
            .set_aux(AuxMode::Build, true)
            .unwrap();
        app.update();
        assert!(!app.world().resource::<TeleportSkill>().active);
        app.world_mut().resource_mut::<TeleportSkill>().active = true;
        app.world_mut()
            .resource_mut::<LudifexModes>()
            .set_main(MainMode::Embodied)
            .unwrap();
        app.update();
        assert!(!app.world().resource::<TeleportSkill>().active);
    }

}
