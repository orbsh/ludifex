//! Algorithm-generated wooden artist's mannequin.
//!
//! This is the procedural counterpart to the downloaded CC0 rigged mannequin
//! GLB (used by the protagonist): symmetric low-poly pale-wood segments with
//! dark walnut ball joints, 8-sided limbs in 4 horizontal bands, no jitter and
//! no random phases. About 1,300 triangles total.

use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;

use crate::lowpoly::{self, FlatMesh, LimbParams};

pub(crate) struct WoodenPart {
    pub mesh: BevyMesh,
    pub color: Color,
    pub roughness: f32,
}

pub(crate) struct WoodenModel {
    pub parts: Vec<WoodenPart>,
}

type Rgb = (f32, f32, f32);
const WOOD: Rgb = (0.80, 0.67, 0.48);
const WALNUT: Rgb = (0.27, 0.17, 0.10);

fn build_limb(
    sides: usize,
    height: f32,
    base_radius: f32,
    top_radius: f32,
    bulge: f32,
    rings: usize,
    centered: bool,
) -> FlatMesh {
    lowpoly::limb_flat(&LimbParams {
        seed: 0,
        sides,
        height,
        base_radius,
        top_radius,
        bulge,
        bend: [0.0, 0.0],
        rings,
        centered,
        jitter: 0.0,
        twist_phase: Some(0.0),
    })
}

fn blob(mesh: &mut FlatMesh, center: Vec3, scale: Vec3, lobe: u64) {
    lowpoly::add_blob(mesh, center, scale, 0, lobe, 0.0, 0.0);
}

/// Builds one symmetric low-poly wooden artist's mannequin (~1.8 m).
pub(crate) fn generate_wooden_mannequin() -> WoodenModel {
    let mut wood = FlatMesh::default();
    let mut walnut = FlatMesh::default();

    // Head: faceted egg, no facial features.
    let mut head = build_limb(8, 0.26, 0.082, 0.082, 0.18, 4, false);
    head.scale(Vec3::new(1.10, 1.0, 1.0));
    head.translate(Vec3::new(0.0, 1.53, 0.0));
    wood.append(head);

    // Chest/waist torso block.
    let mut torso = build_limb(8, 0.34, 0.135, 0.190, 0.08, 4, false);
    torso.scale(Vec3::new(1.32, 1.0, 0.78));
    torso.translate(Vec3::new(0.0, 1.15, 0.0));
    wood.append(torso);

    // Pelvis block.
    let mut pelvis = build_limb(8, 0.18, 0.135, 0.148, 0.03, 2, false);
    pelvis.scale(Vec3::new(1.25, 1.0, 0.82));
    pelvis.translate(Vec3::new(0.0, 0.94, 0.0));
    wood.append(pelvis);

    // Waist, neck and shoulder ball joints.
    blob(
        &mut walnut,
        Vec3::new(0.0, 1.135, 0.0),
        Vec3::new(0.086, 0.080, 0.078),
        1,
    );
    blob(
        &mut walnut,
        Vec3::new(0.0, 1.500, 0.0),
        Vec3::new(0.055, 0.055, 0.055),
        2,
    );
    for side in [-1.0f32, 1.0] {
        blob(
            &mut walnut,
            Vec3::new(side * 0.262, 1.435, 0.0),
            Vec3::splat(0.074),
            if side > 0.0 { 4 } else { 3 },
        );
    }

    // Arms: upper arm, forearm, hand; four 8-sided bands per long segment.
    for side in [-1.0f32, 1.0] {
        let mut upper = build_limb(8, 0.26, 0.058, 0.070, 0.03, 4, false);
        upper.translate(Vec3::new(side * 0.278, 1.14, 0.0));
        wood.append(upper);

        let mut forearm = build_limb(8, 0.23, 0.045, 0.058, 0.03, 4, false);
        forearm.translate(Vec3::new(side * 0.286, 0.86, 0.0));
        wood.append(forearm);

        let mut hand = build_limb(6, 0.115, 0.030, 0.046, 0.10, 2, false);
        hand.scale(Vec3::new(1.0, 1.0, 0.58));
        hand.translate(Vec3::new(side * 0.290, 0.700, -0.005));
        wood.append(hand);

        blob(
            &mut walnut,
            Vec3::new(side * 0.280, 1.110, 0.0),
            Vec3::splat(0.056),
            if side > 0.0 { 6 } else { 5 },
        );
        blob(
            &mut walnut,
            Vec3::new(side * 0.287, 0.845, 0.0),
            Vec3::splat(0.043),
            if side > 0.0 { 8 } else { 7 },
        );
    }

    // Legs: thigh, calf, foot; hips/knees/ankles are ball joints.
    for side in [-1.0f32, 1.0] {
        let mut thigh = build_limb(8, 0.37, 0.068, 0.092, 0.04, 4, false);
        thigh.translate(Vec3::new(side * 0.105, 0.57, 0.0));
        wood.append(thigh);

        let mut calf = build_limb(8, 0.37, 0.050, 0.078, 0.04, 4, false);
        calf.translate(Vec3::new(side * 0.105, 0.15, 0.0));
        wood.append(calf);

        blob(
            &mut wood,
            Vec3::new(side * 0.105, 0.045, -0.035),
            Vec3::new(0.070, 0.045, 0.135),
            if side > 0.0 { 10 } else { 9 },
        );

        blob(
            &mut walnut,
            Vec3::new(side * 0.105, 0.975, 0.0),
            Vec3::splat(0.085),
            if side > 0.0 { 12 } else { 11 },
        );
        blob(
            &mut walnut,
            Vec3::new(side * 0.105, 0.545, 0.0),
            Vec3::splat(0.072),
            if side > 0.0 { 14 } else { 13 },
        );
        blob(
            &mut walnut,
            Vec3::new(side * 0.105, 0.115, 0.0),
            Vec3::splat(0.052),
            if side > 0.0 { 16 } else { 15 },
        );
    }

    WoodenModel {
        parts: vec![
            WoodenPart {
                mesh: wood.into_bevy(),
                color: Color::srgb(WOOD.0, WOOD.1, WOOD.2),
                roughness: 0.82,
            },
            WoodenPart {
                mesh: walnut.into_bevy(),
                color: Color::srgb(WALNUT.0, WALNUT.1, WALNUT.2),
                roughness: 0.66,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn positions(mesh: &BevyMesh) -> Vec<Vec3> {
        match mesh.attribute(BevyMesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(values)) => {
                values.iter().map(|p| Vec3::from_array(*p)).collect()
            }
            _ => panic!("mesh has no positions"),
        }
    }

    #[test]
    fn wooden_mannequin_is_symmetric_lowpoly_with_joint_parts() {
        let model = generate_wooden_mannequin();
        assert_eq!(model.parts.len(), 2, "wood and walnut parts");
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
            (900..=1700).contains(&triangles),
            "mannequin triangle budget ~1000: got {triangles}"
        );
        assert!((1.75..=1.85).contains(&max.y), "height: {}", max.y);
        assert!(min.y.abs() < 0.03, "feet at ground: {}", min.y);
        assert!(
            (min.x + max.x).abs() < 0.002,
            "left-right symmetry: {} vs {}",
            min.x,
            max.x
        );
    }
}
