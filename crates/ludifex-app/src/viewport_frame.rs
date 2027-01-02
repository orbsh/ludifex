//! Full-window render-to-texture viewport frame.
//!
//! The 3D camera renders to an offscreen image through `ViewportNode`; the
//! image fills the whole window. `ViewportFrame` keeps the screen-space
//! rectangle (logical pixels, top-left origin) used to map cursor rays and
//! world-to-screen projections; it is always the full window.

use bevy::prelude::*;
use bevy::ui::widget::ViewportNode;
use bevy::window::PrimaryWindow;

/// Screen-space rectangle (logical pixels, top-left origin) of the 3D viewport.
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct ViewportFrame {
    pub center: Vec2,
    pub size: Vec2,
}

impl Default for ViewportFrame {
    fn default() -> Self {
        Self {
            center: Vec2::new(640.0, 360.0),
            size: Vec2::new(1280.0, 720.0),
        }
    }
}

#[derive(Component)]
pub(crate) struct ViewportFrameNode;

pub struct LudifexViewportFramePlugin;

impl Plugin for LudifexViewportFramePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewportFrame>().add_systems(
            Update,
            (prepare_viewport_frame, sync_viewport_frame_ui).chain(),
        );
    }
}

/// Spawns the UI node that renders the full-window offscreen 3D camera image.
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
            ..default()
        },
        Visibility::Inherited,
    ));
}

pub(crate) fn frame_local_to_screen(frame: &ViewportFrame, local: Vec2) -> Vec2 {
    frame.center + local
}

pub(crate) fn screen_to_frame_local(frame: &ViewportFrame, screen: Vec2) -> Vec2 {
    screen - frame.center
}

/// Normalized viewport coordinates (origin top-left, 0..1) for the screen
/// cursor, or `None` when the cursor is outside the frame.
pub(crate) fn screen_to_viewport_uv(frame: &ViewportFrame, cursor: Vec2) -> Option<Vec2> {
    let local = screen_to_frame_local(frame, cursor);
    let uv = Vec2::new(local.x / frame.size.x + 0.5, local.y / frame.size.y + 0.5);
    (uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0).then_some(uv)
}

/// Screen-space cursor ray into the 3D camera, mapped through the viewport
/// frame.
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
    mut frame: ResMut<ViewportFrame>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let window_size = Vec2::new(window.width(), window.height());
    if window_size.x <= 0.0 || window_size.y <= 0.0 {
        return;
    }
    let center = window_size * 0.5;
    if frame.center != center || frame.size != window_size {
        frame.center = center;
        frame.size = window_size;
    }
}

fn set_if_changed<T: PartialEq>(slot: &mut T, value: T) {
    if *slot != value {
        *slot = value;
    }
}

fn sync_viewport_frame_ui(
    frame: Res<ViewportFrame>,
    mut nodes: Query<&mut Node, With<ViewportFrameNode>>,
) {
    if !frame.is_changed() {
        return;
    }
    let half = frame.size * 0.5;
    for mut node in &mut nodes {
        set_if_changed(&mut node.left, px(frame.center.x - half.x));
        set_if_changed(&mut node.top, px(frame.center.y - half.y));
        set_if_changed(&mut node.width, px(frame.size.x));
        set_if_changed(&mut node.height, px(frame.size.y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_maps_cursor_and_projections_consistently() {
        let frame = ViewportFrame {
            center: Vec2::new(400.0, 300.0),
            size: Vec2::new(400.0, 200.0),
        };
        let uv = screen_to_viewport_uv(&frame, frame.center).unwrap();
        assert!((uv.x - 0.5).abs() < 1e-3 && (uv.y - 0.5).abs() < 1e-3);
        let corner_screen = frame_local_to_screen(&frame, Vec2::new(200.0, 100.0));
        let uv_corner = screen_to_viewport_uv(&frame, corner_screen).unwrap();
        assert!((uv_corner.x - 1.0).abs() < 1e-3 && (uv_corner.y - 1.0).abs() < 1e-3);
        assert!(screen_to_viewport_uv(&frame, Vec2::new(700.0, 300.0)).is_none());
    }
}
