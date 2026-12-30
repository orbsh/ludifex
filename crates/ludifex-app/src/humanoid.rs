//! Data-driven ordinary humanoid.
//!
//! Uses the same `CreatureSpec` generator as the wooden mannequin and deer:
//! every body part is a bone with a radius curve, plus blob decorations for
//! nose/chin/hair/eyes/feet. Geometry stays symmetric; the four looks only
//! change the material palette. The default triangle budget is 5,000 faces and
//! can be overridden per call (`generate_humanoid(look, Some(budget))`) or at
//! runtime with `LUDIFEX_FACE_BUDGET=<faces>`.

use bevy::prelude::*;

use crate::creature::{self, BlobSpec, BoneSpec, CreatureSpec, GeneratedModel, MaterialSpec, Side};

pub(crate) const DEFAULT_TRIANGLE_BUDGET: usize = 5_000;

const LOOK_0: [MaterialSpec; 5] = [
    MaterialSpec {
        rgb: (0.78, 0.61, 0.47),
        roughness: 0.86,
    },
    MaterialSpec {
        rgb: (0.27, 0.37, 0.25),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.20, 0.17, 0.14),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.23, 0.15, 0.09),
        roughness: 0.82,
    },
    MaterialSpec {
        rgb: (0.22, 0.15, 0.10),
        roughness: 0.78,
    },
];
const LOOK_1: [MaterialSpec; 5] = [
    MaterialSpec {
        rgb: (0.66, 0.48, 0.34),
        roughness: 0.86,
    },
    MaterialSpec {
        rgb: (0.45, 0.27, 0.19),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.26, 0.23, 0.19),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.12, 0.12, 0.13),
        roughness: 0.82,
    },
    MaterialSpec {
        rgb: (0.22, 0.15, 0.10),
        roughness: 0.78,
    },
];
const LOOK_2: [MaterialSpec; 5] = [
    MaterialSpec {
        rgb: (0.57, 0.40, 0.28),
        roughness: 0.86,
    },
    MaterialSpec {
        rgb: (0.31, 0.28, 0.40),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.18, 0.20, 0.25),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.13, 0.10, 0.08),
        roughness: 0.82,
    },
    MaterialSpec {
        rgb: (0.22, 0.15, 0.10),
        roughness: 0.78,
    },
];
const LOOK_3: [MaterialSpec; 5] = [
    MaterialSpec {
        rgb: (0.82, 0.66, 0.53),
        roughness: 0.86,
    },
    MaterialSpec {
        rgb: (0.49, 0.40, 0.25),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.30, 0.24, 0.17),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.38, 0.27, 0.13),
        roughness: 0.82,
    },
    MaterialSpec {
        rgb: (0.22, 0.15, 0.10),
        roughness: 0.78,
    },
];

const HUMAN_BONES: &[BoneSpec] = &[
    BoneSpec {
        name: "pelvis",
        parent: None,
        side: Side::Center,
        origin: Vec3::new(0.0, 0.84, 0.0),
        parent_attach: 0.0,
        offset: Vec3::ZERO,
        direction: Vec3::Y,
        length: 0.18,
        radii: &[0.090, 0.135, 0.145, 0.120],
        sides: 8,
        bands: 1,
        width_scale: 1.15,
        depth_scale: 0.85,
        material: 2,
        joint: None,
    },
    BoneSpec {
        name: "tunic_hem",
        parent: Some("pelvis"),
        side: Side::Center,
        origin: Vec3::ZERO,
        parent_attach: 0.0,
        offset: Vec3::ZERO,
        direction: Vec3::Y,
        length: 0.22,
        radii: &[0.165, 0.155, 0.140, 0.115],
        sides: 8,
        bands: 1,
        width_scale: 1.22,
        depth_scale: 0.80,
        material: 1,
        joint: None,
    },
    BoneSpec {
        name: "torso",
        parent: Some("pelvis"),
        side: Side::Center,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::ZERO,
        direction: Vec3::Y,
        length: 0.40,
        radii: &[0.085, 0.115, 0.165, 0.185, 0.145],
        sides: 8,
        bands: 2,
        width_scale: 1.22,
        depth_scale: 0.75,
        material: 1,
        joint: None,
    },
    BoneSpec {
        name: "belt",
        parent: Some("torso"),
        side: Side::Center,
        origin: Vec3::ZERO,
        parent_attach: 0.02,
        offset: Vec3::ZERO,
        direction: Vec3::Y,
        length: 0.05,
        radii: &[0.112, 0.112],
        sides: 8,
        bands: 1,
        width_scale: 1.22,
        depth_scale: 0.78,
        material: 4,
        joint: None,
    },
    BoneSpec {
        name: "neck",
        parent: Some("torso"),
        side: Side::Center,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::ZERO,
        direction: Vec3::Y,
        length: 0.09,
        radii: &[0.045, 0.036],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 1.0,
        material: 0,
        joint: None,
    },
    BoneSpec {
        name: "head",
        parent: Some("neck"),
        side: Side::Center,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::ZERO,
        direction: Vec3::Y,
        length: 0.28,
        radii: &[0.045, 0.085, 0.105, 0.098, 0.065],
        sides: 8,
        bands: 3,
        width_scale: 1.0,
        depth_scale: 0.95,
        material: 0,
        joint: None,
    },
    BoneSpec {
        name: "upper_arm",
        parent: Some("torso"),
        side: Side::Both,
        origin: Vec3::ZERO,
        parent_attach: 0.88,
        offset: Vec3::new(0.205, 0.0, 0.0),
        direction: Vec3::new(0.08, -1.0, 0.0),
        length: 0.27,
        radii: &[0.055, 0.065, 0.060, 0.048],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 1.0,
        material: 1,
        joint: None,
    },
    BoneSpec {
        name: "forearm",
        parent: Some("upper_arm"),
        side: Side::Both,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::new(0.004, 0.0, 0.0),
        direction: Vec3::new(0.04, -1.0, 0.0),
        length: 0.25,
        radii: &[0.036, 0.048, 0.044, 0.034],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 1.0,
        material: 0,
        joint: None,
    },
    BoneSpec {
        name: "hand",
        parent: Some("forearm"),
        side: Side::Both,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::ZERO,
        direction: Vec3::new(0.02, -1.0, 0.0),
        length: 0.115,
        radii: &[0.028, 0.045, 0.050, 0.032],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 0.60,
        material: 0,
        joint: None,
    },
    BoneSpec {
        name: "thigh",
        parent: Some("pelvis"),
        side: Side::Both,
        origin: Vec3::ZERO,
        parent_attach: 0.15,
        offset: Vec3::new(0.098, 0.0, 0.0),
        direction: Vec3::new(0.02, -1.0, 0.0),
        length: 0.41,
        radii: &[0.062, 0.086, 0.082, 0.064],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 1.0,
        material: 2,
        joint: None,
    },
    BoneSpec {
        name: "calf",
        parent: Some("thigh"),
        side: Side::Both,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::ZERO,
        direction: Vec3::new(0.0, -1.0, 0.0),
        length: 0.37,
        radii: &[0.045, 0.062, 0.058, 0.045],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 1.0,
        material: 2,
        joint: None,
    },
    BoneSpec {
        name: "boot_shaft",
        parent: Some("calf"),
        side: Side::Both,
        origin: Vec3::ZERO,
        parent_attach: 1.0,
        offset: Vec3::ZERO,
        direction: Vec3::new(0.0, -1.0, 0.0),
        length: 0.07,
        radii: &[0.048, 0.058, 0.056],
        sides: 6,
        bands: 1,
        width_scale: 1.0,
        depth_scale: 1.0,
        material: 4,
        joint: None,
    },
];

const HUMAN_BLOBS: &[BlobSpec] = &[
    BlobSpec {
        parent: "head",
        side: Side::Center,
        parent_attach: 0.50,
        offset: Vec3::new(0.0, -0.020, -0.105),
        scale: Vec3::new(0.020, 0.030, 0.035),
        material: 0,
    },
    BlobSpec {
        parent: "head",
        side: Side::Center,
        parent_attach: 0.16,
        offset: Vec3::new(0.0, -0.010, -0.020),
        scale: Vec3::new(0.072, 0.060, 0.078),
        material: 0,
    },
    BlobSpec {
        parent: "head",
        side: Side::Center,
        parent_attach: 0.72,
        offset: Vec3::new(0.0, 0.015, 0.025),
        scale: Vec3::new(0.122, 0.105, 0.118),
        material: 3,
    },
    BlobSpec {
        parent: "head",
        side: Side::Center,
        parent_attach: 0.82,
        offset: Vec3::new(0.0, 0.015, -0.055),
        scale: Vec3::new(0.100, 0.045, 0.060),
        material: 3,
    },
    BlobSpec {
        parent: "head",
        side: Side::Both,
        parent_attach: 0.50,
        offset: Vec3::new(0.042, -0.015, -0.102),
        scale: Vec3::new(0.018, 0.020, 0.012),
        material: 4,
    },
    BlobSpec {
        parent: "boot_shaft",
        side: Side::Both,
        parent_attach: 0.50,
        offset: Vec3::new(0.0, 0.0, -0.045),
        scale: Vec3::new(0.068, 0.045, 0.140),
        material: 4,
    },
];

const HUMANS: [CreatureSpec; 4] = [
    CreatureSpec {
        materials: &LOOK_0,
        bones: HUMAN_BONES,
        blobs: HUMAN_BLOBS,
        triangle_budget: Some(DEFAULT_TRIANGLE_BUDGET),
    },
    CreatureSpec {
        materials: &LOOK_1,
        bones: HUMAN_BONES,
        blobs: HUMAN_BLOBS,
        triangle_budget: Some(DEFAULT_TRIANGLE_BUDGET),
    },
    CreatureSpec {
        materials: &LOOK_2,
        bones: HUMAN_BONES,
        blobs: HUMAN_BLOBS,
        triangle_budget: Some(DEFAULT_TRIANGLE_BUDGET),
    },
    CreatureSpec {
        materials: &LOOK_3,
        bones: HUMAN_BONES,
        blobs: HUMAN_BLOBS,
        triangle_budget: Some(DEFAULT_TRIANGLE_BUDGET),
    },
];

/// Skirted human variant: the same symmetric humanoid plus a flared,
/// slightly pleated skirt (no gender distinction yet, just a skirted person).
pub(crate) fn generate_skirted(look: u64, budget: Option<usize>) -> GeneratedModel {
    let mut model = generate_humanoid(look, budget);
    let mut skirt = crate::lowpoly::FlatMesh::default();
    let segments = 16usize;
    // (height, radius) profile from waist to hem around the knees.
    let rings = [(1.0f32, 0.175f32), (0.78, 0.25), (0.46, 0.36)];
    for pair in rings.windows(2) {
        let (y0, r0) = pair[0];
        let (y1, r1) = pair[1];
        for index in 0..segments {
            let a0 = index as f32 / segments as f32 * std::f32::consts::TAU;
            let a1 = (index + 1) as f32 / segments as f32 * std::f32::consts::TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            // Alternate hem radius for light pleating.
            let pleat0 = if index % 2 == 0 { 1.06 } else { 0.94 };
            let pleat1 = if (index + 1) % 2 == 0 { 1.06 } else { 0.94 };
            let top0 = Vec3::new(c0 * r0, y0, s0 * r0);
            let top1 = Vec3::new(c1 * r0, y0, s1 * r0);
            let hem1 = Vec3::new(c1 * r1 * pleat1, y1, s1 * r1 * pleat1);
            let hem0 = Vec3::new(c0 * r1 * pleat0, y1, s0 * r1 * pleat0);
            let hint = Vec3::new(c0 + c1, 0.0, s0 + s1);
            skirt.triangle(top0, top1, hem1, hint);
            skirt.triangle(top0, hem1, hem0, hint);
        }
    }
    model.parts.push(creature::ModelPart {
        mesh: skirt.into_bevy(),
        color: Color::srgb(0.56, 0.21, 0.28),
        roughness: 0.9,
    });
    model
}

/// Builds one symmetric ordinary human; `look` selects the colour palette,
/// `budget` overrides the triangle target (default 5,000, higher = smoother).
pub(crate) fn generate_humanoid(look: u64, budget: Option<usize>) -> GeneratedModel {
    let spec = &HUMANS[look as usize % HUMANS.len()];
    creature::generate_with_budget(spec, budget)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::Mesh as BevyMesh;
    use bevy::mesh::VertexAttributeValues;

    fn positions(mesh: &BevyMesh) -> Vec<Vec3> {
        match mesh.attribute(BevyMesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(values)) => {
                values.iter().map(|p| Vec3::from_array(*p)).collect()
            }
            _ => panic!("mesh has no positions"),
        }
    }

    fn stats(model: &GeneratedModel) -> (usize, Vec3, Vec3) {
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        let mut vertices = 0usize;
        for part in &model.parts {
            let pos = positions(&part.mesh);
            assert!(!pos.is_empty());
            assert_eq!(pos.len() % 3, 0, "flat triangles use unshared vertices");
            vertices += pos.len();
            let normals = match part.mesh.attribute(BevyMesh::ATTRIBUTE_NORMAL) {
                Some(VertexAttributeValues::Float32x3(values)) => values,
                _ => panic!("mesh has no normals"),
            };
            assert_eq!(pos.len(), normals.len());
            for normal in normals {
                let length = Vec3::from_array(*normal).length();
                assert!((length - 1.0).abs() < 2e-3, "normal not unit: {length}");
            }
            for p in pos {
                min = min.min(p);
                max = max.max(p);
            }
        }
        (vertices / 3, min, max)
    }

    #[test]
    fn humanoid_uses_spec_budget_and_stays_symmetric() {
        for look in 0..8u64 {
            let model = generate_humanoid(look, None);
            assert_eq!(model.parts.len(), 5);
            let (triangles, min, max) = stats(&model);
            assert!(
                (4_500..=5_500).contains(&triangles),
                "default 5k budget should land near 5,000, got {triangles}"
            );
            assert!((1.7..=1.85).contains(&max.y), "height: {}", max.y);
            assert!(min.y.abs() < 0.05, "feet at ground: {}", min.y);
            assert!(
                (min.x + max.x).abs() < 0.002,
                "left-right symmetry: {} vs {}",
                min.x,
                max.x
            );
        }
    }

    #[test]
    fn humanoid_budget_can_go_lower_or_higher() {
        let (low, _, _) = stats(&generate_humanoid(1, Some(2_500)));
        let (mid, _, _) = stats(&generate_humanoid(1, Some(5_000)));
        let (high, _, _) = stats(&generate_humanoid(1, Some(8_000)));
        assert!(low < mid && mid < high, "{low} < {mid} < {high}");
        assert!((2_200..=2_800).contains(&low), "2.5k landed at {low}");
        assert!((7_200..=8_800).contains(&high), "8k landed at {high}");
    }
}
