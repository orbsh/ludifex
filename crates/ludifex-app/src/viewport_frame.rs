//! A movable, scalable and rotatable rectangular viewport frame.
//!
//! The 3D camera renders to an offscreen image through `ViewportNode`; the
//! image is drawn inside a UI rectangle whose geometry lives in
//! [`ViewportFrame`]. When `viewport_lock` is on the frame is pinned to the
//! full window (no border/handles). When it is unlocked the cursor is shown and
//! the frame can be dragged by its border, scaled from any corner handle, and
//! rotated with the top handle. All transforms are applied to the rectangle
//! (and therefore to what the 3D camera renders through), never by panning the
//! camera.

use bevy::prelude::*;
use bevy::ui::widget::ViewportNode;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{LudifexCamera, LudifexInputCapture};

const MIN_VIEWPORT_WIDTH: f32 = 240.0;
const MIN_VIEWPORT_HEIGHT: f32 = 160.0;
const MAX_VIEWPORT_SCALE: f32 = 4.0;
const BORDER_HIT: f32 = 12.0;
const CORNER_HIT: f32 = 16.0;
const ROTATE_HANDLE_OFFSET: f32 = 24.0;
const ROTATE_HANDLE_HIT: f32 = 15.0;

/// Screen-space rectangle (logical pixels, top-left origin) of the 3D viewport.
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct ViewportFrame {
    pub center: Vec2,
    pub size: Vec2,
    /// Clockwise rotation in radians, matching [`UiTransform::rotation`].
    pub rotation: f32,
}

impl Default for ViewportFrame {
    fn default() -> Self {
        Self {
            center: Vec2::new(640.0, 360.0),
            size: Vec2::new(1280.0, 720.0),
            rotation: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameHit {
    Move,
    Scale,
    Rotate,
}

#[derive(Component)]
pub(crate) struct ViewportFrameNode;

#[derive(Component, Clone, Copy, Debug)]
enum FrameHandle {
    Scale(usize),
    Rotate,
}

#[derive(Resource, Default)]
struct FrameDrag {
    active: Option<DragState>,
}

#[derive(Clone, Copy)]
struct DragState {
    hit: FrameHit,
    start_cursor: Vec2,
    start_center: Vec2,
    start_size: Vec2,
    start_rotation: f32,
}

pub struct LudifexViewportFramePlugin;

impl Plugin for LudifexViewportFramePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewportFrame>()
            .init_resource::<FrameDrag>()
            .add_systems(
                Update,
                (
                    prepare_viewport_frame,
                    drag_viewport_frame,
                    sync_viewport_frame_ui,
                )
                    .chain(),
            );
    }
}

/// Spawns the UI node that renders the offscreen 3D camera image and its
/// manipulation handles. `camera` must render to an `Image` render target.
pub(crate) fn spawn_viewport_frame(commands: &mut Commands, camera: Entity) {
    commands.spawn((
        ViewportFrameNode,
        ViewportNode::new(camera),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: px(1280),
            height: px(720),
            border: UiRect::all(px(2)),
            ..default()
        },
        UiTransform::default(),
        BorderColor::all(Color::NONE),
        Visibility::Inherited,
    ));
    for handle in [
        FrameHandle::Scale(0),
        FrameHandle::Scale(1),
        FrameHandle::Scale(2),
        FrameHandle::Scale(3),
        FrameHandle::Rotate,
    ] {
        let radius = if matches!(handle, FrameHandle::Rotate) {
            BorderRadius::all(percent(50))
        } else {
            BorderRadius::all(px(2))
        };
        commands.spawn((
            handle,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: px(11),
                height: px(11),
                border: UiRect::all(px(1)),
                border_radius: radius,
                ..default()
            },
            BackgroundColor(Color::srgba(0.78, 0.88, 1.0, 0.95)),
            BorderColor::all(Color::srgba(0.04, 0.06, 0.09, 0.9)),
            GlobalZIndex(25),
            Visibility::Hidden,
        ));
    }
}

/// Rotates a screen-space vector by a clockwise angle (y-down coordinates).
pub(crate) fn rotate_screen(vector: Vec2, rotation: f32) -> Vec2 {
    let (sin, cos) = rotation.sin_cos();
    Vec2::new(
        cos * vector.x - sin * vector.y,
        sin * vector.x + cos * vector.y,
    )
}

pub(crate) fn frame_local_to_screen(frame: &ViewportFrame, local: Vec2) -> Vec2 {
    frame.center + rotate_screen(local, frame.rotation)
}

pub(crate) fn screen_to_frame_local(frame: &ViewportFrame, screen: Vec2) -> Vec2 {
    rotate_screen(screen - frame.center, -frame.rotation)
}

fn corners(half: Vec2) -> [Vec2; 4] {
    [
        Vec2::new(-half.x, -half.y),
        Vec2::new(half.x, -half.y),
        Vec2::new(-half.x, half.y),
        Vec2::new(half.x, half.y),
    ]
}

/// Classifies a cursor position against the viewport frame: border grabs move
/// the frame, corners scale it, and the top knob rotates it. Interior returns
/// `None` so gameplay clicks inside the viewport still reach selection.
pub(crate) fn frame_hit(frame: &ViewportFrame, cursor: Vec2) -> Option<FrameHit> {
    let local = screen_to_frame_local(frame, cursor);
    let half = frame.size * 0.5;
    let rotate_knob = Vec2::new(0.0, -half.y - ROTATE_HANDLE_OFFSET);
    if local.distance(rotate_knob) <= ROTATE_HANDLE_HIT {
        return Some(FrameHit::Rotate);
    }
    for corner in corners(half) {
        if local.distance(corner) <= CORNER_HIT {
            return Some(FrameHit::Scale);
        }
    }
    let expanded = half + Vec2::splat(BORDER_HIT);
    if local.x.abs() <= expanded.x
        && local.y.abs() <= expanded.y
        && (local.x.abs() >= half.x - BORDER_HIT || local.y.abs() >= half.y - BORDER_HIT)
    {
        return Some(FrameHit::Move);
    }
    None
}

/// Normalized viewport coordinates (origin top-left, 0..1) for the screen
/// cursor, or `None` when the cursor is outside the frame.
pub(crate) fn screen_to_viewport_uv(frame: &ViewportFrame, cursor: Vec2) -> Option<Vec2> {
    let local = screen_to_frame_local(frame, cursor);
    let uv = Vec2::new(local.x / frame.size.x + 0.5, local.y / frame.size.y + 0.5);
    (uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0).then_some(uv)
}

/// Screen-space cursor ray into the 3D camera, mapped through the viewport
/// frame's position, size and rotation.
pub(crate) fn ray_from_screen(
    frame: &ViewportFrame,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cursor: Vec2,
) -> Option<(Vec3, Vec3)> {
    let uv = screen_to_viewport_uv(frame, cursor)?;
    let ndc = Vec3::new(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0);
    let origin = camera_transform.translation();
    let far: Vec3 = camera.ndc_to_world(camera_transform, ndc)?;
    let direction = far - origin;
    (direction.length_squared() > 1e-8).then_some((origin, direction.normalize()))
}

/// Projects a world point through the camera and out into screen space via
/// the viewport frame; returns `None` when the point is outside the frame.
pub(crate) fn world_to_frame_screen(
    frame: &ViewportFrame,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    world_position: Vec3,
) -> Option<Vec2> {
    let ndc: Vec3 = camera.world_to_ndc(camera_transform, world_position)?;
    if ndc.z < 0.0 || ndc.z > 1.0 {
        return None;
    }
    let uv = Vec2::new((ndc.x + 1.0) * 0.5, (1.0 - ndc.y) * 0.5);
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 {
        return None;
    }
    let local = Vec2::new((uv.x - 0.5) * frame.size.x, (uv.y - 0.5) * frame.size.y);
    Some(frame_local_to_screen(frame, local))
}

fn prepare_viewport_frame(
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Res<LudifexCamera>,
    mut frame: ResMut<ViewportFrame>,
    mut was_locked: Local<bool>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let window_size = Vec2::new(window.width(), window.height());
    if window_size.x <= 0.0 || window_size.y <= 0.0 {
        return;
    }
    if camera.viewport_lock {
        frame.center = window_size * 0.5;
        frame.size = window_size;
        frame.rotation = 0.0;
        *was_locked = true;
    } else if *was_locked {
        // Entering the unlocked state shrinks the viewport into a visible
        // draggable rectangle instead of leaving it flush with the window.
        frame.center = window_size * 0.5;
        frame.size = window_size * 0.8;
        frame.rotation = 0.0;
        *was_locked = false;
    } else {
        frame.size.x = frame
            .size
            .x
            .clamp(MIN_VIEWPORT_WIDTH, window_size.x * MAX_VIEWPORT_SCALE);
        frame.size.y = frame
            .size
            .y
            .clamp(MIN_VIEWPORT_HEIGHT, window_size.y * MAX_VIEWPORT_SCALE);
        frame.center.x = frame.center.x.clamp(0.0, window_size.x);
        frame.center.y = frame.center.y.clamp(0.0, window_size.y);
    }
}

fn drag_viewport_frame(
    buttons: Res<ButtonInput<MouseButton>>,
    capture: Res<LudifexInputCapture>,
    camera: Res<LudifexCamera>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut frame: ResMut<ViewportFrame>,
    mut drag: ResMut<FrameDrag>,
) {
    let active = !camera.viewport_lock && !capture.0;
    if !active {
        drag.active = None;
        return;
    }
    let Some(window) = windows.iter().next() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        if !buttons.pressed(MouseButton::Left) {
            drag.active = None;
        }
        return;
    };
    if buttons.just_pressed(MouseButton::Left)
        && drag.active.is_none()
        && let Some(hit) = frame_hit(&frame, cursor)
    {
        drag.active = Some(DragState {
            hit,
            start_cursor: cursor,
            start_center: frame.center,
            start_size: frame.size,
            start_rotation: frame.rotation,
        });
    }
    let Some(state) = drag.active else {
        return;
    };
    if !buttons.pressed(MouseButton::Left) {
        drag.active = None;
        return;
    }
    match state.hit {
        FrameHit::Move => {
            frame.center = state.start_center + (cursor - state.start_cursor);
            let window_size = Vec2::new(window.width(), window.height());
            frame.center.x = frame.center.x.clamp(0.0, window_size.x);
            frame.center.y = frame.center.y.clamp(0.0, window_size.y);
        }
        FrameHit::Scale => {
            let start_distance = (state.start_cursor - state.start_center).length().max(1.0);
            let distance = (cursor - state.start_center).length().max(1.0);
            let min_ratio = (MIN_VIEWPORT_WIDTH / state.start_size.x)
                .max(MIN_VIEWPORT_HEIGHT / state.start_size.y);
            let ratio = (distance / start_distance).clamp(min_ratio, MAX_VIEWPORT_SCALE);
            frame.size = state.start_size * ratio;
        }
        FrameHit::Rotate => {
            let start_angle = (state.start_cursor.y - state.start_center.y)
                .atan2(state.start_cursor.x - state.start_center.x);
            let angle = (cursor.y - state.start_center.y).atan2(cursor.x - state.start_center.x);
            frame.rotation = state.start_rotation + (angle - start_angle);
        }
    }
}

fn set_if_changed<T: PartialEq>(slot: &mut T, value: T) {
    if *slot != value {
        *slot = value;
    }
}

#[allow(clippy::type_complexity)]
fn sync_viewport_frame_ui(
    camera: Res<LudifexCamera>,
    capture: Res<LudifexInputCapture>,
    frame: Res<ViewportFrame>,
    mut nodes: Query<(&mut Node, &mut UiTransform, &mut BorderColor), With<ViewportFrameNode>>,
    mut handles: Query<
        (
            &FrameHandle,
            &mut Node,
            &mut Visibility,
            &mut BackgroundColor,
        ),
        Without<ViewportFrameNode>,
    >,
) {
    let show = !camera.viewport_lock && !capture.0;
    let half = frame.size * 0.5;
    for (mut node, mut transform, mut border) in &mut nodes {
        // Only write changed fields: `Mut` derefs mark the component changed
        // even when the value is identical, and this system runs every frame.
        // Rewriting Node every frame kept the UI layout dirty constantly; a
        // UI overlay appearing (console) then caused a one-frame viewport
        // resize/squash.
        set_if_changed(&mut node.left, px(frame.center.x - half.x));
        set_if_changed(&mut node.top, px(frame.center.y - half.y));
        set_if_changed(&mut node.width, px(frame.size.x));
        set_if_changed(&mut node.height, px(frame.size.y));
        let want_transform = UiTransform {
            rotation: Rot2::radians(frame.rotation),
            ..default()
        };
        if *transform != want_transform {
            *transform = want_transform;
        }
        let want_border = BorderColor::all(if show {
            Color::srgba(0.78, 0.88, 1.0, 0.8)
        } else {
            Color::NONE
        });
        if *border != want_border {
            *border = want_border;
        }
    }
    for (handle, mut node, mut visibility, mut background) in &mut handles {
        let want_visibility = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want_visibility {
            *visibility = want_visibility;
        }
        if !show {
            continue;
        }
        let local = match *handle {
            FrameHandle::Rotate => Vec2::new(0.0, -half.y - ROTATE_HANDLE_OFFSET),
            FrameHandle::Scale(index) => corners(half)[index.min(3)],
        };
        let screen = frame_local_to_screen(&frame, local);
        let size = if matches!(handle, FrameHandle::Rotate) {
            13.0
        } else {
            11.0
        };
        set_if_changed(&mut node.left, px(screen.x - size * 0.5));
        set_if_changed(&mut node.top, px(screen.y - size * 0.5));
        set_if_changed(&mut node.width, px(size));
        set_if_changed(&mut node.height, px(size));
        let want_background = if matches!(handle, FrameHandle::Rotate) {
            Color::srgba(1.0, 0.86, 0.35, 0.95)
        } else {
            Color::srgba(0.78, 0.88, 1.0, 0.95)
        };
        if background.0 != want_background {
            background.0 = want_background;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_hit_classifies_border_corners_knob_and_interior() {
        let frame = ViewportFrame {
            center: Vec2::new(400.0, 300.0),
            size: Vec2::new(400.0, 200.0),
            rotation: 0.0,
        };
        assert_eq!(
            frame_hit(&frame, Vec2::new(596.0, 300.0)),
            Some(FrameHit::Move)
        );
        assert_eq!(
            frame_hit(&frame, Vec2::new(600.0, 200.0)),
            Some(FrameHit::Scale)
        );
        assert_eq!(
            frame_hit(&frame, Vec2::new(400.0, 300.0 - 100.0 - 24.0)),
            Some(FrameHit::Rotate)
        );
        assert_eq!(frame_hit(&frame, Vec2::new(400.0, 300.0)), None);
        assert_eq!(frame_hit(&frame, Vec2::new(700.0, 300.0)), None);
    }

    #[test]
    fn rotated_frame_maps_cursor_and_handle_consistently() {
        let frame = ViewportFrame {
            center: Vec2::new(400.0, 300.0),
            size: Vec2::new(400.0, 200.0),
            rotation: std::f32::consts::FRAC_PI_2,
        };
        let knob = frame_local_to_screen(&frame, Vec2::new(0.0, -100.0 - 24.0));
        assert!((knob.x - 524.0).abs() < 1e-3);
        assert!((knob.y - 300.0).abs() < 1e-3);
        assert_eq!(frame_hit(&frame, knob), Some(FrameHit::Rotate));
        let uv = screen_to_viewport_uv(&frame, frame.center).unwrap();
        assert!((uv.x - 0.5).abs() < 1e-3 && (uv.y - 0.5).abs() < 1e-3);
        let corner_screen = frame_local_to_screen(&frame, Vec2::new(200.0, 100.0));
        let uv_corner = screen_to_viewport_uv(&frame, corner_screen).unwrap();
        assert!((uv_corner.x - 1.0).abs() < 1e-3 && (uv_corner.y - 1.0).abs() < 1e-3);
    }
}
