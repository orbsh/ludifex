//! Regular voxel chunks and greedy meshing: a chunk's triangle count is
//! bounded by its visible faces after coplanar faces merge into one quad.

use ludifex_kernel::Mesh;

/// A dense regular grid of solid/empty voxels.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VoxelChunk {
    pub dims: [usize; 3],
    solid: Vec<bool>,
}

impl VoxelChunk {
    pub fn new(dims: [usize; 3]) -> Self {
        let count = dims[0] * dims[1] * dims[2];
        Self {
            dims,
            solid: vec![false; count],
        }
    }

    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.dims[0] * (y + self.dims[1] * z)
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, solid: bool) {
        assert!(x < self.dims[0] && y < self.dims[1] && z < self.dims[2]);
        let index = self.index(x, y, z);
        self.solid[index] = solid;
    }

    pub fn is_solid(&self, x: usize, y: usize, z: usize) -> bool {
        x < self.dims[0] && y < self.dims[1] && z < self.dims[2] && self.solid[self.index(x, y, z)]
    }

    pub fn fill(&mut self, solid: bool) {
        self.solid.fill(solid);
    }

    /// Local bounds of the chunk's voxel box, scaled by `voxel_size`.
    pub fn bounds(&self, voxel_size: f64) -> ([f64; 3], [f64; 3]) {
        (
            [0.0, 0.0, 0.0],
            [
                self.dims[0] as f64 * voxel_size,
                self.dims[1] as f64 * voxel_size,
                self.dims[2] as f64 * voxel_size,
            ],
        )
    }

    /// Greedy-meshes the exposed faces. Coplanar exposed faces of the same
    /// orientation merge into one quad; every quad emits two triangles.
    pub fn greedy_mesh(&self, voxel_size: f64) -> Mesh {
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<[u32; 3]> = Vec::new();
        for axis in 0..3usize {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            let width = self.dims[u];
            let height = self.dims[v];
            for plus in [true, false] {
                for layer in 0..=self.dims[axis] {
                    let mut mask = vec![false; width * height];
                    for j in 0..height {
                        for i in 0..width {
                            let mut at = [0usize; 3];
                            at[axis] = layer;
                            at[u] = i;
                            at[v] = j;
                            let above = self.is_solid(at[0], at[1], at[2]);
                            let below = if layer == 0 {
                                false
                            } else {
                                let mut b = at;
                                b[axis] = layer - 1;
                                self.is_solid(b[0], b[1], b[2])
                            };
                            mask[j * width + i] = if plus {
                                below && !above
                            } else {
                                above && !below
                            };
                        }
                    }
                    let mut used = vec![false; mask.len()];
                    for j in 0..height {
                        for i in 0..width {
                            let cell = j * width + i;
                            if !mask[cell] || used[cell] {
                                continue;
                            }
                            let mut w = 1usize;
                            while i + w < width
                                && mask[j * width + i + w]
                                && !used[j * width + i + w]
                            {
                                w += 1;
                            }
                            let mut h = 1usize;
                            while j + h < height {
                                let row = (j + h) * width + i;
                                if !(0..w).all(|k| mask[row + k] && !used[row + k]) {
                                    break;
                                }
                                h += 1;
                            }
                            for jj in 0..h {
                                for ii in 0..w {
                                    used[(j + jj) * width + i + ii] = true;
                                }
                            }
                            let coord = layer as f64 * voxel_size;
                            let u0 = i as f64 * voxel_size;
                            let u1 = (i + w) as f64 * voxel_size;
                            let v0 = j as f64 * voxel_size;
                            let v1 = (j + h) as f64 * voxel_size;
                            let corner = |uu: f64, vv: f64| -> [f32; 3] {
                                let mut p = [0.0f64; 3];
                                p[axis] = coord;
                                p[u] = uu;
                                p[v] = vv;
                                [p[0] as f32, p[1] as f32, p[2] as f32]
                            };
                            let base = positions.len() as u32;
                            positions.push(corner(u0, v0));
                            positions.push(corner(u1, v0));
                            positions.push(corner(u1, v1));
                            positions.push(corner(u0, v1));
                            if plus {
                                indices.push([base, base + 1, base + 2]);
                                indices.push([base, base + 2, base + 3]);
                            } else {
                                indices.push([base, base + 2, base + 1]);
                                indices.push([base, base + 3, base + 2]);
                            }
                        }
                    }
                }
            }
        }
        Mesh { positions, indices }
    }
}

/// A merged distant-chunk proxy (HLOD idea): the union bounding box of a
/// cluster of chunk bounds as one 12-triangle box.
pub fn hlod_proxy_mesh(bounds: &[([f64; 3], [f64; 3])]) -> Mesh {
    if bounds.is_empty() {
        return Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        };
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for (lo, hi) in bounds {
        for axis in 0..3 {
            min[axis] = min[axis].min(lo[axis]);
            max[axis] = max[axis].max(hi[axis]);
        }
    }
    let mut positions = Vec::with_capacity(8);
    for &z in &[min[2], max[2]] {
        for &y in &[min[1], max[1]] {
            for &x in &[min[0], max[0]] {
                positions.push([x as f32, y as f32, z as f32]);
            }
        }
    }
    let indices = vec![
        [0, 1, 3],
        [0, 3, 2],
        [4, 6, 7],
        [4, 7, 5],
        [0, 4, 5],
        [0, 5, 1],
        [2, 3, 7],
        [2, 7, 6],
        [0, 2, 6],
        [0, 6, 4],
        [1, 5, 7],
        [1, 7, 3],
    ];
    Mesh { positions, indices }
}
