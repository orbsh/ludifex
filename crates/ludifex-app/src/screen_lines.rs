//! Screen-constant-width 3D line meshes with a moving diagonal highlight.
//!
//! World-space ground-conforming polylines are expanded into camera-facing
//! quads whose on-screen width is a constant number of render-target pixels
//! (the ViewportNode keeps the offscreen target at the final window logical
//! resolution, so this is exactly a 1-screen-pixel stroke). The quads live in
//! the 3D scene, so they inherit depth testing against terrain and objects.
//! Per-vertex colors add the animated diagonal light-band sweep.

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::image::Image;
use bevy::mesh::{Mesh as BevyMesh, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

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

/// World-space size of one render-target pixel at a world point (the inverse
/// of the perspective projection scale): multiply by a pixel count to get a
/// ground marker whose on-screen size stays constant across camera distances.
pub(crate) fn world_units_per_pixel(point: Vec3, eye: Vec3, target_height: f32, fov_y: f32) -> f32 {
    let distance = (point - eye).length().max(0.05);
    2.0 * distance * (fov_y * 0.5).tan() / target_height.max(1.0)
}

/// Animated highlight color for a world point: a narrow white-hot band slides
/// along the diagonal `0.8x + 0.6z` over time.
pub(crate) fn highlight_color(base: Color, scalar: f32, time: f32) -> [f32; 4] {
    let base = LinearRgba::from(base);
    let phase = scalar * 0.55 - time * 2.6;
    let band = (phase.sin() * 0.5 + 0.5).powi(16);
    let boost = band * 0.88;
    [
        base.red + (1.0 - base.red) * boost,
        base.green + (1.0 - base.green) * boost,
        base.blue + (1.0 - base.blue) * boost,
        1.0,
    ]
}

fn vertex_color_world(base: Color, point: Vec3, time: f32) -> [f32; 4] {
    highlight_color(base, point.x * 0.8 + point.z * 0.6, time)
}

/// Expands world segments into camera-facing quads of constant pixel width
/// with per-vertex sweep-highlight colors.
pub(crate) fn screen_line_mesh(
    segments: &[(Vec3, Vec3)],
    eye: Vec3,
    target_height: f32,
    fov_y: f32,
    pixel_width: f32,
    base_color: Color,
    time: f32,
) -> BevyMesh {
    let tan_half = (fov_y * 0.5).tan();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut push_vertex = |point: Vec3, normal: Vec3, color: [f32; 4]| {
        positions.push(point.to_array());
        normals.push(normal.to_array());
        colors.push(color);
    };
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
        let normal = (p1 - p0).cross(p2 - p0).try_normalize().unwrap_or(hint);
        let normal = if normal.dot(hint) < 0.0 {
            -normal
        } else {
            normal
        };
        let color_a = vertex_color_world(base_color, a, time);
        let color_b = vertex_color_world(base_color, b, time);
        push_vertex(p0, normal, color_a);
        push_vertex(p1, normal, color_a);
        push_vertex(p2, normal, color_b);
        push_vertex(p0, normal, color_a);
        push_vertex(p2, normal, color_b);
        push_vertex(p3, normal, color_b);
    }
    let mut mesh = BevyMesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    if !positions.is_empty() {
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_POSITION,
            VertexAttributeValues::Float32x3(positions),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_NORMAL,
            VertexAttributeValues::Float32x3(normals),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_COLOR,
            VertexAttributeValues::Float32x4(colors),
        );
    }
    mesh
}

/// Multi-layer additive halo for glow effects: each layer is a camera-facing
/// quad of constant pixel width, with its alpha baked into the vertex color so
/// a single additive material produces a soft falloff around a 1 px core line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn screen_glow_line_mesh(
    segments: &[(Vec3, Vec3)],
    eye: Vec3,
    target_height: f32,
    fov_y: f32,
    layers: &[(f32, f32)],
    base_color: Color,
    time: f32,
) -> BevyMesh {
    let tan_half = (fov_y * 0.5).tan();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut push_vertex = |point: Vec3, normal: Vec3, color: [f32; 4]| {
        positions.push(point.to_array());
        normals.push(normal.to_array());
        colors.push(color);
    };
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
        let mut color_a = vertex_color_world(base_color, a, time);
        let mut color_b = vertex_color_world(base_color, b, time);
        for &(pixel_width, alpha) in layers {
            let half_a = pixel_width * 0.5 * 2.0 * distance_a * tan_half / target_height;
            let half_b = pixel_width * 0.5 * 2.0 * distance_b * tan_half / target_height;
            let p0 = a - side_a * half_a;
            let p1 = a + side_a * half_a;
            let p2 = b + side_b * half_b;
            let p3 = b - side_b * half_b;
            let hint = -(view_a + view_b);
            let normal = (p1 - p0).cross(p2 - p0).try_normalize().unwrap_or(hint);
            let normal = if normal.dot(hint) < 0.0 {
                -normal
            } else {
                normal
            };
            color_a[3] = alpha;
            color_b[3] = alpha;
            push_vertex(p0, normal, color_a);
            push_vertex(p1, normal, color_a);
            push_vertex(p2, normal, color_b);
            push_vertex(p0, normal, color_a);
            push_vertex(p2, normal, color_b);
            push_vertex(p3, normal, color_b);
        }
    }
    let mut mesh = BevyMesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    if !positions.is_empty() {
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_POSITION,
            VertexAttributeValues::Float32x3(positions),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_NORMAL,
            VertexAttributeValues::Float32x3(normals),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_COLOR,
            VertexAttributeValues::Float32x4(colors),
        );
    }
    mesh
}
