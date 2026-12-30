//! Screen-constant-width 3D line meshes.
//!
//! World-space ground-conforming polylines are expanded into camera-facing
//! quads whose on-screen width is a constant number of render-target pixels
//! (the ViewportNode keeps the offscreen target at the final window logical
//! resolution, so this is exactly a 1-screen-pixel stroke). The quads live in
//! the 3D scene, so they inherit depth testing against terrain and objects.

use bevy::camera::RenderTarget;
use bevy::image::Image;
use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;

use crate::lowpoly::FlatMesh;

/// Eye position, render-target pixel height and vertical FOV for the current
/// frame.
pub(crate) fn view_line_metrics(
    camera_transform: &GlobalTransform,
    projection: &Projection,
    target: &RenderTarget,
    images: &Assets<Image>,
) -> (Vec3, f32, f32) {
    let fov_y = match projection {
        Projection::Perspective(perspective) => perspective.fov,
        _ => 0.785,
    };
    let target_height = target
        .as_image()
        .and_then(|handle| images.get(handle))
        .map(|image| image.size().y as f32)
        .filter(|height| *height > 1.0)
        .unwrap_or(720.0);
    (camera_transform.translation(), target_height, fov_y)
}

/// Expands world segments into camera-facing quads of constant pixel width.
pub(crate) fn screen_line_mesh(
    segments: &[(Vec3, Vec3)],
    eye: Vec3,
    target_height: f32,
    fov_y: f32,
    pixel_width: f32,
) -> BevyMesh {
    let mut mesh = FlatMesh::default();
    let tan_half = (fov_y * 0.5).tan();
    for &(a, b) in segments {
        let delta = b - a;
        let length_sq = delta.length_squared();
        if length_sq < 1e-8 {
            continue;
        }
        let dir = delta / length_sq.sqrt();
        let distance_a = (a - eye).length().max(0.05);
        let distance_b = (b - eye).length().max(0.05);
        let view_a = (a - eye) / distance_a;
        let view_b = (b - eye) / distance_b;
        let mut side_a = dir.cross(view_a);
        if side_a.length_squared() < 1e-8 {
            side_a = dir.cross(Vec3::Y);
        }
        let mut side_b = dir.cross(view_b);
        if side_b.length_squared() < 1e-8 {
            side_b = dir.cross(Vec3::Y);
        }
        let Some(side_a) = side_a.try_normalize() else {
            continue;
        };
        let Some(side_b) = side_b.try_normalize() else {
            continue;
        };
        let half_a = pixel_width * 0.5 * 2.0 * distance_a * tan_half / target_height;
        let half_b = pixel_width * 0.5 * 2.0 * distance_b * tan_half / target_height;
        let p0 = a - side_a * half_a;
        let p1 = a + side_a * half_a;
        let p2 = b + side_b * half_b;
        let p3 = b - side_b * half_b;
        let hint = -(view_a + view_b);
        mesh.triangle(p0, p1, p2, hint);
        mesh.triangle(p0, p2, p3, hint);
    }
    mesh.into_bevy()
}
