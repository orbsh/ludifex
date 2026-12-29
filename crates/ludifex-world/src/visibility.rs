//! Chunk-level visibility for regular voxel terrain: flood-fill from the
//! camera's chunk outward; an occluder chunk is visible itself but does not
//! let the flood pass through to the chunks behind it.

use std::collections::{BTreeSet, VecDeque};

use crate::chunk::ChunkId;

fn coords(chunk: ChunkId) -> (i64, i64) {
    let x = (chunk.0 as u32) as i32 as i64;
    let z = ((chunk.0 >> 32) as u32) as i32 as i64;
    (x, z)
}

fn from_coords(x: i64, z: i64) -> ChunkId {
    let x = (x as i32 as u32) as u64;
    let z = (z as i32 as u32) as u64;
    ChunkId(x | (z << 32))
}

/// The chunks visible from `origin` within `radius_chunks` (Chebyshev
/// distance). `occluders` block expansion past themselves, so they stay in
/// the result while chunks wholly behind them are skipped.
pub fn visible_chunks(
    origin: ChunkId,
    radius_chunks: u32,
    occluders: &BTreeSet<ChunkId>,
) -> BTreeSet<ChunkId> {
    let mut visible = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(origin);
    let (ox, oz) = coords(origin);
    let radius = radius_chunks as i64;
    while let Some(chunk) = queue.pop_front() {
        if !visited.insert(chunk) {
            continue;
        }
        let (x, z) = coords(chunk);
        if (x - ox).abs().max((z - oz).abs()) > radius {
            continue;
        }
        visible.insert(chunk);
        if chunk != origin && occluders.contains(&chunk) {
            continue;
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = x + dx;
            let nz = z + dz;
            if nx.abs_diff(ox).max(nz.abs_diff(oz)) <= radius as u64 {
                queue.push_back(from_coords(nx, nz));
            }
        }
    }
    visible
}
