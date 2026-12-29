//! Deterministic terrain generation: seeded value noise decides each column's
//! height; a chunk is a `[16, height, 16]` voxel column block.

use crate::chunk::ChunkId;
use crate::sampling::{CHUNK_SIZE, chunk_coords, chunk_from_coords};
use crate::voxel::VoxelChunk;
use crate::world::World;

const NOISE_SCALE_BLOCKS: f64 = 16.0;

/// A seeded heightmap terrain generator. `height` is the vertical voxel count
/// of every chunk; `base_height` and `amplitude` shape the column heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainGenerator {
    pub seed: u64,
    pub height: usize,
    pub base_height: usize,
    pub amplitude: usize,
}

impl TerrainGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            height: 24,
            base_height: 10,
            amplitude: 6,
        }
    }

    pub fn with_shape(mut self, height: usize, base_height: usize, amplitude: usize) -> Self {
        self.height = height.max(2);
        self.base_height = base_height.min(self.height - 1);
        self.amplitude = amplitude.min(self.height - 1);
        self
    }

    /// Column height at a world block coordinate; continuous across chunk
    /// boundaries because it only depends on world coordinates and the seed.
    pub fn height_at(&self, world_x: i64, world_z: i64) -> usize {
        let fx = world_x as f64 / NOISE_SCALE_BLOCKS;
        let fz = world_z as f64 / NOISE_SCALE_BLOCKS;
        let x0 = fx.floor() as i64;
        let z0 = fz.floor() as i64;
        let tx = smoothstep(fx - x0 as f64);
        let tz = smoothstep(fz - z0 as f64);
        let v00 = lattice(self.seed, x0, z0);
        let v10 = lattice(self.seed, x0 + 1, z0);
        let v01 = lattice(self.seed, x0, z0 + 1);
        let v11 = lattice(self.seed, x0 + 1, z0 + 1);
        let top = v00 + (v10 - v00) * tx;
        let bottom = v01 + (v11 - v01) * tx;
        let noise = top + (bottom - top) * tz;
        let max_height = self.height.saturating_sub(1) as f64;
        let raw = self.base_height as f64 + noise * self.amplitude as f64;
        raw.round().clamp(0.0, max_height) as usize
    }

    /// Generates one chunk's voxel content deterministically.
    pub fn chunk(&self, chunk: ChunkId) -> VoxelChunk {
        let (cx, cz) = chunk_coords(chunk);
        let mut voxels = VoxelChunk::new([CHUNK_SIZE as usize, self.height, CHUNK_SIZE as usize]);
        let origin_x = i64::from(cx) * CHUNK_SIZE as i64;
        let origin_z = i64::from(cz) * CHUNK_SIZE as i64;
        for z in 0..CHUNK_SIZE as usize {
            for x in 0..CHUNK_SIZE as usize {
                let column = self.height_at(origin_x + x as i64, origin_z + z as i64);
                for y in 0..column {
                    voxels.set(x, y, z, true);
                }
            }
        }
        voxels
    }

    /// Generates and stores a chunk only when it has no voxel content yet, so a
    /// player's dig/place edits are never overwritten. Returns true if created.
    pub fn ensure_chunk(&self, world: &mut World, chunk: ChunkId) -> bool {
        if world.chunk_voxels(chunk).is_some() {
            return false;
        }
        world.set_chunk_voxels(chunk, self.chunk(chunk));
        true
    }

    /// Ensures every chunk in the Chebyshev radius around `origin_chunk` exists;
    /// returns the newly generated chunk ids.
    pub fn ensure_around(
        &self,
        world: &mut World,
        origin_chunk: ChunkId,
        radius_chunks: u32,
    ) -> Vec<ChunkId> {
        let (ox, oz) = chunk_coords(origin_chunk);
        let radius = radius_chunks as i64;
        let mut generated = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let chunk =
                    chunk_from_coords((i64::from(ox) + dx) as i32, (i64::from(oz) + dz) as i32);
                if self.ensure_chunk(world, chunk) {
                    generated.push(chunk);
                }
            }
        }
        generated
    }
}

fn smoothstep(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

fn lattice(seed: u64, x: i64, z: i64) -> f64 {
    let mut hash = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94D0_49BB_1331_11EB);
    hash ^= hash >> 31;
    (hash & 0xffff) as f64 / 65_535.0 * 2.0 - 1.0
}
