//! Grass tufts as random clusters of 1-inch square pillars with dark outlines
//! and a top-collidable footprint.

use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;

use crate::lowpoly::{FlatMesh, rand_signed, rand_unit};

const PILLAR_WIDTH: f32 = 0.025; // 1 inch
const OUTLINE_MARGIN: f32 = 0.006;

#[derive(Debug, Clone, Copy)]
struct Pillar {
    center_x: f32,
    center_z: f32,
    half: f32,
    height: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct GrassCluster {
    pillars: Vec<Pillar>,
}

impl GrassCluster {
    pub(crate) fn generate(seed: u64) -> Self {
        // Jittered 4x4 grid keeps the 1-inch pillars from intersecting while
        // still forming a random clump around the tuft origin.
        let mut pillars = Vec::new();
        let spacing = 0.048f32;
        for gx in 0..4 {
            for gz in 0..4 {
                let cell = (gx * 4 + gz) as u64;
                let place = rand_unit(seed, cell * 7 + 1, 1);
                if place < 0.22 {
                    continue;
                }
                let jitter_x = rand_signed(seed, cell * 7 + 2, 1) * 0.008;
                let jitter_z = rand_signed(seed, cell * 7 + 3, 1) * 0.008;
                let x = (gx as f32 - 1.5) * spacing + jitter_x;
                let z = (gz as f32 - 1.5) * spacing + jitter_z;
                if x.abs() > 0.11 || z.abs() > 0.11 {
                    continue;
                }
                let height = 0.18 + 0.26 * rand_unit(seed, cell * 7 + 4, 1);
                pillars.push(Pillar {
                    center_x: x,
                    center_z: z,
                    half: PILLAR_WIDTH * 0.5,
                    height,
                });
            }
        }
        if pillars.is_empty() {
            pillars.push(Pillar {
                center_x: 0.0,
                center_z: 0.0,
                half: PILLAR_WIDTH * 0.5,
                height: 0.30,
            });
        }
        Self { pillars }
    }

    pub(crate) fn max_height(&self) -> f32 {
        self.pillars
            .iter()
            .map(|pillar| pillar.height)
            .fold(0.0, f32::max)
    }

    pub(crate) fn top_half_extents(&self) -> [f32; 2] {
        let mut hx = 0.0f32;
        let mut hz = 0.0f32;
        for pillar in &self.pillars {
            hx = hx.max(pillar.center_x.abs() + pillar.half);
            hz = hz.max(pillar.center_z.abs() + pillar.half);
        }
        [hx.max(0.03), hz.max(0.03)]
    }

    /// Returns (lit surface mesh, dark outline hull mesh).
    pub(crate) fn build_meshes(&self) -> (BevyMesh, BevyMesh) {
        let mut crown = FlatMesh::default();
        let mut outline = FlatMesh::default();
        for pillar in &self.pillars {
            let center = Vec3::new(pillar.center_x, pillar.height * 0.5, pillar.center_z);
            let half = Vec3::new(pillar.half, pillar.height * 0.5, pillar.half);
            push_box(&mut crown, center, half);
            push_box(&mut outline, center, half + Vec3::splat(OUTLINE_MARGIN));
        }
        (crown.into_bevy(), outline.into_bevy())
    }
}

fn push_box(mesh: &mut FlatMesh, center: Vec3, half: Vec3) {
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;
    let faces = [
        (
            Vec3::X,
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1, z0),
        ),
        (
            Vec3::NEG_X,
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y0, z0),
            Vec3::new(x0, y1, z0),
            Vec3::new(x0, y1, z1),
        ),
        (
            Vec3::Y,
            Vec3::new(x0, y1, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
        ),
        (
            Vec3::NEG_Y,
            Vec3::new(x0, y0, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y0, z0),
            Vec3::new(x0, y0, z0),
        ),
        (
            Vec3::Z,
            Vec3::new(x1, y0, z1),
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y1, z1),
            Vec3::new(x1, y1, z1),
        ),
        (
            Vec3::NEG_Z,
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x0, y1, z0),
        ),
    ];
    for (normal, a, b, c, d) in faces {
        mesh.triangle(a, b, c, normal);
        mesh.triangle(a, c, d, normal);
    }
}
