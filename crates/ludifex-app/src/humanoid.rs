//! Algorithm-generated ordinary humanoid for non-protagonist characters.
//!
//! Geometry is symmetric low-poly: flat-shaded triangles with few sides and
//! rings, no vertex jitter or random rotation. Four fixed palettes (selected by
//! the character id) vary skin/hair/clothing colour only; proportions are
//! canonical. The protagonist keeps the wooden mannequin as a special kind.

use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;

use crate::lowpoly::{self, FlatMesh, LimbParams};

pub(crate) struct HumanoidPart {
    pub mesh: BevyMesh,
    pub color: Color,
    pub roughness: f32,
}

pub(crate) struct HumanoidModel {
    pub parts: Vec<HumanoidPart>,
}

type Rgb = (f32, f32, f32);

/// Fixed (skin, tunic, trousers, hair) looks; only colour changes between
/// characters, never geometry.
const LOOKS: [[Rgb; 4]; 4] = [
    [
        (0.78, 0.61, 0.47),
        (0.27, 0.37, 0.25),
        (0.20, 0.17, 0.14),
        (0.23, 0.15, 0.09),
    ],
    [
        (0.66, 0.48, 0.34),
        (0.45, 0.27, 0.19),
        (0.26, 0.23, 0.19),
        (0.12, 0.12, 0.13),
    ],
    [
        (0.57, 0.40, 0.28),
        (0.31, 0.28, 0.40),
        (0.18, 0.20, 0.25),
        (0.13, 0.10, 0.08),
    ],
    [
        (0.82, 0.66, 0.53),
        (0.49, 0.40, 0.25),
        (0.30, 0.24, 0.17),
        (0.38, 0.27, 0.13),
    ],
];
const LEATHER: Rgb = (0.22, 0.15, 0.10);

fn srgb(rgb: Rgb) -> Color {
    Color::srgb(rgb.0, rgb.1, rgb.2)
}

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

/// Builds one symmetric low-poly ordinary person (~1.75 m tall) with few
/// vertices. `look` only selects one of the fixed palettes.
pub(crate) fn generate_humanoid(look: u64) -> HumanoidModel {
    let palette = LOOKS[look as usize % LOOKS.len()];
    let mut skin = FlatMesh::default();
    let mut tunic = FlatMesh::default();
    let mut trousers = FlatMesh::default();
    let mut leather = FlatMesh::default();
    let mut hair = FlatMesh::default();

    // Torso: tapered elliptical trunk with a flared tunic hem.
    let mut torso = build_limb(8, 0.43, 0.145, 0.195, 0.06, 2, false);
    torso.scale(Vec3::new(1.34, 1.0, 0.78));
    torso.translate(Vec3::new(0.0, 0.99, 0.0));
    tunic.append(torso);

    let mut hem = build_limb(8, 0.21, 0.165, 0.150, 0.02, 2, false);
    hem.scale(Vec3::new(1.32, 1.0, 0.82));
    hem.translate(Vec3::new(0.0, 0.82, 0.0));
    tunic.append(hem);

    // Mirrored arms: short tunic sleeves, bare forearms and hands.
    for side in [-1.0f32, 1.0] {
        let mut sleeve = build_limb(6, 0.30, 0.060, 0.078, 0.02, 1, true);
        sleeve.rotate(Quat::from_rotation_z(side * 0.10));
        sleeve.translate(Vec3::new(side * 0.292, 1.255, 0.0));
        tunic.append(sleeve);

        let mut forearm = build_limb(6, 0.27, 0.043, 0.058, 0.02, 1, true);
        forearm.rotate(Quat::from_rotation_z(side * 0.12));
        forearm.translate(Vec3::new(side * 0.320, 0.975, 0.0));
        skin.append(forearm);

        blob(
            &mut skin,
            Vec3::new(side * 0.339, 0.805, -0.010),
            Vec3::new(0.056, 0.075, 0.050),
            if side > 0.0 { 2 } else { 1 },
        );
    }

    // Neck and faceted oval head with a chin and nose.
    let mut neck = build_limb(6, 0.105, 0.062, 0.052, 0.0, 1, false);
    neck.translate(Vec3::new(0.0, 1.405, 0.0));
    skin.append(neck);

    blob(
        &mut skin,
        Vec3::new(0.0, 1.62, 0.0),
        Vec3::new(0.105, 0.130, 0.105),
        1,
    );
    blob(
        &mut skin,
        Vec3::new(0.0, 1.545, -0.028),
        Vec3::new(0.075, 0.062, 0.080),
        2,
    );
    blob(
        &mut skin,
        Vec3::new(0.0, 1.615, -0.103),
        Vec3::new(0.018, 0.030, 0.032),
        3,
    );

    // Hair covers the top/back of the skull; the face stays visible.
    blob(
        &mut hair,
        Vec3::new(0.0, 1.685, 0.030),
        Vec3::new(0.113, 0.096, 0.105),
        1,
    );
    blob(
        &mut hair,
        Vec3::new(0.0, 1.720, -0.052),
        Vec3::new(0.095, 0.042, 0.055),
        2,
    );

    // Dark eyes share the leather bucket so they never take the hair colour.
    for side in [-1.0f32, 1.0] {
        blob(
            &mut leather,
            Vec3::new(side * 0.042, 1.640, -0.100),
            Vec3::new(0.016, 0.018, 0.012),
            if side > 0.0 { 2 } else { 1 },
        );
    }

    // Trousers: pelvis, thighs and calves.
    let mut pelvis = build_limb(8, 0.18, 0.136, 0.140, 0.0, 1, false);
    pelvis.scale(Vec3::new(1.25, 1.0, 0.85));
    pelvis.translate(Vec3::new(0.0, 0.84, 0.0));
    trousers.append(pelvis);

    for side in [-1.0f32, 1.0] {
        let mut thigh = build_limb(6, 0.46, 0.074, 0.098, 0.04, 2, false);
        thigh.translate(Vec3::new(side * 0.100, 0.52, 0.0));
        trousers.append(thigh);

        let mut calf = build_limb(6, 0.43, 0.050, 0.077, 0.03, 2, false);
        calf.translate(Vec3::new(side * 0.100, 0.09, 0.0));
        trousers.append(calf);

        // Boots: shaft plus a forward-pointing foot blob (-Z is forward).
        let mut shaft = build_limb(6, 0.16, 0.052, 0.064, 0.01, 1, false);
        shaft.translate(Vec3::new(side * 0.100, 0.055, 0.0));
        leather.append(shaft);

        blob(
            &mut leather,
            Vec3::new(side * 0.100, 0.045, -0.035),
            Vec3::new(0.066, 0.045, 0.140),
            if side > 0.0 { 2 } else { 1 },
        );
    }

    // Belt over the tunic waist.
    let mut belt = build_limb(8, 0.055, 0.152, 0.152, 0.0, 1, false);
    belt.scale(Vec3::new(1.33, 1.0, 0.80));
    belt.translate(Vec3::new(0.0, 0.99, 0.0));
    leather.append(belt);

    HumanoidModel {
        parts: vec![
            HumanoidPart {
                mesh: skin.into_bevy(),
                color: srgb(palette[0]),
                roughness: 0.86,
            },
            HumanoidPart {
                mesh: tunic.into_bevy(),
                color: srgb(palette[1]),
                roughness: 0.90,
            },
            HumanoidPart {
                mesh: trousers.into_bevy(),
                color: srgb(palette[2]),
                roughness: 0.90,
            },
            HumanoidPart {
                mesh: leather.into_bevy(),
                color: srgb(LEATHER),
                roughness: 0.78,
            },
            HumanoidPart {
                mesh: hair.into_bevy(),
                color: srgb(palette[3]),
                roughness: 0.82,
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
    fn humanoid_is_symmetric_lowpoly_flat_shaded_with_human_bounds() {
        for look in 0..8u64 {
            let model = generate_humanoid(look);
            assert_eq!(model.parts.len(), 5);
            let mut min = Vec3::splat(f32::MAX);
            let mut max = Vec3::splat(f32::MIN);
            let mut vertices = 0usize;
            for part in &model.parts {
                let pos = positions(&part.mesh);
                vertices += pos.len();
                assert!(!pos.is_empty());
                assert_eq!(pos.len() % 3, 0, "flat triangles use unshared vertices");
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
            assert!(
                (1.7..=1.85).contains(&max.y),
                "human height out of range: {}",
                max.y
            );
            assert!(min.y.abs() < 0.03, "feet should rest on ground: {}", min.y);
            assert!(
                (min.x + max.x).abs() < 0.002,
                "human should be left-right symmetric: {} vs {}",
                min.x,
                max.x
            );
            assert!(
                vertices <= 2600,
                "humanoid should stay low-poly, got {vertices} vertices"
            );
        }
    }
}
