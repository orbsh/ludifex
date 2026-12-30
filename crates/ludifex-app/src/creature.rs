//! Data-driven low-poly creature generator.
//!
//! A `CreatureSpec` is plain data: bones with parent attachment, direction,
//! length, a radius-profile curve, side count, band count and optional joint
//! ball. The same builder makes humanoids, wooden mannequins and other animals
//! by changing the spec, not the algorithm. Geometry is symmetric, flat-shaded
//! and free of random jitter or random ring phase.

use std::collections::HashMap;

use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;

use crate::lowpoly::{self, FlatMesh};

pub(crate) type Rgb = (f32, f32, f32);

pub(crate) struct MaterialSpec {
    pub rgb: Rgb,
    pub roughness: f32,
}

pub(crate) struct JointSpec {
    pub radius: f32,
    pub material: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// One bone on the center line.
    Center,
    /// Two mirrored bones generated from one entry.
    Both,
}

pub(crate) struct BoneSpec {
    pub name: &'static str,
    pub parent: Option<&'static str>,
    pub side: Side,
    /// Start position of a root bone (ignored when `parent` is set).
    pub origin: Vec3,
    /// Where on the parent bone to attach: 0 = base, 1 = tip.
    pub parent_attach: f32,
    /// Offset from the attachment point (x is mirrored for `Side::Both`).
    pub offset: Vec3,
    /// Bone axis direction in creature space (x is mirrored for `Side::Both`).
    pub direction: Vec3,
    pub length: f32,
    /// Radius control points along the bone from base to tip; interpolated
    /// with a Catmull-Rom curve, so changing these values changes the shape.
    pub radii: &'static [f32],
    pub sides: usize,
    pub bands: usize,
    /// Cross-section scaling for local X and Z before orientation.
    pub width_scale: f32,
    pub depth_scale: f32,
    pub material: usize,
    /// Optional ball joint at the bone base.
    pub joint: Option<JointSpec>,
}

pub(crate) struct BlobSpec {
    pub parent: &'static str,
    pub side: Side,
    /// Attachment point on the parent bone (0 = base, 1 = tip).
    pub parent_attach: f32,
    /// Offset from the attachment point (x is mirrored for `Side::Both`).
    pub offset: Vec3,
    pub scale: Vec3,
    pub material: usize,
}

pub(crate) struct CreatureSpec {
    pub materials: &'static [MaterialSpec],
    pub bones: &'static [BoneSpec],
    /// Non-bone decorations (hair, eyes, noses, hands, feet, ears...).
    pub blobs: &'static [BlobSpec],
    /// Target triangle count; `None` keeps the exact `sides`/`bands` data.
    /// When set, the generator scales subdivisions up (never below the base
    /// data) to approximate the budget.
    pub triangle_budget: Option<usize>,
}

pub(crate) struct ModelPart {
    pub mesh: BevyMesh,
    pub color: Color,
    pub roughness: f32,
}

pub(crate) struct GeneratedModel {
    pub parts: Vec<ModelPart>,
}

#[derive(Clone, Copy)]
struct BoneInfo {
    start: Vec3,
    direction: Vec3,
    length: f32,
}

fn sample_radius(radii: &[f32], t: f32) -> f32 {
    if radii.is_empty() {
        return 0.05;
    }
    if radii.len() == 1 {
        return radii[0];
    }
    let pos = t.clamp(0.0, 1.0) * (radii.len() - 1) as f32;
    let index = (pos.floor() as usize).min(radii.len() - 2);
    let frac = pos - index as f32;
    let p0 = radii[index.saturating_sub(1)];
    let p1 = radii[index];
    let p2 = radii[(index + 1).min(radii.len() - 1)];
    let p3 = radii[(index + 2).min(radii.len() - 1)];
    let value = 0.5
        * ((2.0 * p1)
            + (-p0 + p2) * frac
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * frac * frac
            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * frac * frac * frac);
    value.max(0.002)
}

/// Builds a closed, flat-shaded tube with a data-driven radius curve.
fn build_tube(bone: &BoneSpec, sides: usize, bands: usize) -> FlatMesh {
    let sides = sides_for(sides as f32, sides);
    let bands = bands.max(1);
    let length = bone.length.max(0.001);
    let mut rings: Vec<(Vec<Vec3>, Vec3)> = Vec::with_capacity(bands + 1);
    for band in 0..=bands {
        let t = band as f32 / bands as f32;
        let radius = sample_radius(bone.radii, t);
        let center = Vec3::new(0.0, length * t, 0.0);
        let mut points = Vec::with_capacity(sides);
        for side in 0..sides {
            let angle = std::f32::consts::TAU * side as f32 / sides as f32;
            points.push(
                center
                    + Vec3::new(
                        angle.cos() * radius * bone.width_scale,
                        0.0,
                        angle.sin() * radius * bone.depth_scale,
                    ),
            );
        }
        rings.push((points, center));
    }
    let mut mesh = FlatMesh::default();
    for pair in rings.windows(2) {
        let (lower, lower_center) = &pair[0];
        let (upper, upper_center) = &pair[1];
        let axis_mid = (*lower_center + *upper_center) * 0.5;
        for side in 0..sides {
            let next = (side + 1) % sides;
            let a = lower[side];
            let b = lower[next];
            let c = upper[next];
            let d = upper[side];
            let mut hint = (a + b + c + d) * 0.25 - axis_mid;
            hint.y = 0.0;
            if hint.length_squared() < 1e-8 {
                hint = Vec3::X;
            }
            mesh.triangle(a, b, c, hint);
            mesh.triangle(a, c, d, hint);
        }
    }
    if let Some((top, center)) = rings.last() {
        let apex = *center + Vec3::Y * (length * 0.015).max(0.001);
        for side in 0..sides {
            let next = (side + 1) % sides;
            mesh.triangle(top[side], top[next], apex, Vec3::Y);
        }
    }
    if let Some((bottom, center)) = rings.first() {
        for side in 0..sides {
            let next = (side + 1) % sides;
            mesh.triangle(bottom[side], bottom[next], *center, Vec3::NEG_Y);
        }
    }
    mesh
}

fn oriented_mesh(
    bone: &BoneSpec,
    start: Vec3,
    direction: Vec3,
    sides: usize,
    bands: usize,
) -> FlatMesh {
    let mut mesh = build_tube(bone, sides, bands);
    let rotation = Quat::from_rotation_arc(Vec3::Y, direction.normalize_or_zero());
    mesh.rotate(rotation);
    mesh.translate(start);
    mesh
}

fn add_joint(mesh: &mut FlatMesh, center: Vec3, radius: f32) {
    lowpoly::add_blob(mesh, center, Vec3::splat(radius), 0, 0, 0.0, 0.0);
}

fn placement(
    bone: &BoneSpec,
    sign: i8,
    side_by_name: &HashMap<&'static str, Side>,
    infos: &HashMap<(&'static str, i8), BoneInfo>,
) -> (Vec3, Vec3) {
    let start = if let Some(parent_name) = bone.parent {
        let parent_side = side_by_name
            .get(parent_name)
            .copied()
            .unwrap_or(Side::Center);
        let parent_sign = if parent_side == Side::Both { sign } else { 0 };
        let parent = infos
            .get(&(parent_name, parent_sign))
            .copied()
            .expect("parent bone must be defined before child");
        let attachment = parent.start + parent.direction * (parent.length * bone.parent_attach);
        let offset = if bone.side == Side::Both {
            Vec3::new(bone.offset.x * sign as f32, bone.offset.y, bone.offset.z)
        } else {
            bone.offset
        };
        attachment + offset
    } else if bone.side == Side::Both {
        Vec3::new(bone.origin.x * sign as f32, bone.origin.y, bone.origin.z)
    } else {
        bone.origin
    };
    let direction = if bone.side == Side::Both {
        Vec3::new(
            bone.direction.x * sign as f32,
            bone.direction.y,
            bone.direction.z,
        )
    } else {
        bone.direction
    };
    (start, direction.normalize_or_zero())
}

/// Allowed primitive side counts: powers of two from 4 to 64.
pub(crate) const SIDE_LADDER: [usize; 5] = [4, 8, 16, 32, 64];

/// Nearest allowed side count on the power-of-two ladder.
pub(crate) fn ladder_sides(value: f32) -> usize {
    let value = value.max(SIDE_LADDER[0] as f32);
    let mut best = SIDE_LADDER[0];
    let mut best_distance = f32::MAX;
    for choice in SIDE_LADDER {
        let distance = (choice as f32 - value).abs();
        // Ties round up the ladder (6 -> 8, 12 -> 16, 24 -> 32).
        if distance <= best_distance + 1e-6 {
            best = choice;
            best_distance = distance;
        }
    }
    best
}

/// Snaps to the side ladder and never drops below `minimum` (invalid base
/// counts round up to the next allowed side count).
pub(crate) fn sides_for(value: f32, minimum: usize) -> usize {
    let floor = SIDE_LADDER
        .iter()
        .copied()
        .find(|choice| *choice >= minimum)
        .unwrap_or(SIDE_LADDER[SIDE_LADDER.len() - 1]);
    ladder_sides(value.max(floor as f32)).max(floor)
}

fn divisions(bone: &BoneSpec, detail: f32) -> (usize, usize) {
    let sides = sides_for(bone.sides as f32 * detail, bone.sides);
    let bands = ((bone.bands as f32 * detail).round() as usize).max(bone.bands.max(1));
    (sides, bands)
}

fn bone_triangles(bone: &BoneSpec, detail: f32) -> usize {
    let (sides, bands) = divisions(bone, detail);
    let faces = sides * bands * 2 + sides * 2;
    if bone.side == Side::Both {
        faces * 2
    } else {
        faces
    }
}

fn fixed_triangles(spec: &CreatureSpec) -> usize {
    let blobs = spec
        .blobs
        .iter()
        .filter(|blob| blob.side == Side::Center)
        .count()
        * 20
        + spec
            .blobs
            .iter()
            .filter(|blob| blob.side == Side::Both)
            .count()
            * 40;
    let joints = spec
        .bones
        .iter()
        .map(|bone| {
            if bone.joint.is_some() {
                if bone.side == Side::Both { 40 } else { 20 }
            } else {
                0
            }
        })
        .sum::<usize>();
    blobs + joints
}

fn total_triangles(spec: &CreatureSpec, detail: f32) -> usize {
    fixed_triangles(spec)
        + spec
            .bones
            .iter()
            .map(|bone| bone_triangles(bone, detail))
            .sum::<usize>()
}

/// Finds the subdivision factor whose triangle count is closest to `target`.
/// Subdivisions never drop below the base `sides`/`bands` data.
fn detail_for_budget(spec: &CreatureSpec, target: usize) -> f32 {
    let base = total_triangles(spec, 1.0);
    if target <= base {
        return 1.0;
    }
    let mut low = 1.0f32;
    let mut high = 1.0f32;
    while total_triangles(spec, high) < target && high < 64.0 {
        high *= 1.5;
    }
    let mut best = 1.0f32;
    let mut best_error = usize::MAX;
    for _ in 0..24 {
        let mid = 0.5 * (low + high);
        let count = total_triangles(spec, mid);
        let error = count.abs_diff(target);
        if error < best_error {
            best_error = error;
            best = mid;
        }
        if count < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    // Sample the integer plateau around the bracketing factors as rounding can
    // make the count staircase-shaped.
    for step in 0..=20 {
        let candidate = low + (high - low) * step as f32 / 20.0;
        let error = total_triangles(spec, candidate).abs_diff(target);
        if error < best_error {
            best_error = error;
            best = candidate;
        }
    }
    best
}

/// Instantiates a `CreatureSpec`: every bone contributes a tube mesh to its
/// material bucket; optional joints become low-poly balls. `Side::Both` bones
/// build the positive-X version and append an exact X-mirrored copy.
pub(crate) fn generate(spec: &CreatureSpec) -> GeneratedModel {
    generate_with_budget(spec, None)
}

/// Instantiates a `CreatureSpec` with an optional triangle budget override
/// (`None` falls back to `spec.triangle_budget`).
pub(crate) fn generate_with_budget(spec: &CreatureSpec, budget: Option<usize>) -> GeneratedModel {
    let target = budget.or(spec.triangle_budget);
    let detail = target.map_or(1.0, |target| detail_for_budget(spec, target));
    let side_by_name: HashMap<&'static str, Side> = spec
        .bones
        .iter()
        .map(|bone| (bone.name, bone.side))
        .collect();
    let mut meshes: Vec<FlatMesh> = spec.materials.iter().map(|_| FlatMesh::default()).collect();
    let mut infos: HashMap<(&'static str, i8), BoneInfo> = HashMap::new();

    for bone in spec.bones {
        let signs: &[i8] = match bone.side {
            Side::Center => &[0],
            Side::Both => &[1, -1],
        };
        let (sides, bands) = divisions(bone, detail);
        for &sign in signs {
            let (start, direction) = placement(bone, sign, &side_by_name, &infos);
            infos.insert(
                (bone.name, sign),
                BoneInfo {
                    start,
                    direction,
                    length: bone.length,
                },
            );
            let mesh = if sign < 0 {
                let (positive_start, positive_direction) =
                    placement(bone, 1, &side_by_name, &infos);
                let mut mesh =
                    oriented_mesh(bone, positive_start, positive_direction, sides, bands);
                mesh.mirror_x();
                mesh
            } else {
                oriented_mesh(bone, start, direction, sides, bands)
            };
            meshes[bone.material].append(mesh);
            if let Some(joint) = &bone.joint {
                add_joint(&mut meshes[joint.material], start, joint.radius);
            }
        }
    }

    for blob in spec.blobs {
        let signs: &[i8] = match blob.side {
            Side::Center => &[0],
            Side::Both => &[1, -1],
        };
        let parent_side = side_by_name
            .get(blob.parent)
            .copied()
            .unwrap_or(Side::Center);
        for &sign in signs {
            let parent_sign = if parent_side == Side::Both { sign } else { 0 };
            let parent = infos
                .get(&(blob.parent, parent_sign))
                .copied()
                .expect("blob parent bone must be defined before blobs");
            let attachment = parent.start + parent.direction * (parent.length * blob.parent_attach);
            let offset = if blob.side == Side::Both {
                Vec3::new(blob.offset.x * sign as f32, blob.offset.y, blob.offset.z)
            } else {
                blob.offset
            };
            add_blob(&mut meshes[blob.material], attachment + offset, blob.scale);
        }
    }

    GeneratedModel {
        parts: spec
            .materials
            .iter()
            .zip(meshes)
            .map(|(material, mesh)| ModelPart {
                mesh: mesh.into_bevy(),
                color: Color::srgb(material.rgb.0, material.rgb.1, material.rgb.2),
                roughness: material.roughness,
            })
            .collect(),
    }
}

fn add_blob(mesh: &mut FlatMesh, center: Vec3, scale: Vec3) {
    lowpoly::add_blob(mesh, center, scale, 0, 0, 0.0, 0.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_ladder_only_allows_powers_of_two_from_four_to_sixty_four() {
        for value in 1..=80 {
            for minimum in [4usize, 6, 8, 10, 16, 32, 64] {
                let sides = sides_for(value as f32, minimum);
                assert!(
                    SIDE_LADDER.contains(&sides),
                    "value {value} minimum {minimum} produced {sides}"
                );
                assert!(sides >= minimum);
            }
        }
        assert_eq!(sides_for(6.0, 4), 8);
        assert_eq!(sides_for(10.0, 8), 8);
        assert_eq!(sides_for(12.5, 8), 16);
        assert_eq!(sides_for(200.0, 64), 64);
    }
}
