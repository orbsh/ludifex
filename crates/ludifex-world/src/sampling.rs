//! Target sampling for player-view references: a point on a target surface,
//! with the target's normal and tangent, and the plane offset used to resolve
//! reference placements (ADR-0002, Phase 9f).
//!
//! `TerrainChunk` targets lie on the horizontal plane at the chunk's origin;
//! `WallSegment` targets lie on the vertical wall plane there. A chunk id is
//! decoded as two 32-bit grid coordinates (x in the low half, z in the high
//! half) scaled by [`CHUNK_SIZE`].

use crate::chunk::ChunkId;
use crate::conduit::{TargetId, TargetKind};
use crate::world::World;

/// The world-space side length of one terrain chunk.
pub const CHUNK_SIZE: f64 = 16.0;

/// One sampled point on a target: the point and its local frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetSample {
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub tangent: [f64; 3],
}

impl TargetSample {
    /// The second in-plane axis, completing a right-handed frame.
    pub fn bitangent(&self) -> [f64; 3] {
        cross(self.normal, self.tangent)
    }
}

/// Moves a sample by a 2D offset in the target's tangent plane. The result
/// stays on the target plane (its displacement is perpendicular to the normal).
pub fn offset_2d(sample: &TargetSample, offset: [f64; 2]) -> [f64; 3] {
    let bitangent = sample.bitangent();
    [
        sample.point[0] + sample.tangent[0] * offset[0] + bitangent[0] * offset[1],
        sample.point[1] + sample.tangent[1] * offset[0] + bitangent[1] * offset[1],
        sample.point[2] + sample.tangent[2] * offset[0] + bitangent[2] * offset[1],
    ]
}

/// Signed 32-bit grid coordinates of a chunk.
pub fn chunk_coords(chunk: ChunkId) -> (i32, i32) {
    ((chunk.0 as u32) as i32, ((chunk.0 >> 32) as u32) as i32)
}

/// Builds a chunk id from signed 32-bit grid coordinates.
pub fn chunk_from_coords(x: i32, z: i32) -> ChunkId {
    chunk_id_from_i64(x as i64, z as i64)
}

fn chunk_id_from_i64(x: i64, z: i64) -> ChunkId {
    let x = (x as i32 as u32) as u64;
    let z = (z as i32 as u32) as u64;
    ChunkId(x | (z << 32))
}

/// The world-space origin of a chunk.
pub fn chunk_origin(chunk: ChunkId) -> [f64; 3] {
    let (x, z) = chunk_coords(chunk);
    [x as f64 * CHUNK_SIZE, 0.0, z as f64 * CHUNK_SIZE]
}

/// The chunk containing a world-space point.
pub fn chunk_of_point(point: [f64; 3]) -> ChunkId {
    let x = (point[0] / CHUNK_SIZE).floor() as i64 as i32 as u32 as u64;
    let z = (point[2] / CHUNK_SIZE).floor() as i64 as i32 as u32 as u64;
    ChunkId(x | (z << 32))
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl World {
    /// Samples `target` at a 2D plane coordinate. Only `TerrainChunk` and
    /// `WallSegment` targets have a plane to sample; other targets return `None`.
    pub fn sample_target(&self, target: TargetId, at: [f64; 2]) -> Option<TargetSample> {
        let offer = self.offer_at(target)?;
        let (normal, tangent) = match offer.kind {
            TargetKind::TerrainChunk => ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            TargetKind::WallSegment => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            TargetKind::Feature { .. } | TargetKind::Anchor { .. } => return None,
        };
        let base = TargetSample {
            point: chunk_origin(offer.chunk),
            normal,
            tangent,
        };
        Some(TargetSample {
            point: offset_2d(&base, at),
            ..base
        })
    }
}
