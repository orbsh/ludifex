//! Data-driven low-poly model specs.
//!
//! Both the wooden artist's mannequin and an example animal (deer) are plain
//! `CreatureSpec` data consumed by `creature::generate`. Adjusting a limb's
//! `length`, its `radii` control curve, `width_scale`/`depth_scale`, side or
//! band counts changes the model without touching the generator.

use bevy::prelude::*;

use crate::creature::{
    self, BoneSpec, CreatureSpec, GeneratedModel, JointSpec, MaterialSpec, Side,
};

pub(crate) type WoodenModel = GeneratedModel;

const WOOD_MATERIALS: &[MaterialSpec] = &[
    MaterialSpec {
        rgb: (0.80, 0.67, 0.48),
        roughness: 0.82,
    },
    MaterialSpec {
        rgb: (0.27, 0.17, 0.10),
        roughness: 0.66,
    },
];

/// Artist's wooden mannequin (~1.8 m): pale wood segments with a radius curve
/// per bone and dark walnut ball joints at waist, neck, shoulders, elbows,
/// wrists, hips, knees and ankles. Long limb segments use 8 sides × 4 bands.
const WOODEN_MANNEQUIN: CreatureSpec = CreatureSpec {
    materials: WOOD_MATERIALS,
    blobs: &[],
    triangle_budget: None,
    bones: &[
        // Pelvis root: y 0.88..1.06, narrow bottom, wide hips near the top.
        BoneSpec {
            name: "pelvis",
            parent: None,
            side: Side::Center,
            origin: Vec3::new(0.0, 0.88, 0.0),
            parent_attach: 0.0,
            offset: Vec3::ZERO,
            direction: Vec3::Y,
            length: 0.18,
            radii: &[0.095, 0.135, 0.150, 0.115],
            sides: 8,
            bands: 2,
            width_scale: 1.12,
            depth_scale: 0.80,
            material: 0,
            joint: None,
        },
        // Waist ball sits visibly between pelvis and narrow torso base.
        BoneSpec {
            name: "torso",
            parent: Some("pelvis"),
            side: Side::Center,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::Y,
            length: 0.38,
            radii: &[0.082, 0.105, 0.158, 0.165, 0.120],
            sides: 16,
            bands: 4,
            width_scale: 1.18,
            depth_scale: 0.72,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.078,
                material: 1,
            }),
        },
        BoneSpec {
            name: "neck",
            parent: Some("torso"),
            side: Side::Center,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::Y,
            length: 0.06,
            radii: &[0.043, 0.040],
            sides: 8,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.048,
                material: 1,
            }),
        },
        // Faceless egg head with a smooth Catmull-Rom radius curve.
        BoneSpec {
            name: "head",
            parent: Some("neck"),
            side: Side::Center,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::Y,
            length: 0.28,
            radii: &[0.045, 0.080, 0.105, 0.098, 0.060],
            sides: 16,
            bands: 4,
            width_scale: 1.0,
            depth_scale: 0.95,
            material: 0,
            joint: None,
        },
        // Arms: shoulder, elbow and wrist balls stay larger than segment ends.
        BoneSpec {
            name: "upper_arm",
            parent: Some("torso"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 0.90,
            offset: Vec3::new(0.198, 0.0, 0.0),
            direction: Vec3::new(0.07, -1.0, 0.0),
            length: 0.27,
            radii: &[0.052, 0.062, 0.060, 0.052],
            sides: 16,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.064,
                material: 1,
            }),
        },
        BoneSpec {
            name: "forearm",
            parent: Some("upper_arm"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::new(0.006, 0.0, 0.0),
            direction: Vec3::new(0.05, -1.0, 0.0),
            length: 0.24,
            radii: &[0.038, 0.048, 0.046, 0.040],
            sides: 16,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.050,
                material: 1,
            }),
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
            radii: &[0.026, 0.038, 0.044, 0.028],
            sides: 8,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 0.55,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.036,
                material: 1,
            }),
        },
        // Legs: 8-sided thigh/calf with four bands; angled foot reaches ground.
        BoneSpec {
            name: "thigh",
            parent: Some("pelvis"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 0.12,
            offset: Vec3::new(0.098, 0.0, 0.0),
            direction: Vec3::new(0.02, -1.0, 0.0),
            length: 0.39,
            radii: &[0.065, 0.080, 0.078, 0.062],
            sides: 16,
            bands: 3,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.082,
                material: 1,
            }),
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
            radii: &[0.040, 0.056, 0.064, 0.050],
            sides: 16,
            bands: 3,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.062,
                material: 1,
            }),
        },
        BoneSpec {
            name: "foot",
            parent: Some("calf"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::new(0.0, -0.72, -0.69),
            length: 0.18,
            radii: &[0.040, 0.052, 0.048, 0.030],
            sides: 8,
            bands: 2,
            width_scale: 1.05,
            depth_scale: 0.90,
            material: 0,
            joint: Some(JointSpec {
                radius: 0.044,
                material: 1,
            }),
        },
    ],
};

const DEER_MATERIALS: &[MaterialSpec] = &[
    MaterialSpec {
        rgb: (0.42, 0.28, 0.17),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.76, 0.67, 0.52),
        roughness: 0.90,
    },
    MaterialSpec {
        rgb: (0.18, 0.14, 0.11),
        roughness: 0.80,
    },
];

/// Example quadruped built with the exact same spec/generator as the mannequin:
/// body forward -Z, head/neck/tail/ears and four jointed legs.
const DEER: CreatureSpec = CreatureSpec {
    materials: DEER_MATERIALS,
    blobs: &[],
    triangle_budget: None,
    bones: &[
        BoneSpec {
            name: "torso",
            parent: None,
            side: Side::Center,
            origin: Vec3::new(0.0, 0.86, -0.40),
            parent_attach: 0.0,
            offset: Vec3::ZERO,
            direction: Vec3::new(0.0, 0.0, 1.0),
            length: 0.82,
            radii: &[0.11, 0.18, 0.23, 0.22, 0.15],
            sides: 8,
            bands: 4,
            width_scale: 0.84,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "neck",
            parent: Some("torso"),
            side: Side::Center,
            origin: Vec3::ZERO,
            parent_attach: 0.06,
            offset: Vec3::new(0.0, 0.10, 0.0),
            direction: Vec3::new(0.0, 0.45, -1.0),
            length: 0.32,
            radii: &[0.10, 0.085, 0.075, 0.070],
            sides: 8,
            bands: 3,
            width_scale: 0.90,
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
            direction: Vec3::new(0.0, -0.15, -1.0),
            length: 0.27,
            radii: &[0.06, 0.09, 0.105, 0.085, 0.045],
            sides: 8,
            bands: 3,
            width_scale: 0.90,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "ear",
            parent: Some("head"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 0.25,
            offset: Vec3::new(0.065, 0.055, 0.0),
            direction: Vec3::new(0.55, 1.0, 0.1),
            length: 0.14,
            radii: &[0.022, 0.042, 0.030, 0.012],
            sides: 8,
            bands: 1,
            width_scale: 0.70,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "tail",
            parent: Some("torso"),
            side: Side::Center,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::new(0.0, 0.04, 0.0),
            direction: Vec3::new(0.0, 0.55, 1.0),
            length: 0.20,
            radii: &[0.025, 0.050, 0.045, 0.018],
            sides: 8,
            bands: 2,
            width_scale: 0.90,
            depth_scale: 1.0,
            material: 1,
            joint: None,
        },
        BoneSpec {
            name: "front_upper",
            parent: Some("torso"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 0.18,
            offset: Vec3::new(0.11, -0.08, 0.0),
            direction: Vec3::new(0.0, -1.0, 0.0),
            length: 0.36,
            radii: &[0.038, 0.055, 0.050, 0.042],
            sides: 8,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "front_lower",
            parent: Some("front_upper"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::new(0.0, -1.0, 0.0),
            length: 0.33,
            radii: &[0.028, 0.038, 0.032, 0.022],
            sides: 8,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "front_hoof",
            parent: Some("front_lower"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::new(0.0, -1.0, -0.15),
            length: 0.07,
            radii: &[0.030, 0.036, 0.028],
            sides: 8,
            bands: 1,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 2,
            joint: None,
        },
        BoneSpec {
            name: "back_upper",
            parent: Some("torso"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 0.82,
            offset: Vec3::new(0.115, -0.08, 0.0),
            direction: Vec3::new(0.0, -1.0, 0.0),
            length: 0.38,
            radii: &[0.045, 0.065, 0.060, 0.045],
            sides: 8,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "back_lower",
            parent: Some("back_upper"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::new(0.0, -1.0, 0.0),
            length: 0.33,
            radii: &[0.030, 0.042, 0.035, 0.022],
            sides: 8,
            bands: 2,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 0,
            joint: None,
        },
        BoneSpec {
            name: "back_hoof",
            parent: Some("back_lower"),
            side: Side::Both,
            origin: Vec3::ZERO,
            parent_attach: 1.0,
            offset: Vec3::ZERO,
            direction: Vec3::new(0.0, -1.0, -0.15),
            length: 0.07,
            radii: &[0.032, 0.038, 0.030],
            sides: 8,
            bands: 1,
            width_scale: 1.0,
            depth_scale: 1.0,
            material: 2,
            joint: None,
        },
    ],
};

pub(crate) fn generate_wooden_mannequin() -> WoodenModel {
    creature::generate(&WOODEN_MANNEQUIN)
}

pub(crate) fn generate_deer() -> WoodenModel {
    creature::generate(&DEER)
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

    fn check_model(model: &GeneratedModel, min_tris: usize, max_tris: usize) -> (Vec3, Vec3) {
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        let mut vertices = 0usize;
        for part in &model.parts {
            let pos = positions(&part.mesh);
            assert!(!pos.is_empty());
            assert_eq!(pos.len() % 3, 0);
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
        let triangles = vertices / 3;
        assert!(
            (min_tris..=max_tris).contains(&triangles),
            "triangle budget {min_tris}..{max_tris}: got {triangles}"
        );
        assert!(
            (min.x + max.x).abs() < 0.002,
            "left-right symmetry: {} vs {}",
            min.x,
            max.x
        );
        (min, max)
    }

    #[test]
    fn wooden_mannequin_is_data_driven_symmetric_lowpoly() {
        let model = generate_wooden_mannequin();
        let tris: usize = model
            .parts
            .iter()
            .map(
                |part| match part.mesh.attribute(BevyMesh::ATTRIBUTE_POSITION) {
                    Some(VertexAttributeValues::Float32x3(v)) => v.len() / 3,
                    _ => 0,
                },
            )
            .sum();
        eprintln!("WOODEN_TRIS={tris}");
        assert_eq!(model.parts.len(), 2, "wood and walnut parts");
        let (min, max) = check_model(&model, 1_600, 2_000);
        assert!((1.75..=1.85).contains(&max.y), "height: {}", max.y);
        assert!(min.y.abs() < 0.03, "feet at ground: {}", min.y);
    }

    #[test]
    fn deer_uses_the_same_generator_and_spec_data() {
        let model = generate_deer();
        assert_eq!(model.parts.len(), 3, "brown, cream tail and dark hooves");
        let (min, max) = check_model(&model, 650, 1000);
        assert!(min.y.abs() < 0.06, "hooves near ground: {}", min.y);
        assert!((1.1..=1.5).contains(&max.y), "deer height: {}", max.y);
        assert!(
            max.z > 0.3 && min.z < -0.9,
            "deer length: {}..{}",
            min.z,
            max.z
        );
    }
}
