//! Grass tufts as random clusters of 1-inch square pillars with dark outlines
//! and a top-collidable footprint.

use crate::lowpoly::{rand_signed, rand_unit};

const PILLAR_WIDTH: f32 = 0.025; // 1 inch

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

    /// Tall concealment clump: the same 1-inch pillars, but a wider dense
    /// cluster with stems taller than a standing person so someone can hide
    /// inside it. Sides remain pass-through; the top stays a one-way support.
    pub(crate) fn generate_tall(seed: u64) -> Self {
        let mut pillars = Vec::new();
        let spacing = 0.050f32;
        let grid = 22i32;
        let span = (grid - 1) as f32 * spacing * 0.5;
        for gx in 0..grid {
            for gz in 0..grid {
                let x0 = (gx as f32 - (grid - 1) as f32 * 0.5) * spacing;
                let z0 = (gz as f32 - (grid - 1) as f32 * 0.5) * spacing;
                let radius = (x0 * x0 + z0 * z0).sqrt();
                if radius > span {
                    continue;
                }
                let edge = 1.0 - (radius / span).clamp(0.0, 1.0);
                let cell = (gx * grid + gz) as u64;
                let keep = 0.50 + 0.35 * edge;
                if rand_unit(seed, cell * 11 + 1, 1) > keep {
                    continue;
                }
                let jitter_x = rand_signed(seed, cell * 11 + 2, 1) * 0.008;
                let jitter_z = rand_signed(seed, cell * 11 + 3, 1) * 0.008;
                let height = 1.95 + 0.55 * rand_unit(seed, cell * 11 + 4, 1);
                pillars.push(Pillar {
                    center_x: x0 + jitter_x,
                    center_z: z0 + jitter_z,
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
                height: 2.2,
            });
        }
        Self { pillars }
    }

    /// Block pieces for the shared canopy/plant material system: centres and
    /// half extents of every 1-inch pillar.
    pub(crate) fn pieces(&self) -> Vec<([f32; 3], [f32; 3])> {
        self.pillars
            .iter()
            .map(|pillar| {
                (
                    [pillar.center_x, pillar.height * 0.5, pillar.center_z],
                    [pillar.half, pillar.height * 0.5, pillar.half],
                )
            })
            .collect()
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tall_grass_clump_is_dense_and_taller_than_a_person() {
        let cluster = GrassCluster::generate_tall(0x7a11_0001);
        assert!(
            cluster.max_height() >= 1.85,
            "tall grass hides a 1.75 m character: {}",
            cluster.max_height()
        );
        assert!(
            cluster.pillars.len() >= 150,
            "dense enough to conceal: {} pillars",
            cluster.pillars.len()
        );
        let [hx, hz] = cluster.top_half_extents();
        assert!(hx >= 0.45 && hz >= 0.45, "wide enough: {hx} {hz}");
        let other = GrassCluster::generate_tall(0x7a11_0001);
        assert_eq!(
            cluster.pillars.len(),
            other.pillars.len(),
            "deterministic by seed"
        );
        let normal = GrassCluster::generate(0x7a11_0001);
        assert!(normal.max_height() < 0.6);
    }
}
