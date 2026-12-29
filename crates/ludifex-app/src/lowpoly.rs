//! Procedural low-poly models.
//!
//! All low-poly assets follow the same rule: build a small number of coarse
//! polygon rings/blobs, jitter them deterministically with a parameter seed,
//! emit flat-shaded triangles (one face normal per triangle, duplicated
//! vertices) and orient every face outward. No regular spheres/cones/cylinders
//! are used as final shapes. Plants are generated from a parameterized
//! trunk/branch/leaf model; the current simplified plants are trunk + crown
//! (and small understory stem/blade clusters).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh as BevyMesh, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use ludifex_world::VegetationKind;
use std::f32::consts::{PI, TAU};

pub(crate) struct PlantModel {
    /// Optional separate trunk/stem mesh (trees: bark; flowers: stem).
    pub trunk: Option<BevyMesh>,
    /// Canopy / blades / petals / whole understory plant mesh.
    pub crown: BevyMesh,
}

pub(crate) struct LimbParams {
    pub seed: u64,
    pub sides: usize,
    pub height: f32,
    pub base_radius: f32,
    pub top_radius: f32,
    pub bulge: f32,
    pub bend: [f32; 2],
    pub rings: usize,
    pub centered: bool,
    pub jitter: f32,
    /// Fixed ring phase; `None` uses a deterministic random phase.
    pub twist_phase: Option<f32>,
}

pub(crate) enum CrownShape {
    Blobs,
    DroopingBlobs,
    Tiered,
}

pub(crate) struct TreeParams {
    pub seed: u64,
    pub trunk_sides: usize,
    pub trunk_height: f32,
    pub trunk_base_radius: f32,
    pub trunk_top_radius: f32,
    pub trunk_bend: f32,
    pub trunk_rings: usize,
    pub crown: CrownShape,
    pub crown_center_y: f32,
    pub crown_spread: f32,
    pub crown_lobes: usize,
    pub lobe_radius: f32,
    pub lobe_y_scale: f32,
    pub conifer_base_radius: f32,
    pub conifer_height: f32,
    pub conifer_tiers: usize,
}

#[derive(Default, Clone)]
pub(crate) struct FlatMesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl FlatMesh {
    pub(crate) fn push_face(&mut self, a: Vec3, b: Vec3, c: Vec3, normal: Vec3) {
        let base = self.positions.len() as u32;
        self.positions
            .extend_from_slice(&[a.to_array(), b.to_array(), c.to_array()]);
        self.normals.extend_from_slice(&[normal.to_array(); 3]);
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// Emits a triangle, flipping its winding so the face normal points along
    /// `hint` (outward from a trunk/blob center). Flat shading: one face
    /// normal per vertex, no shared vertices.
    pub(crate) fn triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, hint: Vec3) {
        let normal = (b - a).cross(c - a);
        if normal.length_squared() < 1e-12 {
            return;
        }
        let normal = normal.normalize();
        if normal.dot(hint) < 0.0 {
            self.push_face(a, c, b, -normal);
        } else {
            self.push_face(a, b, c, normal);
        }
    }

    pub(crate) fn triangle_double(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        let normal = (b - a).cross(c - a);
        if normal.length_squared() < 1e-12 {
            return;
        }
        let normal = normal.normalize();
        self.push_face(a, b, c, normal);
        self.push_face(a, c, b, -normal);
    }

    pub(crate) fn append(&mut self, other: FlatMesh) {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.indices
            .extend(other.indices.into_iter().map(|index| index + base));
    }

    pub(crate) fn translate(&mut self, offset: Vec3) {
        for position in &mut self.positions {
            *position = (Vec3::from_array(*position) + offset).to_array();
        }
    }

    pub(crate) fn scale(&mut self, scale: Vec3) {
        for position in &mut self.positions {
            *position = (Vec3::from_array(*position) * scale).to_array();
        }
        for normal in &mut self.normals {
            let n = Vec3::from_array(*normal) / scale;
            *normal = n.normalize().to_array();
        }
    }

    pub(crate) fn rotate(&mut self, rotation: Quat) {
        for position in &mut self.positions {
            *position = rotation.mul_vec3(Vec3::from_array(*position)).to_array();
        }
        for normal in &mut self.normals {
            *normal = rotation.mul_vec3(Vec3::from_array(*normal)).to_array();
        }
    }

    /// Mirrors the mesh across the X=0 plane, reversing triangle winding so
    /// face normals keep pointing outward.
    pub(crate) fn mirror_x(&mut self) {
        for position in &mut self.positions {
            position[0] = -position[0];
        }
        for normal in &mut self.normals {
            normal[0] = -normal[0];
        }
        for triangle in self.positions.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
        for triangle in self.normals.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
    }

    pub(crate) fn into_bevy(self) -> BevyMesh {
        let mut mesh = BevyMesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        if !self.positions.is_empty() {
            let uv_count = self.positions.len();
            mesh.insert_attribute(
                BevyMesh::ATTRIBUTE_POSITION,
                VertexAttributeValues::Float32x3(self.positions),
            );
            mesh.insert_attribute(
                BevyMesh::ATTRIBUTE_NORMAL,
                VertexAttributeValues::Float32x3(self.normals),
            );
            mesh.insert_attribute(
                BevyMesh::ATTRIBUTE_UV_0,
                VertexAttributeValues::Float32x2(vec![[0.0, 0.0]; uv_count]),
            );
            mesh.insert_indices(Indices::U32(self.indices));
        }
        mesh
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub(crate) fn rand_signed(seed: u64, a: u64, b: u64) -> f32 {
    let hash = splitmix64(
        seed ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xbf58_476d_1ce4_e5b9),
    );
    let unit = (hash >> 11) as f32 / ((1u64 << 53) as f32);
    unit * 2.0 - 1.0
}

pub(crate) fn rand_unit(seed: u64, a: u64, b: u64) -> f32 {
    (rand_signed(seed, a, b) + 1.0) * 0.5
}

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(crate) fn limb_flat(params: &LimbParams) -> FlatMesh {
    let sides = params.sides.max(3);
    let ring_count = params.rings.max(1);
    let start_y = if params.centered {
        -params.height * 0.5
    } else {
        0.0
    };
    let phase = params
        .twist_phase
        .unwrap_or_else(|| rand_unit(params.seed, 99, 1) * TAU);
    let mut rings: Vec<(Vec<Vec3>, Vec3)> = Vec::with_capacity(ring_count + 1);
    for ring in 0..=ring_count {
        let t = ring as f32 / ring_count as f32;
        let center = Vec3::new(
            params.bend[0] * t * t,
            start_y + params.height * t,
            params.bend[1] * t * t,
        );
        let mut radius = lerp(params.base_radius, params.top_radius, t.powf(0.9))
            * (1.0 + params.bulge * (t * PI).sin());
        if ring == 0 {
            radius *= 1.12;
        }
        let twist = phase + t * 0.55;
        let mut points = Vec::with_capacity(sides);
        for side in 0..sides {
            let angle = twist + TAU * side as f32 / sides as f32;
            let jitter = 1.0 + params.jitter * rand_signed(params.seed, ring as u64, side as u64);
            points.push(
                center
                    + Vec3::new(
                        angle.cos() * radius * jitter,
                        0.0,
                        angle.sin() * radius * jitter,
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
        let cap = *center + Vec3::Y * 0.015;
        for side in 0..sides {
            let next = (side + 1) % sides;
            mesh.triangle(top[side], top[next], cap, Vec3::Y);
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

const ICO_VERTS: [[f32; 3]; 12] = [
    [-1.0, 1.618, 0.0],
    [1.0, 1.618, 0.0],
    [-1.0, -1.618, 0.0],
    [1.0, -1.618, 0.0],
    [0.0, -1.0, 1.618],
    [0.0, 1.0, 1.618],
    [0.0, -1.0, -1.618],
    [0.0, 1.0, -1.618],
    [1.618, 0.0, -1.0],
    [1.618, 0.0, 1.0],
    [-1.618, 0.0, -1.0],
    [-1.618, 0.0, 1.0],
];

const ICO_FACES: [[usize; 3]; 20] = [
    [0, 11, 5],
    [0, 5, 1],
    [0, 1, 7],
    [0, 7, 10],
    [0, 10, 11],
    [1, 5, 9],
    [5, 11, 4],
    [11, 10, 2],
    [10, 7, 6],
    [7, 1, 8],
    [3, 9, 4],
    [3, 4, 2],
    [3, 2, 6],
    [3, 6, 8],
    [3, 8, 9],
    [4, 9, 5],
    [2, 4, 11],
    [6, 2, 10],
    [8, 6, 7],
    [9, 8, 1],
];

pub(crate) fn add_blob(
    mesh: &mut FlatMesh,
    center: Vec3,
    scale: Vec3,
    seed: u64,
    lobe: u64,
    rotation: f32,
    jitter: f32,
) {
    let (sin, cos) = rotation.sin_cos();
    let mut vertices = [Vec3::ZERO; 12];
    for (index, base) in ICO_VERTS.iter().enumerate() {
        let unit = Vec3::from_array(*base).normalize();
        let radial = 1.0 + jitter * rand_signed(seed, lobe, index as u64);
        let local = Vec3::new(unit.x * scale.x, unit.y * scale.y, unit.z * scale.z) * radial;
        let rotated = Vec3::new(
            cos * local.x - sin * local.z,
            local.y,
            sin * local.x + cos * local.z,
        );
        vertices[index] = center + rotated;
    }
    for face in ICO_FACES {
        let a = vertices[face[0]];
        let b = vertices[face[1]];
        let c = vertices[face[2]];
        let hint = (a + b + c) / 3.0 - center;
        mesh.triangle(a, b, c, hint);
    }
}

fn add_cone_tier(
    mesh: &mut FlatMesh,
    center: Vec3,
    radius: f32,
    height: f32,
    sides: usize,
    seed: u64,
    tier: u64,
) {
    let phase = rand_unit(seed, tier, 2) * TAU;
    let sides = sides.max(4);
    let mut ring = Vec::with_capacity(sides);
    for side in 0..sides {
        let angle = phase + TAU * side as f32 / sides as f32;
        let jitter = 1.0 + 0.18 * rand_signed(seed, tier * 31 + side as u64, 3);
        ring.push(
            center
                + Vec3::new(
                    angle.cos() * radius * jitter,
                    0.0,
                    angle.sin() * radius * jitter,
                ),
        );
    }
    let apex = center
        + Vec3::new(
            0.05 * radius * rand_signed(seed, tier, 4),
            height,
            0.05 * radius * rand_signed(seed, tier, 5),
        );
    for side in 0..sides {
        let next = (side + 1) % sides;
        let hint = (ring[side] + ring[next] + apex) / 3.0 - center;
        mesh.triangle(ring[side], ring[next], apex, hint);
        mesh.triangle(ring[side], ring[next], center, Vec3::NEG_Y);
    }
}

#[allow(clippy::too_many_arguments)]
fn add_blade(
    mesh: &mut FlatMesh,
    base: Vec3,
    angle: f32,
    lean: f32,
    height: f32,
    width: f32,
    seed: u64,
    segments: usize,
) {
    let direction = Vec3::new(angle.cos(), 0.0, angle.sin());
    let side = Vec3::new(-direction.z, 0.0, direction.x);
    let mut previous: Option<(Vec3, Vec3)> = None;
    for segment in 0..=segments.max(1) {
        let t = segment as f32 / segments.max(1) as f32;
        let flare = 1.0 + 0.18 * rand_signed(seed, segment as u64, 6);
        let center = base
            + direction * (lean * height * t * t)
            + Vec3::Y * (height * t * (1.0 - 0.35 * lean * t));
        let half_width = width * (1.0 - 0.82 * t) * flare * 0.5;
        let left = center - side * half_width;
        let right = center + side * half_width;
        if let Some((previous_left, previous_right)) = previous {
            mesh.triangle_double(previous_left, previous_right, right);
            mesh.triangle_double(previous_left, right, left);
        }
        previous = Some((left, right));
    }
}

fn generate_tree(params: &TreeParams) -> PlantModel {
    let trunk = limb_flat(&LimbParams {
        seed: params.seed,
        sides: params.trunk_sides,
        height: params.trunk_height,
        base_radius: params.trunk_base_radius,
        top_radius: params.trunk_top_radius,
        bulge: 0.06,
        bend: [
            params.trunk_bend * rand_signed(params.seed, 7, 1),
            params.trunk_bend * rand_signed(params.seed, 7, 2),
        ],
        rings: params.trunk_rings,
        centered: false,
        jitter: 0.16,
        twist_phase: None,
    });
    let mut crown = FlatMesh::default();
    match params.crown {
        CrownShape::Blobs => {
            for lobe in 0..params.crown_lobes {
                let (lobe_id, center, scale) = if lobe == 0 {
                    (
                        0u64,
                        Vec3::new(0.0, params.crown_center_y + params.lobe_radius * 0.35, 0.0),
                        Vec3::splat(params.lobe_radius),
                    )
                } else {
                    let around = lobe - 1;
                    let ring_count = (params.crown_lobes - 1).max(1);
                    let angle = TAU * around as f32 / ring_count as f32
                        + 0.2 * rand_signed(params.seed, lobe as u64, 8);
                    let spread = params.crown_spread
                        * (0.75 + 0.35 * rand_unit(params.seed, lobe as u64, 9));
                    let lift =
                        params.lobe_radius * 0.25 * rand_signed(params.seed, lobe as u64, 10);
                    (
                        lobe as u64,
                        Vec3::new(
                            angle.cos() * spread,
                            params.crown_center_y + lift,
                            angle.sin() * spread,
                        ),
                        Vec3::new(
                            params.lobe_radius
                                * (0.82 + 0.3 * rand_unit(params.seed, lobe as u64, 11)),
                            params.lobe_radius
                                * params.lobe_y_scale
                                * (0.85 + 0.25 * rand_unit(params.seed, lobe as u64, 12)),
                            params.lobe_radius
                                * (0.82 + 0.3 * rand_unit(params.seed, lobe as u64, 13)),
                        ),
                    )
                };
                add_blob(
                    &mut crown,
                    center,
                    scale,
                    params.seed + 101,
                    lobe_id,
                    rand_unit(params.seed, lobe as u64, 14) * TAU,
                    0.2,
                );
            }
        }
        CrownShape::DroopingBlobs => {
            for lobe in 0..params.crown_lobes {
                let (lobe_id, center, scale) = if lobe == 0 {
                    (
                        0u64,
                        Vec3::new(0.0, params.crown_center_y + params.lobe_radius * 0.25, 0.0),
                        Vec3::splat(params.lobe_radius * 1.05),
                    )
                } else {
                    let around = lobe - 1;
                    let ring_count = (params.crown_lobes - 1).max(1);
                    let angle = TAU * around as f32 / ring_count as f32
                        + 0.25 * rand_signed(params.seed, lobe as u64, 8);
                    let spread =
                        params.crown_spread * (0.7 + 0.4 * rand_unit(params.seed, lobe as u64, 9));
                    let drop = params.lobe_radius
                        * (0.45 + 0.35 * rand_unit(params.seed, lobe as u64, 15));
                    (
                        lobe as u64,
                        Vec3::new(
                            angle.cos() * spread,
                            params.crown_center_y - if lobe % 2 == 0 { drop } else { 0.0 },
                            angle.sin() * spread,
                        ),
                        Vec3::new(
                            params.lobe_radius
                                * (0.85 + 0.25 * rand_unit(params.seed, lobe as u64, 11)),
                            params.lobe_radius
                                * params.lobe_y_scale
                                * (1.0 + 0.3 * rand_unit(params.seed, lobe as u64, 12)),
                            params.lobe_radius
                                * (0.85 + 0.25 * rand_unit(params.seed, lobe as u64, 13)),
                        ),
                    )
                };
                add_blob(
                    &mut crown,
                    center,
                    scale,
                    params.seed + 211,
                    lobe_id,
                    rand_unit(params.seed, lobe as u64, 14) * TAU,
                    0.22,
                );
            }
        }
        CrownShape::Tiered => {
            for tier in 0..params.conifer_tiers {
                let t = tier as f32 / params.conifer_tiers.max(1) as f32;
                let y = params.crown_center_y + t * params.conifer_height;
                let radius = params.conifer_base_radius
                    * (1.0 - 0.72 * t)
                    * (0.88 + 0.24 * rand_unit(params.seed, tier as u64, 16));
                let height = params.conifer_height / params.conifer_tiers.max(1) as f32 * 1.6;
                let offset = 0.08 * radius * rand_signed(params.seed, tier as u64, 17);
                add_cone_tier(
                    &mut crown,
                    Vec3::new(offset, y, -offset * 0.6),
                    radius,
                    height,
                    6,
                    params.seed + 307,
                    tier as u64,
                );
            }
        }
    }
    PlantModel {
        trunk: Some(trunk.into_bevy()),
        crown: crown.into_bevy(),
    }
}

fn generate_reeds(seed: u64) -> PlantModel {
    let mut mesh = FlatMesh::default();
    for stalk in 0..5 {
        let angle = TAU * stalk as f32 / 5.0 + rand_signed(seed, stalk, 1);
        let spread = 0.18 + 0.14 * rand_unit(seed, stalk, 2);
        let base = Vec3::new(angle.cos() * spread, 0.0, angle.sin() * spread);
        let height = 1.05 + 0.55 * rand_unit(seed, stalk, 3);
        let lean = 0.16 + 0.12 * rand_unit(seed, stalk, 4);
        let mut stalk_mesh = limb_flat(&LimbParams {
            seed: seed + stalk * 17 + 3,
            sides: 3,
            height,
            base_radius: 0.028,
            top_radius: 0.012,
            bulge: 0.0,
            bend: [angle.cos() * lean * height, angle.sin() * lean * height],
            rings: 3,
            centered: false,
            jitter: 0.1,
            twist_phase: None,
        });
        stalk_mesh.translate(base);
        mesh.append(stalk_mesh);
        let top = base
            + Vec3::new(
                angle.cos() * lean * height,
                height,
                angle.sin() * lean * height,
            );
        add_blob(
            &mut mesh,
            top,
            Vec3::new(0.055, 0.16, 0.055),
            seed + stalk,
            5,
            angle,
            0.12,
        );
        add_blade(
            &mut mesh,
            base + Vec3::Y * (height * 0.35),
            angle + 1.1,
            0.55,
            0.58,
            0.12,
            seed + stalk + 9,
            2,
        );
    }
    PlantModel {
        trunk: None,
        crown: mesh.into_bevy(),
    }
}

fn generate_fern(seed: u64) -> PlantModel {
    let mut mesh = FlatMesh::default();
    for frond in 0..7 {
        let angle = TAU * frond as f32 / 7.0 + 0.18 * rand_signed(seed, frond, 1);
        let length = 0.62 + 0.22 * rand_unit(seed, frond, 2);
        add_blade(
            &mut mesh,
            Vec3::new(0.0, 0.06, 0.0),
            angle,
            0.9 + 0.25 * rand_unit(seed, frond, 3),
            length,
            0.22,
            seed + frond,
            4,
        );
    }
    PlantModel {
        trunk: None,
        crown: mesh.into_bevy(),
    }
}

fn generate_flower(seed: u64) -> PlantModel {
    let stem = limb_flat(&LimbParams {
        seed,
        sides: 3,
        height: 0.55 + 0.15 * rand_unit(seed, 1, 2),
        base_radius: 0.024,
        top_radius: 0.015,
        bulge: 0.0,
        bend: [0.04, -0.02],
        rings: 2,
        centered: false,
        jitter: 0.08,
        twist_phase: None,
    });
    let stem_height = stem
        .positions
        .iter()
        .map(|position| position[1])
        .fold(0.0f32, f32::max);
    let mut crown = FlatMesh::default();
    let head = Vec3::new(0.04, stem_height, -0.02);
    for petal in 0..6 {
        let angle = TAU * petal as f32 / 6.0 + 0.15 * rand_signed(seed, petal, 3);
        let direction = Vec3::new(angle.cos(), 0.35, angle.sin()).normalize();
        let side = Vec3::new(-direction.z, 0.0, direction.x);
        let length = 0.16 + 0.05 * rand_unit(seed, petal, 4);
        let width = 0.07;
        let tip = head + direction * length;
        let left = head + side * width * 0.5 + direction * length * 0.45;
        let right = head - side * width * 0.5 + direction * length * 0.45;
        crown.triangle_double(head, left, tip);
        crown.triangle_double(head, tip, right);
    }
    add_blob(
        &mut crown,
        head + Vec3::Y * 0.03,
        Vec3::new(0.07, 0.06, 0.07),
        seed + 5,
        0,
        0.3,
        0.18,
    );
    PlantModel {
        trunk: Some(stem.into_bevy()),
        crown: crown.into_bevy(),
    }
}

fn generate_grass_tuft(seed: u64) -> PlantModel {
    let mut mesh = FlatMesh::default();
    for blade in 0..8 {
        let angle = TAU * blade as f32 / 8.0 + 0.35 * rand_signed(seed, blade, 1);
        let height = 0.34 + 0.26 * rand_unit(seed, blade, 2);
        let lean = 0.25 + 0.35 * rand_unit(seed, blade, 3);
        add_blade(
            &mut mesh,
            Vec3::new(
                0.08 * rand_signed(seed, blade, 4),
                0.0,
                0.08 * rand_signed(seed, blade, 5),
            ),
            angle,
            lean,
            height,
            0.07,
            seed + blade,
            2,
        );
    }
    PlantModel {
        trunk: None,
        crown: mesh.into_bevy(),
    }
}

/// Builds two deterministic seed variants for a vegetation kind.
pub(crate) fn plant_variants(kind: VegetationKind) -> Vec<PlantModel> {
    match kind {
        VegetationKind::Willow => (0..2)
            .map(|variant| {
                generate_tree(&TreeParams {
                    seed: 0x51f0_0000 + variant as u64 * 97,
                    trunk_sides: 6,
                    trunk_height: 2.2,
                    trunk_base_radius: 0.32,
                    trunk_top_radius: 0.16,
                    trunk_bend: 0.35,
                    trunk_rings: 3,
                    crown: CrownShape::DroopingBlobs,
                    crown_center_y: 3.45,
                    crown_spread: 1.25,
                    crown_lobes: 6,
                    lobe_radius: 0.78,
                    lobe_y_scale: 1.05,
                    conifer_base_radius: 0.0,
                    conifer_height: 0.0,
                    conifer_tiers: 0,
                })
            })
            .collect(),
        VegetationKind::Broadleaf => (0..2)
            .map(|variant| {
                generate_tree(&TreeParams {
                    seed: 0xb4a0_0000 + variant as u64 * 113,
                    trunk_sides: 6,
                    trunk_height: 2.55,
                    trunk_base_radius: 0.36,
                    trunk_top_radius: 0.18,
                    trunk_bend: 0.28,
                    trunk_rings: 3,
                    crown: CrownShape::Blobs,
                    crown_center_y: 3.75,
                    crown_spread: 0.95,
                    crown_lobes: 5,
                    lobe_radius: 1.02,
                    lobe_y_scale: 0.86,
                    conifer_base_radius: 0.0,
                    conifer_height: 0.0,
                    conifer_tiers: 0,
                })
            })
            .collect(),
        VegetationKind::Conifer => (0..2)
            .map(|variant| {
                generate_tree(&TreeParams {
                    seed: 0xc01f_0000 + variant as u64 * 131,
                    trunk_sides: 5,
                    trunk_height: 2.15,
                    trunk_base_radius: 0.30,
                    trunk_top_radius: 0.12,
                    trunk_bend: 0.12,
                    trunk_rings: 3,
                    crown: CrownShape::Tiered,
                    crown_center_y: 1.95,
                    crown_spread: 0.0,
                    crown_lobes: 0,
                    lobe_radius: 0.0,
                    lobe_y_scale: 1.0,
                    conifer_base_radius: 1.75,
                    conifer_height: 4.4,
                    conifer_tiers: 4,
                })
            })
            .collect(),
        VegetationKind::Reed => (0..2)
            .map(|variant| generate_reeds(0x4ee0_0000 + variant as u64 * 71))
            .collect(),
        VegetationKind::Fern => (0..2)
            .map(|variant| generate_fern(0xfe0a_0000_u64.wrapping_add(variant as u64 * 53)))
            .collect(),
        VegetationKind::Flower => (0..2)
            .map(|variant| generate_flower(0xf10a_0000 + variant as u64 * 37))
            .collect(),
        VegetationKind::GrassTuft => (0..2)
            .map(|variant| generate_grass_tuft(0x6fa5_0000 + variant as u64 * 41))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn validate(mesh: &BevyMesh) {
        let positions = match mesh.attribute(BevyMesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(values)) => values,
            _ => panic!("mesh has no positions"),
        };
        let normals = match mesh.attribute(BevyMesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(values)) => values,
            _ => panic!("mesh has no normals"),
        };
        assert!(!positions.is_empty());
        assert_eq!(positions.len(), normals.len());
        assert_eq!(
            positions.len() % 3,
            0,
            "flat triangles are non-indexed vertices"
        );
        for normal in normals {
            let length = Vec3::from_array(*normal).length();
            assert!((length - 1.0).abs() < 1e-3, "normal not unit: {length}");
        }
    }

    #[test]
    fn plant_variants_are_nonempty_flat_shaded_meshes() {
        for kind in [
            VegetationKind::Reed,
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
            VegetationKind::Fern,
            VegetationKind::Flower,
            VegetationKind::GrassTuft,
        ] {
            let variants = plant_variants(kind);
            assert!(!variants.is_empty());
            for model in variants {
                if let Some(trunk) = &model.trunk {
                    validate(trunk);
                }
                validate(&model.crown);
            }
        }
    }

    #[test]
    fn flat_mesh_orients_faces_by_hint_and_parameters_change_shape() {
        let mut mesh = FlatMesh::default();
        mesh.triangle(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::Y,
        );
        let normal = Vec3::from_array(mesh.normals[0]);
        assert!(normal.y > 0.99, "triangle flipped to face up: {normal}");
        let small = limb_flat(&LimbParams {
            seed: 1,
            sides: 5,
            height: 1.0,
            base_radius: 0.1,
            top_radius: 0.05,
            bulge: 0.0,
            bend: [0.0, 0.0],
            rings: 2,
            centered: false,
            jitter: 0.0,
            twist_phase: None,
        });
        let tall = limb_flat(&LimbParams {
            seed: 1,
            sides: 5,
            height: 3.0,
            base_radius: 0.1,
            top_radius: 0.05,
            bulge: 0.0,
            bend: [0.0, 0.0],
            rings: 2,
            centered: false,
            jitter: 0.0,
            twist_phase: None,
        });
        let max_y = |mesh: &FlatMesh| {
            mesh.positions
                .iter()
                .map(|position| position[1])
                .fold(f32::MIN, f32::max)
        };
        assert!(max_y(&tall) > max_y(&small) + 1.5);
    }
}
