//! Shared flat-shaded low-poly mesh helpers (flat face normals, duplicated
//! vertices, deterministic jitter). Map vegetation now lives in the
//! algorithm-generated block layout system in `canopy.rs`; the old low-poly
//! plant mesh generators were removed.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh as BevyMesh, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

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

    pub(crate) fn is_empty(&self) -> bool {
        self.positions.is_empty()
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn flat_mesh_orients_faces_by_hint() {
        let mut mesh = FlatMesh::default();
        mesh.triangle(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::Y,
        );
        let normal = Vec3::from_array(mesh.normals[0]);
        assert!(normal.y > 0.99, "triangle flipped to face up: {normal}");
        let mesh = mesh.into_bevy();
        let positions = match mesh.attribute(BevyMesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(values)) => values,
            _ => panic!("mesh has no positions"),
        };
        let normals = match mesh.attribute(BevyMesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(values)) => values,
            _ => panic!("mesh has no normals"),
        };
        assert_eq!(positions.len(), 3);
        assert_eq!(normals.len(), 3);
        let normal = Vec3::from_array(normals[0]);
        assert!((normal.length() - 1.0).abs() < 1e-3);
    }
}
