//! Mesh terrain: a chunked heightfield with carved rivers, moisture/sunlight
//! fields, stylised grass colouring and rule-based vegetation scatter.
//!
//! Unlike the legacy voxel terrain path, heights live on a shared grid
//! (vertices are shared across chunk boundaries) and are edited by sculpt
//! brushes; rivers are carved along downhill flow accumulation (D8), and
//! vegetation types come from moisture distance to water plus ray-marched
//! sunlight and slope.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::chunk::ChunkId;
use crate::sampling::{CHUNK_SIZE, chunk_coords, chunk_from_coords};
use crate::voxel::VoxelChunk;

pub const HEIGHTMAP_CELLS: usize = 128;
pub const HEIGHTMAP_CELL_SIZE: f32 = 1.0;
const MAX_HEIGHT: f32 = 60.0;
const SUN_DIRECTION: [f32; 3] = [-0.45, 0.80, 0.35];

/// Brush operation on heightfield terrain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SculptMode {
    Raise,
    Lower,
    Smooth,
    Flatten,
}

/// Vegetation kinds chosen by the moisture / sunlight / slope rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VegetationKind {
    Reed,
    Willow,
    Broadleaf,
    Conifer,
    Fern,
    Flower,
    GrassTuft,
    TallGrass,
}

/// Tree defense mode (ADR-0031): omni-directional trees have no vertical
/// faces and are the default; directional trees keep the layered occluding
/// generation as a selectable defensive kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TreeDefense {
    #[default]
    Omni,
    Directional,
}

/// Default share of directional defensive trees in the dev scene mix (8:2).
pub const DEFAULT_DIRECTIONAL_TREE_SHARE: f32 = 0.2;

/// One vegetation placement in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VegetationInstance {
    pub kind: VegetationKind,
    pub defense: TreeDefense,
    pub position: [f32; 3],
    pub scale: f32,
    pub rotation: f32,
}

/// One chunk's triangle mesh plus per-vertex sRGB colours.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainMesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
    pub colors: Vec<[f32; 3]>,
}

impl TerrainMesh {
    pub fn to_kernel_mesh(&self) -> ludifex_kernel::Mesh {
        ludifex_kernel::Mesh {
            positions: self.positions.clone(),
            indices: self.indices.clone(),
        }
    }
}

/// Footprint of the heightfield: a full rectangle or a flat-top hexagon
/// centred in a square grid (diameter = 2 * radius). Points outside the hex
/// are not land: meshes, scatter, movement and chunks clip to it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum MapShape {
    #[default]
    Rect,
    Hex {
        radius: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeightMap {
    pub cells: usize,
    pub cell_size: f32,
    pub seed: u64,
    pub heights: Vec<f32>,
    /// Per cell water surface height, or NAN when the cell is dry.
    pub river: Vec<f32>,
    /// Per cell moisture 0..1 (distance to river).
    pub moisture: Vec<f32>,
    /// Per cell sunlight 0..1 (slope + hillshade ray march).
    pub sunlight: Vec<f32>,
    pub version: u64,
    #[serde(default)]
    pub shape: MapShape,
    /// True once a player sculpt edit changed the heights; deterministic
    /// generation artifacts (like the spawn clearing) do not set it.
    #[serde(default)]
    pub sculpted: bool,
}

impl HeightMap {
    fn nodes(&self) -> usize {
        self.cells + 1
    }

    pub fn new_flat(cells: usize, cell_size: f32, height: f32) -> Self {
        let n = cells + 1;
        Self {
            cells,
            cell_size,
            seed: 0,
            heights: vec![height; n * n],
            river: vec![f32::NAN; cells * cells],
            moisture: vec![0.0; cells * cells],
            sunlight: vec![1.0; cells * cells],
            version: 0,
            shape: MapShape::Rect,
            sculpted: false,
        }
    }

    /// The default showcase map: rolling hills plus two mountain masses, a
    /// carved river network following downhill flow accumulation, moisture
    /// and sunlight fields. Ground is grass everywhere (no sand or rock).
    pub fn dev(seed: u64) -> Self {
        let cells = HEIGHTMAP_CELLS;
        let cell_size = HEIGHTMAP_CELL_SIZE;
        let n = cells + 1;
        let mut heights = vec![0.0f32; n * n];
        let peaks = [
            (88.0f32, 30.0f32, 26.0f32, 34.0f32),
            (34.0f32, 96.0f32, 17.0f32, 28.0f32),
            (18.0f32, 22.0f32, 10.0f32, 24.0f32),
        ];
        for j in 0..n {
            for i in 0..n {
                let x = i as f32 * cell_size;
                let z = j as f32 * cell_size;
                let rolling = value_noise(seed, x / 34.0, z / 34.0) * 4.2
                    + value_noise(seed ^ 0x55aa, x / 15.0, z / 15.0) * 1.3;
                let mut mountains = 0.0f32;
                for (px, pz, ph, pr) in peaks {
                    let d2 = ((x - px).powi(2) + (z - pz).powi(2)) / (pr * pr);
                    let falloff = (-d2 * 2.2).exp();
                    let ridge = 1.0 - value_noise(seed ^ 0x1234, x / 21.0, z / 21.0).abs();
                    mountains += ph * falloff * (0.55 + 0.55 * ridge * ridge);
                }
                let h = (7.0 + rolling + mountains).clamp(1.0, MAX_HEIGHT);
                heights[j * n + i] = h;
            }
        }
        let mut map = Self {
            cells,
            cell_size,
            seed,
            heights,
            river: vec![f32::NAN; cells * cells],
            moisture: vec![0.0; cells * cells],
            sunlight: vec![1.0; cells * cells],
            version: 1,
            shape: MapShape::Rect,
            sculpted: false,
        };
        map.carve_rivers();
        map.compute_moisture();
        map.compute_sunlight();
        map
    }

    /// Default 100 m diameter flat-top hexagon map: 112 m square grid so the
    /// 16 m chunk lattice stays integral; playable land is the centred hex
    /// of radius 50 m. Height composition follows the dev showcase map seeded
    /// with hex-relative peaks, rivers, moisture and sunlight fields.
    pub fn hex(seed: u64) -> Self {
        let cells = 112usize;
        let cell_size = 1.0f32;
        let n = cells + 1;
        let center = cells as f32 * cell_size * 0.5;
        let radius = 50.0f32;
        let mut heights = vec![0.0f32; n * n];
        let peaks = [
            (center + 22.0, center - 24.0, 26.0f32, 34.0f32),
            (center - 26.0, center + 22.0, 17.0, 28.0),
            (center - 12.0, center - 28.0, 10.0, 24.0),
        ];
        for j in 0..n {
            for i in 0..n {
                let x = i as f32 * cell_size;
                let z = j as f32 * cell_size;
                let rolling = value_noise(seed, x / 34.0, z / 34.0) * 4.2
                    + value_noise(seed ^ 0x55aa, x / 15.0, z / 15.0) * 1.3;
                let mut mountains = 0.0f32;
                for (px, pz, ph, pr) in peaks {
                    let d2 = ((x - px).powi(2) + (z - pz).powi(2)) / (pr * pr);
                    let falloff = (-d2 * 2.2).exp();
                    let ridge = 1.0 - value_noise(seed ^ 0x1234, x / 21.0, z / 21.0).abs();
                    mountains += ph * falloff * (0.55 + 0.55 * ridge * ridge);
                }
                let h = (7.0 + rolling + mountains).clamp(1.0, MAX_HEIGHT);
                heights[j * n + i] = h;
            }
        }
        let mut map = Self {
            cells,
            cell_size,
            seed,
            heights,
            river: vec![f32::NAN; cells * cells],
            moisture: vec![0.0; cells * cells],
            sunlight: vec![1.0; cells * cells],
            version: 1,
            shape: MapShape::Hex { radius },
            sculpted: false,
        };
        map.carve_rivers();
        map.compute_moisture();
        map.compute_sunlight();
        map
    }

    /// Large dynamically streamed world: 512 m square grid (32x32 chunks of
    /// 16 m) with the same centred flat-top hex footprint scaled to radius
    /// 256 m. Only chunks near the player or revealed by a skill are loaded.
    pub fn large(seed: u64) -> Self {
        let cells = 1024usize;
        let cell_size = 2.0f32;
        let n = cells + 1;
        let center = cells as f32 * cell_size * 0.5;
        let radius = 1024.0f32;
        let mut heights = vec![0.0f32; n * n];
        let peaks = [
            (center + 440.0, center - 480.0, 52.0f32, 600.0f32),
            (center - 520.0, center + 440.0, 34.0, 480.0),
            (center - 240.0, center - 560.0, 20.0, 400.0),
        ];
        for j in 0..n {
            for i in 0..n {
                let x = i as f32 * cell_size;
                let z = j as f32 * cell_size;
                let rolling = value_noise(seed, x / 34.0, z / 34.0) * 4.2
                    + value_noise(seed ^ 0x55aa, x / 15.0, z / 15.0) * 1.3;
                let mut mountains = 0.0f32;
                for (px, pz, ph, pr) in peaks {
                    let d2 = ((x - px).powi(2) + (z - pz).powi(2)) / (pr * pr);
                    let falloff = (-d2 * 2.2).exp();
                    let ridge = 1.0 - value_noise(seed ^ 0x1234, x / 21.0, z / 21.0).abs();
                    mountains += ph * falloff * (0.55 + 0.55 * ridge * ridge);
                }
                let h = (7.0 + rolling + mountains).clamp(1.0, MAX_HEIGHT);
                heights[j * n + i] = h;
            }
        }
        let mut map = Self {
            cells,
            cell_size,
            seed,
            heights,
            river: vec![f32::NAN; cells * cells],
            moisture: vec![0.0; cells * cells],
            sunlight: vec![1.0; cells * cells],
            version: 1,
            shape: MapShape::Hex { radius },
            sculpted: false,
        };
        map.carve_rivers();
        map.compute_moisture();
        map.compute_sunlight();
        map
    }

    pub fn extent(&self) -> f32 {
        self.cells as f32 * self.cell_size
    }

    /// Whether a world-space point is part of the map's playable footprint.
    pub fn contains_point(&self, world_x: f32, world_z: f32) -> bool {
        match self.shape {
            MapShape::Rect => {
                let extent = self.extent();
                world_x >= 0.0 && world_z >= 0.0 && world_x <= extent && world_z <= extent
            }
            MapShape::Hex { radius } => {
                let center = self.extent() * 0.5;
                let dx = (world_x - center).abs();
                let dz = (world_z - center).abs();
                let half_h = radius * 0.866_025_4;
                dx <= radius && dz <= half_h && dx * 0.866_025_4 + dz * 0.5 <= half_h
            }
        }
    }

    /// Clamps a position into the map footprint (rectangle or hexagon).
    pub fn clamp_point(&self, world_x: f32, world_z: f32) -> [f32; 2] {
        match self.shape {
            MapShape::Rect => {
                let extent = self.extent();
                [world_x.clamp(0.0, extent), world_z.clamp(0.0, extent)]
            }
            MapShape::Hex { radius } => {
                let center = self.extent() * 0.5;
                let dx = world_x - center;
                let dz = world_z - center;
                let ax = dx.abs();
                let az = dz.abs();
                let half_h = radius * 0.866_025_4;
                let ex = ax / radius;
                let ez = az / half_h;
                let es = (ax * 0.866_025_4 + az * 0.5) / half_h;
                let scale = ex.max(ez).max(es);
                if scale <= 1.0 {
                    [world_x, world_z]
                } else {
                    [center + dx / scale, center + dz / scale]
                }
            }
        }
    }

    fn idx(&self, i: usize, j: usize) -> usize {
        j * self.nodes() + i
    }

    fn cell_idx(&self, i: usize, j: usize) -> usize {
        j * self.cells + i
    }

    fn cell_height(&self, i: usize, j: usize) -> f32 {
        (self.heights[self.idx(i, j)]
            + self.heights[self.idx(i + 1, j)]
            + self.heights[self.idx(i, j + 1)]
            + self.heights[self.idx(i + 1, j + 1)])
            * 0.25
    }

    fn carve_rivers(&mut self) {
        let cells = self.cells;
        let mut order: Vec<(f32, usize)> = Vec::with_capacity(cells * cells);
        for j in 0..cells {
            for i in 0..cells {
                order.push((self.cell_height(i, j), self.cell_idx(i, j)));
            }
        }
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut accum = vec![1.0f32; cells * cells];
        let mut receiver = vec![None::<(usize, usize)>; cells * cells];
        for &(height, index) in &order {
            let i = index % cells;
            let j = index / cells;
            let mut best: Option<(usize, usize, f32)> = None;
            for dj in -1i32..=1 {
                for di in -1i32..=1 {
                    if di == 0 && dj == 0 {
                        continue;
                    }
                    let ni = i as i32 + di;
                    let nj = j as i32 + dj;
                    if ni < 0 || nj < 0 || ni >= cells as i32 || nj >= cells as i32 {
                        continue;
                    }
                    let (ni, nj) = (ni as usize, nj as usize);
                    let nh = self.cell_height(ni, nj);
                    if nh < height {
                        let dist = if di != 0 && dj != 0 {
                            std::f32::consts::SQRT_2
                        } else {
                            1.0
                        };
                        let score = (height - nh) / dist;
                        if best.is_none_or(|(_, _, bs)| score > bs) {
                            best = Some((ni, nj, score));
                        }
                    }
                }
            }
            if let Some((ni, nj, _)) = best {
                receiver[index] = Some((ni, nj));
            }
        }
        for &(_, index) in &order {
            if let Some((ni, nj)) = receiver[index] {
                accum[self.cell_idx(ni, nj)] += accum[index];
            }
        }
        let max_accum = accum.iter().copied().fold(0.0f32, f32::max);
        let threshold = (max_accum * 0.035).max(10.0);
        let mut river_cells = vec![false; cells * cells];
        for j in 0..cells {
            for i in 0..cells {
                let index = self.cell_idx(i, j);
                if accum[index] >= threshold {
                    river_cells[index] = true;
                    let depth = (0.75 + (accum[index] / threshold).ln().max(0.0) * 0.7).min(3.0);
                    let n = self.nodes();
                    for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let h = &mut self.heights[(j + dj) * n + (i + di)];
                        *h = (*h - depth * 0.55).clamp(0.5, MAX_HEIGHT);
                    }
                }
            }
        }
        // Recompute channel bed heights and water surfaces after carving.
        for j in 0..cells {
            for i in 0..cells {
                let index = self.cell_idx(i, j);
                if river_cells[index] {
                    let bed = self.cell_height(i, j);
                    self.river[index] = bed + 0.35;
                }
            }
        }
    }

    fn compute_moisture(&mut self) {
        let cells = self.cells;
        let mut distance = vec![u32::MAX; cells * cells];
        let mut queue = VecDeque::new();
        for j in 0..cells {
            for i in 0..cells {
                let index = self.cell_idx(i, j);
                if self.river[index].is_finite() {
                    distance[index] = 0;
                    queue.push_back((i, j));
                }
            }
        }
        while let Some((i, j)) = queue.pop_front() {
            let d = distance[self.cell_idx(i, j)];
            for (di, dj) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let ni = i as i32 + di;
                let nj = j as i32 + dj;
                if ni < 0 || nj < 0 || ni >= cells as i32 || nj >= cells as i32 {
                    continue;
                }
                let (ni, nj) = (ni as usize, nj as usize);
                let index = self.cell_idx(ni, nj);
                if distance[index] > d + 1 {
                    distance[index] = d + 1;
                    queue.push_back((ni, nj));
                }
            }
        }
        let max_dist = 26.0f32;
        for j in 0..cells {
            for i in 0..cells {
                let index = self.cell_idx(i, j);
                let d = if distance[index] == u32::MAX {
                    max_dist
                } else {
                    distance[index] as f32
                };
                self.moisture[index] = (1.0 - d / max_dist).clamp(0.0, 1.0);
            }
        }
    }

    fn compute_sunlight(&mut self) {
        let cells = self.cells;
        let sun_len = (SUN_DIRECTION[0] * SUN_DIRECTION[0]
            + SUN_DIRECTION[1] * SUN_DIRECTION[1]
            + SUN_DIRECTION[2] * SUN_DIRECTION[2])
            .sqrt();
        let sun = [
            SUN_DIRECTION[0] / sun_len,
            SUN_DIRECTION[1] / sun_len,
            SUN_DIRECTION[2] / sun_len,
        ];
        let horizontal = (sun[0] * sun[0] + sun[2] * sun[2]).sqrt().max(1e-4);
        let step_x = sun[0] / horizontal;
        let step_z = sun[2] / horizontal;
        let slope_per_unit = sun[1] / horizontal;
        let mut sunlight = vec![1.0f32; cells * cells];
        for j in 0..cells {
            for i in 0..cells {
                let h00 = self.heights[self.idx(i, j)];
                let h10 = self.heights[self.idx(i + 1, j)];
                let h01 = self.heights[self.idx(i, j + 1)];
                let dx = (h10 - h00) / self.cell_size;
                let dz = (h01 - h00) / self.cell_size;
                let normal = normalize([-dx, 1.0, -dz]);
                let direct =
                    (normal[0] * sun[0] + normal[1] * sun[1] + normal[2] * sun[2]).clamp(0.0, 1.0);
                let cx = (i as f32 + 0.5) * self.cell_size;
                let cz = (j as f32 + 0.5) * self.cell_size;
                let cy = self.cell_height(i, j);
                let mut shadowed = false;
                for step in 1..=28 {
                    let dist = step as f32 * 1.5;
                    let x = cx + step_x * dist;
                    let z = cz + step_z * dist;
                    if x < 0.0
                        || z < 0.0
                        || x > (cells as f32) * self.cell_size
                        || z > (cells as f32) * self.cell_size
                    {
                        break;
                    }
                    let terrain = self.height_at(x, z);
                    if terrain > cy + slope_per_unit * dist + 0.15 {
                        shadowed = true;
                        break;
                    }
                }
                let value = if shadowed {
                    0.12 + 0.15 * direct
                } else {
                    0.35 + 0.65 * direct
                };
                sunlight[self.cell_idx(i, j)] = value.clamp(0.0, 1.0);
            }
        }
        self.sunlight = sunlight;
    }

    /// Bilinear height at world coordinates.
    pub fn height_at(&self, world_x: f32, world_z: f32) -> f32 {
        let fx = (world_x / self.cell_size).clamp(0.0, self.cells as f32);
        let fz = (world_z / self.cell_size).clamp(0.0, self.cells as f32);
        let x0 = fx.floor() as usize;
        let z0 = fz.floor() as usize;
        let x1 = (x0 + 1).min(self.cells);
        let z1 = (z0 + 1).min(self.cells);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;
        let h00 = self.heights[self.idx(x0, z0)];
        let h10 = self.heights[self.idx(x1, z0)];
        let h01 = self.heights[self.idx(x0, z1)];
        let h11 = self.heights[self.idx(x1, z1)];
        let top = h00 + (h10 - h00) * tx;
        let bottom = h01 + (h11 - h01) * tx;
        top + (bottom - top) * tz
    }

    fn cell_samples(&self, i: usize, j: usize) -> (f32, f32) {
        let index = self.cell_idx(i.min(self.cells - 1), j.min(self.cells - 1));
        (self.moisture[index], self.sunlight[index])
    }

    /// Stylised grass colour; ground never uses sand/rock pigments.
    pub fn ground_color_at(&self, world_x: f32, world_z: f32) -> [f32; 3] {
        let i =
            ((world_x / self.cell_size).floor() as i32).clamp(0, self.cells as i32 - 1) as usize;
        let j =
            ((world_z / self.cell_size).floor() as i32).clamp(0, self.cells as i32 - 1) as usize;
        let (moisture, sunlight) = self.cell_samples(i, j);
        let h = self.height_at(world_x, world_z);
        let altitude = ((h - 6.0) / 22.0).clamp(0.0, 1.0);
        // Lush deep grass near water, brighter sunlit meadow grass, mossy high grass.
        let r = 0.30 + 0.14 * sunlight - 0.05 * moisture + 0.02 * altitude;
        let g = 0.52 + 0.18 * sunlight - 0.08 * altitude - 0.04 * moisture;
        let b = 0.16 + 0.08 * sunlight + 0.02 * moisture + 0.05 * altitude;
        [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]
    }

    /// World chunks covered by the heightfield (8x8 for the default map).
    pub fn chunk_ids(&self) -> Vec<ChunkId> {
        let per_side = (self.cells * self.cell_size as usize) / CHUNK_SIZE as usize;
        let mut chunks = Vec::with_capacity(per_side * per_side);
        for cz in 0..per_side {
            for cx in 0..per_side {
                let chunk = chunk_from_coords(cx as i32, cz as i32);
                if self.contains_chunk(chunk) {
                    chunks.push(chunk);
                }
            }
        }
        chunks
    }

    pub fn contains_chunk(&self, chunk: ChunkId) -> bool {
        let (cx, cz) = chunk_coords(chunk);
        let per_side = (self.cells as f32 * self.cell_size / CHUNK_SIZE as f32) as i32;
        if cx < 0 || cz < 0 || cx >= per_side || cz >= per_side {
            return false;
        }
        match self.shape {
            MapShape::Rect => true,
            MapShape::Hex { radius } => {
                let center = self.extent() * 0.5;
                let half_h = radius * 0.866_025_4;
                let x0 = cx as f32 * CHUNK_SIZE as f32 - center;
                let x1 = x0 + CHUNK_SIZE as f32;
                let z0 = cz as f32 * CHUNK_SIZE as f32 - center;
                let z1 = z0 + CHUNK_SIZE as f32;
                // Separating-axis test between the chunk square and the
                // flat-top hexagon (axes x, z and the slanted edge normal).
                if x1 < -radius || x0 > radius || z1 < -half_h || z0 > half_h {
                    return false;
                }
                let nx = 0.866_025_4f32;
                let nz = 0.5f32;
                let corners = [(x0, z0), (x1, z0), (x0, z1), (x1, z1)];
                let mut min_proj = f32::INFINITY;
                let mut max_proj = f32::NEG_INFINITY;
                for (x, z) in corners {
                    let projection = x * nx + z * nz;
                    min_proj = min_proj.min(projection);
                    max_proj = max_proj.max(projection);
                }
                !(max_proj < -half_h || min_proj > half_h)
            }
        }
    }

    /// Builds one chunk's heightfield grid mesh plus water quads for river
    /// cells. Vertices on shared chunk edges sample the same grid heights, so
    /// neighbouring meshes meet without cracks.
    pub fn chunk_mesh(&self, chunk: ChunkId) -> Option<TerrainMesh> {
        if !self.contains_chunk(chunk) {
            return None;
        }
        let (cx, cz) = chunk_coords(chunk);
        let cells_per_chunk = (CHUNK_SIZE as f32 / self.cell_size) as usize;
        let origin_x = cx as f32 * CHUNK_SIZE as f32;
        let origin_z = cz as f32 * CHUNK_SIZE as f32;
        let side = cells_per_chunk + 1;
        let mut positions = Vec::with_capacity(side * side);
        let mut colors = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                let wx = origin_x + i as f32 * self.cell_size;
                let wz = origin_z + j as f32 * self.cell_size;
                positions.push([
                    i as f32 * self.cell_size,
                    self.height_at(wx, wz),
                    j as f32 * self.cell_size,
                ]);
                colors.push(self.ground_color_at(wx, wz));
            }
        }
        let mut indices = Vec::with_capacity(cells_per_chunk * cells_per_chunk * 2);
        for j in 0..cells_per_chunk {
            for i in 0..cells_per_chunk {
                let cx_world = origin_x + (i as f32 + 0.5) * self.cell_size;
                let cz_world = origin_z + (j as f32 + 0.5) * self.cell_size;
                if !self.contains_point(cx_world, cz_world) {
                    continue;
                }
                let p0 = (j * side + i) as u32;
                let p1 = p0 + 1;
                let p3 = p0 + side as u32;
                let p2 = p3 + 1;
                indices.push([p0, p2, p1]);
                indices.push([p0, p3, p2]);
            }
        }
        // River water quads, one flat quad per river cell at its surface level.
        let cell0_x = (cx as usize) * cells_per_chunk;
        let cell0_z = (cz as usize) * cells_per_chunk;
        for j in 0..cells_per_chunk {
            for i in 0..cells_per_chunk {
                let gi = cell0_x + i;
                let gj = cell0_z + j;
                if gi >= self.cells || gj >= self.cells {
                    continue;
                }
                let level = self.river[self.cell_idx(gi, gj)];
                if !level.is_finite() {
                    continue;
                }
                let cx_world = origin_x + (i as f32 + 0.5) * self.cell_size;
                let cz_world = origin_z + (j as f32 + 0.5) * self.cell_size;
                if !self.contains_point(cx_world, cz_world) {
                    continue;
                }
                let base = positions.len() as u32;
                let x0 = i as f32 * self.cell_size;
                let x1 = x0 + self.cell_size;
                let z0 = j as f32 * self.cell_size;
                let z1 = z0 + self.cell_size;
                let water = [0.16, 0.50, 0.68];
                positions.push([x0, level, z0]);
                positions.push([x1, level, z0]);
                positions.push([x1, level, z1]);
                positions.push([x0, level, z1]);
                colors.extend_from_slice(&[water, water, water, water]);
                indices.push([base, base + 2, base + 1]);
                indices.push([base, base + 3, base + 2]);
            }
        }
        Some(TerrainMesh {
            positions,
            indices,
            colors,
        })
    }

    /// Deterministic rule-based vegetation scatter: jittered grid candidates
    /// checked against the river mask and typed by moisture, sunlight and slope.
    pub fn scatter_vegetation(&self) -> Vec<VegetationInstance> {
        self.scatter_vegetation_with_tree_ratio(DEFAULT_DIRECTIONAL_TREE_SHARE)
    }

    /// Same scatter with an explicit directional-tree share (0 = all omni,
    /// 1 = all directional). The dev scene uses 0.2 (8:2 omni:directional).
    pub fn scatter_vegetation_with_tree_ratio(
        &self,
        directional_tree_share: f32,
    ) -> Vec<VegetationInstance> {
        let directional_tree_share = directional_tree_share.clamp(0.0, 1.0);
        let mut instances = Vec::new();
        for j in 0..self.cells {
            for i in 0..self.cells {
                if let Some(instance) = self.vegetation_at_cell(i, j, directional_tree_share) {
                    instances.push(instance);
                }
            }
        }
        instances
    }

    /// Deterministic vegetation inside one 16 m chunk only; returns each
    /// instance with its stable cell index (used as the tree collision key).
    pub fn scatter_vegetation_in_chunk(
        &self,
        chunk: ChunkId,
        directional_tree_share: f32,
    ) -> Vec<(usize, VegetationInstance)> {
        let directional_tree_share = directional_tree_share.clamp(0.0, 1.0);
        let (cx, cz) = chunk_coords(chunk);
        let cells_per_chunk = (CHUNK_SIZE as f32 / self.cell_size) as usize;
        if cx < 0 || cz < 0 {
            return Vec::new();
        }
        let base_i = cx as usize * cells_per_chunk;
        let base_j = cz as usize * cells_per_chunk;
        let mut out = Vec::new();
        for j in base_j..(base_j + cells_per_chunk).min(self.cells) {
            for i in base_i..(base_i + cells_per_chunk).min(self.cells) {
                if let Some(instance) = self.vegetation_at_cell(i, j, directional_tree_share) {
                    out.push((self.cell_idx(i, j), instance));
                }
            }
        }
        out
    }

    fn vegetation_at_cell(
        &self,
        i: usize,
        j: usize,
        directional_tree_share: f32,
    ) -> Option<VegetationInstance> {
        let _ = directional_tree_share;
        let wx = (i as f32 + 0.5) * self.cell_size;
        let wz = (j as f32 + 0.5) * self.cell_size;
        if !self.contains_point(wx, wz) {
            return None;
        }
        let index = self.cell_idx(i, j);
        if self.river[index].is_finite() {
            return None;
        }
        let moisture = self.moisture[index];
        let sunlight = self.sunlight[index];
        let slope = self.cell_slope(i, j);
        if slope > 0.85 {
            return None;
        }
        let hash = cell_hash(self.seed, i as i64, j as i64, 0x51ed);
        let roll = (hash & 0xffff) as f32 / 65535.0;
        let kind = if moisture > 0.78 {
            if roll < 0.50 {
                Some(VegetationKind::Reed)
            } else if roll < 0.68 {
                Some(VegetationKind::Willow)
            } else {
                Some(VegetationKind::Broadleaf)
            }
        } else if moisture > 0.52 {
            if sunlight > 0.58 && roll < 0.26 {
                Some(VegetationKind::Broadleaf)
            } else if sunlight < 0.34 && roll < 0.30 {
                Some(VegetationKind::Fern)
            } else if roll < 0.46 {
                Some(VegetationKind::Flower)
            } else if roll < 0.66 {
                Some(VegetationKind::TallGrass)
            } else {
                Some(VegetationKind::GrassTuft)
            }
        } else if moisture > 0.30 {
            if sunlight > 0.55 && roll < 0.18 {
                Some(VegetationKind::Conifer)
            } else if roll < 0.42 {
                Some(VegetationKind::Flower)
            } else if roll < 0.60 {
                Some(VegetationKind::TallGrass)
            } else {
                Some(VegetationKind::GrassTuft)
            }
        } else if sunlight > 0.60 && roll < 0.12 {
            Some(VegetationKind::Conifer)
        } else if roll < 0.34 {
            Some(VegetationKind::TallGrass)
        } else if roll < 0.58 {
            Some(VegetationKind::GrassTuft)
        } else {
            None
        };
        let kind = kind?;
        // Trees are thinned independently of the understory; the
        // separate density roll stops low `roll` (tree-heavy) bands
        // from also being the densest cells.
        if matches!(
            kind,
            VegetationKind::Willow | VegetationKind::Broadleaf | VegetationKind::Conifer
        ) {
            let gate = cell_hash(self.seed, i as i64, j as i64, 0x7ee5) & 0xff;
            if gate > 160 {
                return None;
            }
        } else if kind == VegetationKind::TallGrass {
            // Tall clumps are larger meshes: keep them occasional on
            // the map (the clearing adds a few guaranteed ones).
            let gate = cell_hash(self.seed, i as i64, j as i64, 0x7a11) & 0xff;
            if gate > 24 {
                return None;
            }
        }
        let density_roll = cell_hash(self.seed, i as i64, j as i64, 0xd3a5) & 0xffff;
        let density = 0.07 + 0.25 * moisture;
        if (density_roll as f32 / 65535.0) > density {
            return None;
        }
        let jx = ((hash >> 16) & 0xff) as f32 / 255.0;
        let jz = ((hash >> 24) & 0xff) as f32 / 255.0;
        let wx = (i as f32 + jx) * self.cell_size;
        let wz = (j as f32 + jz) * self.cell_size;
        if !self.contains_point(wx, wz) {
            return None;
        }
        let ci = ((wx / self.cell_size).floor() as usize).min(self.cells - 1);
        let cj = ((wz / self.cell_size).floor() as usize).min(self.cells - 1);
        if self.river[self.cell_idx(ci, cj)].is_finite() {
            return None;
        }
        let scale = 0.75 + ((hash >> 32) & 0xff) as f32 / 255.0 * 0.7;
        let rotation = ((hash >> 40) & 0xffff) as f32 / 65535.0 * std::f32::consts::TAU;
        let defense = if matches!(
            kind,
            VegetationKind::Willow | VegetationKind::Broadleaf | VegetationKind::Conifer
        ) {
            let mode_roll =
                (cell_hash(self.seed, i as i64, j as i64, 0x7def) & 0xffff) as f32 / 65535.0;
            if mode_roll < directional_tree_share {
                TreeDefense::Directional
            } else {
                TreeDefense::Omni
            }
        } else {
            TreeDefense::Omni
        };
        Some(VegetationInstance {
            kind,
            defense,
            position: [wx, self.height_at(wx, wz), wz],
            scale,
            rotation,
        })
    }

    fn cell_slope(&self, i: usize, j: usize) -> f32 {
        let h00 = self.heights[self.idx(i, j)];
        let h10 = self.heights[self.idx(i + 1, j)];
        let h01 = self.heights[self.idx(i, j + 1)];
        let h11 = self.heights[self.idx(i + 1, j + 1)];
        let dx = ((h10 + h11) - (h00 + h01)) * 0.5 / self.cell_size;
        let dz = ((h01 + h11) - (h00 + h10)) * 0.5 / self.cell_size;
        (dx * dx + dz * dz).sqrt()
    }

    /// Applies a sculpt brush to the heightfield; returns the chunks touched.
    pub fn sculpt(
        &mut self,
        center: [f32; 2],
        radius: f32,
        strength: f32,
        mode: SculptMode,
    ) -> Vec<ChunkId> {
        if radius <= 0.0 || !radius.is_finite() || !strength.is_finite() {
            return Vec::new();
        }
        let old = if mode == SculptMode::Smooth {
            Some(self.heights.clone())
        } else {
            None
        };
        let target = self.height_at(center[0], center[1]);
        let min_i = ((center[0] - radius) / self.cell_size).floor() as i32 - 1;
        let max_i = ((center[0] + radius) / self.cell_size).ceil() as i32 + 1;
        let min_j = ((center[1] - radius) / self.cell_size).floor() as i32 - 1;
        let max_j = ((center[1] + radius) / self.cell_size).ceil() as i32 + 1;
        let mut touched = std::collections::BTreeSet::new();
        for j in min_j.max(0)..=max_j.min(self.cells as i32) {
            for i in min_i.max(0)..=max_i.min(self.cells as i32) {
                let wx = i as f32 * self.cell_size;
                let wz = j as f32 * self.cell_size;
                let dist = ((wx - center[0]).powi(2) + (wz - center[1]).powi(2)).sqrt();
                if dist > radius {
                    continue;
                }
                let t = 1.0 - dist / radius;
                let falloff = t * t * (3.0 - 2.0 * t);
                let index = self.idx(i as usize, j as usize);
                let current = self.heights[index];
                let delta = match mode {
                    SculptMode::Raise => strength * falloff,
                    SculptMode::Lower => -strength * falloff,
                    SculptMode::Flatten => (target - current) * strength.clamp(0.0, 1.0) * falloff,
                    SculptMode::Smooth => {
                        let old_heights = old.as_ref().expect("smooth snapshot");
                        let mut sum = 0.0f32;
                        let mut count = 0.0f32;
                        for dj in -1i32..=1 {
                            for di in -1i32..=1 {
                                let ni = i + di;
                                let nj = j + dj;
                                if ni >= 0
                                    && nj >= 0
                                    && ni <= self.cells as i32
                                    && nj <= self.cells as i32
                                {
                                    sum += old_heights[self.idx(ni as usize, nj as usize)];
                                    count += 1.0;
                                }
                            }
                        }
                        let avg = sum / count;
                        (avg - current) * strength.clamp(0.0, 1.0) * falloff
                    }
                };
                self.heights[index] = (current + delta).clamp(0.0, MAX_HEIGHT);
                let chunk_x = i / 16;
                let chunk_z = j / 16;
                if chunk_x < 8 && chunk_z < 8 {
                    touched.insert(chunk_from_coords(chunk_x, chunk_z));
                }
                if i > 0 && i % 16 == 0 {
                    touched.insert(chunk_from_coords(chunk_x - 1, chunk_z));
                }
                if j > 0 && j % 16 == 0 {
                    touched.insert(chunk_from_coords(chunk_x, chunk_z - 1));
                }
            }
        }
        if !touched.is_empty() {
            self.version += 1;
            self.sculpted = true;
        }
        touched.into_iter().collect()
    }

    /// Ray casts onto the heightfield (used by the sculpt brush under the
    /// crosshair).
    pub fn raycast(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance: f32,
    ) -> Option<[f32; 3]> {
        let len = (direction[0] * direction[0]
            + direction[1] * direction[1]
            + direction[2] * direction[2])
            .sqrt();
        if len < 1e-6 || max_distance <= 0.0 {
            return None;
        }
        let dir = [direction[0] / len, direction[1] / len, direction[2] / len];
        let extent = self.cells as f32 * self.cell_size;
        let step = 0.25f32;
        let mut t = 0.0f32;
        let mut previous_above = true;
        while t <= max_distance {
            let p = [
                origin[0] + dir[0] * t,
                origin[1] + dir[1] * t,
                origin[2] + dir[2] * t,
            ];
            if p[0] >= 0.0 && p[2] >= 0.0 && p[0] <= extent && p[2] <= extent {
                let ground = self.height_at(p[0], p[2]);
                let above = p[1] > ground;
                if !above {
                    let hit_t = if previous_above {
                        (t - step * 0.5).max(0.0)
                    } else {
                        t
                    };
                    let hit = [
                        origin[0] + dir[0] * hit_t,
                        self.height_at(origin[0] + dir[0] * hit_t, origin[2] + dir[2] * hit_t),
                        origin[2] + dir[2] * hit_t,
                    ];
                    return Some(hit);
                }
                previous_above = above;
            }
            if dir[1] > 0.0 && p[1] > MAX_HEIGHT + 20.0 {
                break;
            }
            t += step;
        }
        None
    }

    /// Legacy voxel view of the heightfield (for systems that still expect
    /// voxel chunks); not used by the mesh terrain renderer.
    pub fn to_voxel_chunk(&self, chunk: ChunkId) -> Option<VoxelChunk> {
        if !self.contains_chunk(chunk) {
            return None;
        }
        let (cx, cz) = chunk_coords(chunk);
        let mut voxels = VoxelChunk::new([16, 32, 16]);
        for z in 0..16 {
            for x in 0..16 {
                let wx = (cx as f32 * 16.0 + x as f32) * self.cell_size;
                let wz = (cz as f32 * 16.0 + z as f32) * self.cell_size;
                let top = self.height_at(wx, wz).round().clamp(0.0, 31.0) as usize;
                for y in 0..top {
                    voxels.set(x, y, z, true);
                }
            }
        }
        Some(voxels)
    }
}

fn cell_hash(seed: u64, x: i64, z: i64, salt: u64) -> u64 {
    let mut hash = seed
        ^ salt
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94D0_49BB_1331_11EB);
    hash ^ (hash >> 31)
}

fn value_noise(seed: u64, x: f32, z: f32) -> f32 {
    let x0 = x.floor() as i64;
    let z0 = z.floor() as i64;
    let tx = smoothstep(x - x0 as f32);
    let tz = smoothstep(z - z0 as f32);
    let lattice = |xi: i64, zi: i64| -> f32 {
        let h = cell_hash(seed, xi, zi, 0x2545);
        (h & 0xffff) as f32 / 65535.0 * 2.0 - 1.0
    };
    let v00 = lattice(x0, z0);
    let v10 = lattice(x0 + 1, z0);
    let v01 = lattice(x0, z0 + 1);
    let v11 = lattice(x0 + 1, z0 + 1);
    let top = v00 + (v10 - v00) * tx;
    let bottom = v01 + (v11 - v01) * tx;
    top + (bottom - top) * tz
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / len, v[1] / len, v[2] / len]
}

#[cfg(test)]
mod tree_defense_tests {
    use super::*;

    #[test]
    fn dev_scene_mixes_omni_and_directional_trees_8_to_2() {
        let map = HeightMap::dev(2026);
        let instances = map.scatter_vegetation();
        let trees: Vec<&VegetationInstance> = instances
            .iter()
            .filter(|instance| {
                matches!(
                    instance.kind,
                    VegetationKind::Willow | VegetationKind::Broadleaf | VegetationKind::Conifer
                )
            })
            .collect();
        assert!(!trees.is_empty());
        let directional = trees
            .iter()
            .filter(|instance| instance.defense == TreeDefense::Directional)
            .count();
        let share = directional as f32 / trees.len() as f32;
        assert!(
            (share - DEFAULT_DIRECTIONAL_TREE_SHARE).abs() < 0.08,
            "directional tree share {share} should be near 0.2"
        );
        let all_omni = map.scatter_vegetation_with_tree_ratio(0.0);
        assert!(
            all_omni
                .iter()
                .filter(|instance| matches!(
                    instance.kind,
                    VegetationKind::Willow | VegetationKind::Broadleaf | VegetationKind::Conifer
                ))
                .all(|instance| instance.defense == TreeDefense::Omni)
        );
    }

    #[test]
    fn hex_map_clips_terrain_scatter_and_movement_to_the_hexagon() {
        let map = HeightMap::hex(2026);
        let center = map.extent() * 0.5;
        assert!(map.contains_point(center, center));
        assert!(
            !map.contains_point(0.5, 0.5),
            "square corner is outside the hex"
        );
        assert!(
            !map.contains_point(111.5, 111.5),
            "square corner is outside the hex"
        );
        let chunks = map.chunk_ids();
        assert!(
            chunks.len() > 16 && chunks.len() < 49,
            "hex clips 7x7 chunks: {}",
            chunks.len()
        );
        let instances = map.scatter_vegetation_with_tree_ratio(0.2);
        assert!(!instances.is_empty());
        assert!(
            instances
                .iter()
                .all(|instance| map.contains_point(instance.position[0], instance.position[2]))
        );
        let [x, z] = map.clamp_point(-50.0, center);
        assert!((x - (center - 50.0)).abs() < 0.01 && (z - center).abs() < 0.01);
    }
    #[test]
    fn chunk_scatter_is_exactly_the_global_scatter_partitioned_by_chunk() {
        let map = HeightMap::dev(77);
        let share = 0.2;
        let global = map.scatter_vegetation_with_tree_ratio(share);
        let mut chunked = Vec::new();
        for chunk in map.chunk_ids() {
            chunked.extend(
                map.scatter_vegetation_in_chunk(chunk, share)
                    .into_iter()
                    .map(|(_, instance)| instance),
            );
        }
        assert_eq!(chunked.len(), global.len());
        let key = |instance: &VegetationInstance| {
            (
                instance.position[0].to_bits(),
                instance.position[2].to_bits(),
                instance.kind as u8,
            )
        };
        let mut global_keys: Vec<_> = global.iter().map(key).collect();
        let mut chunked_keys: Vec<_> = chunked.iter().map(key).collect();
        global_keys.sort_unstable();
        chunked_keys.sort_unstable();
        assert_eq!(chunked_keys, global_keys);
    }
}
