//! Voxel picking: DDA ray traversal over world voxel cells finds the first
//! solid voxel, its chunk-local coordinate and the face normal that was hit.

use crate::chunk::ChunkId;
use crate::sampling::{CHUNK_SIZE, chunk_from_coords};
use crate::world::World;

/// One picked voxel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoxelHit {
    pub chunk: ChunkId,
    pub at: [i32; 3],
    pub world: [i64; 3],
    pub point: [f64; 3],
    pub normal: [i32; 3],
}

impl World {
    /// Maps a world voxel cell to `(chunk, local voxel)` when that chunk is
    /// loaded and the cell lies inside its voxel bounds.
    pub fn voxel_location(&self, world_cell: [i64; 3]) -> Option<(ChunkId, [i32; 3])> {
        let size = CHUNK_SIZE as i64;
        let cx = world_cell[0].div_euclid(size);
        let cz = world_cell[2].div_euclid(size);
        if cx < i64::from(i32::MIN)
            || cx > i64::from(i32::MAX)
            || cz < i64::from(i32::MIN)
            || cz > i64::from(i32::MAX)
        {
            return None;
        }
        let chunk = chunk_from_coords(cx as i32, cz as i32);
        let voxels = self.chunk_voxels(chunk)?;
        let lx = world_cell[0] - cx * size;
        let lz = world_cell[2] - cz * size;
        if lx < 0 || lz < 0 || world_cell[1] < 0 {
            return None;
        }
        let (lx, ly, lz) = (lx as usize, world_cell[1] as usize, lz as usize);
        if lx >= voxels.dims[0] || ly >= voxels.dims[1] || lz >= voxels.dims[2] {
            return None;
        }
        Some((chunk, [lx as i32, ly as i32, lz as i32]))
    }

    /// Casts a ray from `origin` along `direction` up to `max_distance` and
    /// returns the first solid voxel. The ray starts in the cell containing
    /// `origin`; a hit in that cell reports a zero normal.
    pub fn raycast_voxel(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
    ) -> Option<VoxelHit> {
        let length = (direction[0] * direction[0]
            + direction[1] * direction[1]
            + direction[2] * direction[2])
            .sqrt();
        if length < 1e-12 || max_distance <= 0.0 {
            return None;
        }
        let dir = [
            direction[0] / length,
            direction[1] / length,
            direction[2] / length,
        ];
        let mut cell = [
            origin[0].floor() as i64,
            origin[1].floor() as i64,
            origin[2].floor() as i64,
        ];
        let mut step = [0i64; 3];
        let mut t_max = [f64::INFINITY; 3];
        let mut t_delta = [f64::INFINITY; 3];
        for axis in 0..3 {
            if dir[axis] > 0.0 {
                step[axis] = 1;
                t_max[axis] = (cell[axis] as f64 + 1.0 - origin[axis]) / dir[axis];
                t_delta[axis] = 1.0 / dir[axis];
            } else if dir[axis] < 0.0 {
                step[axis] = -1;
                t_max[axis] = (cell[axis] as f64 - origin[axis]) / dir[axis];
                t_delta[axis] = -1.0 / dir[axis];
            }
        }
        let mut entry_t = 0.0;
        let mut normal = [0i32; 3];
        for _ in 0..4096 {
            if entry_t > max_distance {
                break;
            }
            if let Some((chunk, at)) = self.voxel_location(cell)
                && let Some(voxels) = self.chunk_voxels(chunk)
                && voxels.is_solid(at[0] as usize, at[1] as usize, at[2] as usize)
            {
                return Some(VoxelHit {
                    chunk,
                    at,
                    world: cell,
                    point: [
                        origin[0] + dir[0] * entry_t,
                        origin[1] + dir[1] * entry_t,
                        origin[2] + dir[2] * entry_t,
                    ],
                    normal,
                });
            }
            let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
                0
            } else if t_max[1] <= t_max[2] {
                1
            } else {
                2
            };
            if t_max[axis] > max_distance || step[axis] == 0 {
                break;
            }
            entry_t = t_max[axis];
            cell[axis] += step[axis];
            normal = [0; 3];
            normal[axis] = -step[axis] as i32;
            t_max[axis] += t_delta[axis];
        }
        None
    }
}
