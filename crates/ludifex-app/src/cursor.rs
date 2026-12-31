//! Custom self-drawn pointer shapes (screen-space UI strips).
//!
//! The system cursor is hidden in gameplay/build modes; this layer draws a
//! context-specific pointer at the cursor position with a moving diagonal
//! highlight: a StarCraft-style geometric arrow for selection/RTS, a shoot
//! crosshair, a segmented telekinesis ring, and build tools draw a ground cross
//! in the 3D line layer instead (no screen pointer).

use bevy::math::Rot2;
use bevy::prelude::*;
use bevy::ui::UiSystems;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{
    AuxMode, ControlMode, LudifexCamera, LudifexConsole, LudifexModes, LudifexPointerMode,
    MainMode, PointerMode,
};

use crate::build::{BuildMode, BuildState};
use crate::screen_lines::highlight_color;
use crate::ui::CursorPreference;

const LINE_THICKNESS: f32 = 1.8;
/// Self-drawn pointer image (`assets/ui/cursor-ss.png`): the Grab3D reference
/// was the arrow/plane, horizontally flipped so its tip points upper-left.
const POINTER_IMAGE_PATH: &str = "ui/cursor-ss.png";
const POINTER_IMAGE_WIDTH: f32 = 44.0;
const POINTER_IMAGE_HEIGHT: f32 = 41.0;
/// Hotspot (tip) inside the cursor image, in logical pixels.
const POINTER_HOTSPOT: Vec2 = Vec2::new(2.6, 2.6);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PointerShape {
    None,
    Arrow,
    Crosshair,
    GrabRing,
}

#[derive(Component)]
struct PointerLineNode;

#[derive(Component)]
struct PointerImageNode;

#[derive(Resource, Default)]
struct PointerLinePool {
    entities: Vec<Entity>,
}

pub struct LudifexCursorPlugin;

impl Plugin for LudifexCursorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PointerLinePool>()
            .add_systems(Startup, spawn_pointer_image)
            .add_systems(PostUpdate, draw_custom_pointer.before(UiSystems::Layout));
    }
}

fn spawn_pointer_image(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        PointerImageNode,
        ImageNode::new(asset_server.load(POINTER_IMAGE_PATH)),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: px(POINTER_IMAGE_WIDTH),
            height: px(POINTER_IMAGE_HEIGHT),
            ..default()
        },
        GlobalZIndex(91),
        Visibility::Hidden,
    ));
}

fn choose_shape(
    mode: PointerMode,
    build: &BuildState,
    camera: &LudifexCamera,
    preference: &CursorPreference,
    console: &LudifexConsole,
    modes: &LudifexModes,
) -> PointerShape {
    if console.open || console.help_open {
        // UI text entry and help keep the system cursor.
        return PointerShape::None;
    }
    if modes.main == MainMode::Shoot {
        return PointerShape::Crosshair;
    }
    if matches!(modes.main, MainMode::God | MainMode::Assets) {
        return PointerShape::Arrow;
    }
    if modes.main == MainMode::Rpg && modes.has_aux(AuxMode::Shoot) {
        return PointerShape::Crosshair;
    }
    match mode {
        PointerMode::Arrow => PointerShape::Arrow,
        PointerMode::Shoot => PointerShape::Crosshair,
        PointerMode::Grab => PointerShape::GrabRing,
        PointerMode::Auto => match modes.main {
            MainMode::Rts | MainMode::Moba => PointerShape::Arrow,
            MainMode::Build => match build.mode {
                BuildMode::Terrain => PointerShape::None,
                BuildMode::Kind if build.active_ground_pointer => {
                    // Ground tools draw their own ground-projected cross in 3D.
                    PointerShape::None
                }
                BuildMode::Kind | BuildMode::Radial | BuildMode::Idle => PointerShape::Arrow,
            },
            MainMode::Rpg | MainMode::Shoot | MainMode::God | MainMode::Assets => {
                match build.mode {
                    BuildMode::Terrain => PointerShape::None,
                    BuildMode::Kind if build.active_ground_pointer => PointerShape::None,
                    BuildMode::Kind | BuildMode::Radial => PointerShape::Arrow,
                    BuildMode::Idle => {
                        if camera.control == ControlMode::Rts
                            || !camera.viewport_lock
                            || !preference.locked
                        {
                            PointerShape::Arrow
                        } else {
                            PointerShape::None
                        }
                    }
                }
            }
        },
    }
}

fn crosshair_segments() -> Vec<(Vec2, Vec2)> {
    let mut segments = Vec::new();
    let gap = 5.0;
    let arm = 14.0;
    for (a, b) in [
        (Vec2::new(-arm, 0.0), Vec2::new(-gap, 0.0)),
        (Vec2::new(gap, 0.0), Vec2::new(arm, 0.0)),
        (Vec2::new(0.0, -arm), Vec2::new(0.0, -gap)),
        (Vec2::new(0.0, gap), Vec2::new(0.0, arm)),
    ] {
        segments.push((a, b));
    }
    // Centre dot as a tiny diamond.
    let dot = 1.6;
    for (a, b) in [
        (Vec2::new(0.0, -dot), Vec2::new(dot, 0.0)),
        (Vec2::new(dot, 0.0), Vec2::new(0.0, dot)),
        (Vec2::new(0.0, dot), Vec2::new(-dot, 0.0)),
        (Vec2::new(-dot, 0.0), Vec2::new(0.0, -dot)),
    ] {
        segments.push((a, b));
    }
    segments
}

fn grab_ring_segments(time: f32) -> Vec<(Vec2, Vec2)> {
    let mut segments = Vec::new();
    let arcs = 5;
    let span = std::f32::consts::TAU / arcs as f32 - gaps_reserve();
    let rotation = time * 0.45;
    let radius = 13.5;
    let samples = 8;
    for arc in 0..arcs {
        let start = rotation + arc as f32 * std::f32::consts::TAU / arcs as f32;
        let end = start + span;
        let mut previous = None;
        for step in 0..=samples {
            let angle = start + (end - start) * step as f32 / samples as f32;
            let point = Vec2::new(angle.cos() * radius, angle.sin() * radius);
            if let Some(last) = previous {
                segments.push((last, point));
            }
            previous = Some(point);
        }
        // Small inward tick at the arc middle reinforces the telekinesis look.
        let middle = (start + end) * 0.5;
        let direction = Vec2::new(middle.cos(), middle.sin());
        segments.push((direction * (radius - 5.0), direction * (radius - 2.0)));
    }
    segments
}

fn gaps_reserve() -> f32 {
    0.55
}

fn screen_sweep_color(base: Color, point: Vec2, time: f32) -> Color {
    let scalar = (point.x + point.y) * std::f32::consts::FRAC_1_SQRT_2 * 0.02;
    let color = highlight_color(base, scalar, time);
    Color::linear_rgb(color[0], color[1], color[2])
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_custom_pointer(
    mut commands: Commands,
    pointer_mode: Res<LudifexPointerMode>,
    build: Res<BuildState>,
    camera: Res<LudifexCamera>,
    preference: Res<CursorPreference>,
    console: Res<LudifexConsole>,
    modes: Res<LudifexModes>,
    time: Option<Res<Time>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut pool: ResMut<PointerLinePool>,
    mut nodes: Query<
        (
            &mut Node,
            &mut BackgroundColor,
            &mut UiTransform,
            &mut Visibility,
        ),
        (With<PointerLineNode>, Without<PointerImageNode>),
    >,
    mut images: Query<
        (&mut Node, &mut Visibility),
        (With<PointerImageNode>, Without<PointerLineNode>),
    >,
) {
    let shape = choose_shape(
        pointer_mode.0,
        &build,
        &camera,
        &preference,
        &console,
        &modes,
    );
    let Some(window) = windows.iter().next() else {
        return;
    };
    let cursor = window
        .cursor_position()
        .unwrap_or(Vec2::new(window.width() * 0.5, window.height() * 0.5));
    let elapsed = time.map(|time| time.elapsed_secs()).unwrap_or(0.0);
    let arrow_image = matches!(shape, PointerShape::Arrow);
    for (mut node, mut visibility) in &mut images {
        *visibility = if arrow_image {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        node.left = px(cursor.x - POINTER_HOTSPOT.x);
        node.top = px(cursor.y - POINTER_HOTSPOT.y);
    }
    let (base, relative) = match shape {
        PointerShape::None | PointerShape::Arrow => (Color::WHITE, Vec::new()),
        PointerShape::Crosshair => (Color::srgb(1.0, 0.24, 0.12), crosshair_segments()),
        PointerShape::GrabRing => (Color::srgb(0.86, 0.32, 1.0), grab_ring_segments(elapsed)),
    };
    let mut index = 0usize;
    for (a, b) in relative {
        let start = cursor + a;
        let end = cursor + b;
        let delta = end - start;
        let length = delta.length();
        if length < 0.2 {
            continue;
        }
        let angle = delta.y.atan2(delta.x);
        let mid = (start + end) * 0.5;
        let color = screen_sweep_color(base, mid, elapsed);
        let left = mid.x - length * 0.5;
        let top = mid.y - LINE_THICKNESS * 0.5;
        let rotation = Rot2::radians(angle);
        if index < pool.entities.len() {
            if let Ok((mut node, mut background, mut transform, mut visibility)) =
                nodes.get_mut(pool.entities[index])
            {
                node.left = px(left);
                node.top = px(top);
                node.width = px(length);
                node.height = px(LINE_THICKNESS);
                background.0 = color;
                *transform = UiTransform::from_rotation(rotation);
                *visibility = Visibility::Inherited;
            }
        } else {
            let entity = commands
                .spawn((
                    PointerLineNode,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(left),
                        top: px(top),
                        width: px(length),
                        height: px(LINE_THICKNESS),
                        ..default()
                    },
                    BackgroundColor(color),
                    UiTransform::from_rotation(rotation),
                    GlobalZIndex(90),
                    Visibility::Inherited,
                ))
                .id();
            pool.entities.push(entity);
        }
        index += 1;
    }
    for entity in pool.entities.iter().skip(index) {
        if let Ok((_, _, _, mut visibility)) = nodes.get_mut(*entity) {
            *visibility = Visibility::Hidden;
        }
    }
}
