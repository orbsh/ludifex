//! Tree canopy as layered plank shells.
//!
//! Double-random algorithm:
//! 1. A coarse silhouette is stacked from 6-foot cubes in connected random
//!    layers (species differ mainly in layer count).
//! 2. Every exposed cube face is split into 4 or 9 sub-panels, some omitted,
//!    with gaps and random normal-direction stagger. Horizontal panels are
//!    one-way platforms (pass upward, solid from above); vertical panels are
//!    passable in all directions and only occlude sight.
//!
//! Sunlight only changes face colours (lit / shadow), not passability and not
//! the collision shape. Sun direction is checked every ten game minutes for a
//! future moving sun. Seasons: autumn is yellow; winter renders only the plank
//! edges. Later trees cancel overlapping pieces generated earlier (time order,
//! no global consistency required).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Mesh as BevyMesh, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use ludifex_bevy::{CanopyBoard, CanopyPlatform};
use ludifex_world::VegetationKind;
use std::collections::{BTreeSet, HashMap};

use crate::lowpoly::{FlatMesh, rand_signed, rand_unit};

type CellSet = BTreeSet<(i32, i32)>;

const SNAP: f32 = 0.15;
pub(crate) const CANOPY_PLANK_THICKNESS: f32 = 0.15;
/// 6 feet (1 尺 = 0.30 m): coarse silhouette cube edge.
const CUBE: f32 = 1.80;
/// Approximate human arm length; plank dimensions are 1-2 arm lengths.
const ARM_LENGTH: f32 = 0.60;
const OUTLINE_MARGIN: f32 = 0.022;
const SUN_CHECK_INTERVAL: f32 = 600.0;
const GAP_MIN: f32 = 0.15;
const GAP_MAX: f32 = 1.15;

#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct CanopySun {
    pub direction: Vec3,
}

impl Default for CanopySun {
    fn default() -> Self {
        Self {
            direction: default_sun_direction(),
        }
    }
}

impl CanopySun {
    pub(crate) fn normalized(&self) -> Vec3 {
        self.direction.try_normalize().unwrap_or(Vec3::Y)
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum CanopySeason {
    Spring,
    #[default]
    Summer,
    Autumn,
    Winter,
}

impl CanopySeason {
    pub(crate) fn from_env() -> Self {
        match std::env::var("LUDIFEX_CANOPY_SEASON")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "spring" => Self::Spring,
            "autumn" | "fall" => Self::Autumn,
            "winter" => Self::Winter,
            _ => Self::Summer,
        }
    }

    pub(crate) fn is_winter(self) -> bool {
        matches!(self, Self::Winter)
    }
}

/// Periodic sunlight check bookkeeping (once per ten game minutes).
#[derive(Resource, Debug)]
pub(crate) struct CanopyRuntime {
    applied: Vec3,
    timer: f32,
}

impl Default for CanopyRuntime {
    fn default() -> Self {
        Self {
            applied: CanopySun::default().normalized(),
            timer: 0.0,
        }
    }
}

pub(crate) fn default_sun_rotation() -> Quat {
    Quat::from_euler(EulerRot::XYZ, -0.78, 0.55, 0.0)
}

/// `DirectionalLight` shines along local -Z; towards the sun is +Z.
pub(crate) fn default_sun_direction() -> Vec3 {
    (default_sun_rotation() * Vec3::Z).normalize()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PieceKind {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CanopyPiece {
    pub kind: PieceKind,
    /// Tree-local centre; y is measured from the tree ground.
    pub center: [f32; 3],
    pub half: [f32; 3],
}

impl CanopyPiece {
    fn overlaps_3d(&self, other: &CanopyPiece) -> bool {
        overlap_aabb(self.center, self.half, other.center, other.half)
    }
}

fn overlap_aabb(
    a_center: [f32; 3],
    a_half: [f32; 3],
    b_center: [f32; 3],
    b_half: [f32; 3],
) -> bool {
    let eps = 1e-4;
    (a_center[0] - b_center[0]).abs() < a_half[0] + b_half[0] - eps
        && (a_center[1] - b_center[1]).abs() < a_half[1] + b_half[1] - eps
        && (a_center[2] - b_center[2]).abs() < a_half[2] + b_half[2] - eps
}

/// World-space AABB used to cancel overlapping pieces of later canopies.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WorldPiece {
    pub center: [f32; 3],
    pub half: [f32; 3],
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    cx: f32,
    cz: f32,
    hx: f32,
    hz: f32,
}

impl Rect {
    fn gap(&self, other: &Rect) -> f32 {
        let dx = (self.cx - other.cx).abs() - (self.hx + other.hx);
        let dz = (self.cz - other.cz).abs() - (self.hz + other.hz);
        dx.max(0.0).hypot(dz.max(0.0))
    }

    fn overlaps_trunk(&self, hole: f32) -> bool {
        let dx = self.cx.abs() - self.hx;
        let dz = self.cz.abs() - self.hz;
        dx < hole && dz < hole
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CanopyLayout {
    pub kind: VegetationKind,
    pub pieces: Vec<CanopyPiece>,
    /// Square trunk top height (tree-local): reaches inside the canopy shell.
    pub trunk_top: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct CanopyMeshes {
    pub lit: BevyMesh,
    pub shadow: BevyMesh,
    pub outline: BevyMesh,
    pub edges: BevyMesh,
}

#[derive(Component)]
pub(crate) struct CanopyVisual {
    pub layout: CanopyLayout,
    pub lit_mesh: Handle<BevyMesh>,
    pub shadow_mesh: Handle<BevyMesh>,
    pub outline_child: Entity,
    pub shadow_child: Entity,
    pub lit_child: Entity,
    pub edges_child: Entity,
}

#[derive(Resource, Clone)]
pub(crate) struct CanopyMaterials {
    pub outline: Handle<StandardMaterial>,
    pub edges: Handle<StandardMaterial>,
    pub lit: HashMap<(CanopySeason, VegetationKind), Handle<StandardMaterial>>,
    pub shadow: HashMap<(CanopySeason, VegetationKind), Handle<StandardMaterial>>,
}

pub(crate) fn make_canopy_materials(materials: &mut Assets<StandardMaterial>) -> CanopyMaterials {
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3]| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })
    };
    let outline = materials.add(StandardMaterial {
        base_color: Color::srgb(0.055, 0.045, 0.035),
        unlit: true,
        cull_mode: Some(Face::Front),
        ..default()
    });
    let edges = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.13, 0.10),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let mut lit = HashMap::new();
    let mut shadow = HashMap::new();
    for season in [
        CanopySeason::Spring,
        CanopySeason::Summer,
        CanopySeason::Autumn,
        CanopySeason::Winter,
    ] {
        for kind in [
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
        ] {
            let (lit_color, shadow_color) = palette(season, kind);
            lit.insert((season, kind), mat(materials, lit_color));
            shadow.insert((season, kind), mat(materials, shadow_color));
        }
    }
    CanopyMaterials {
        outline,
        edges,
        lit,
        shadow,
    }
}

pub(crate) fn palette(season: CanopySeason, kind: VegetationKind) -> ([f32; 3], [f32; 3]) {
    match (season, kind) {
        (CanopySeason::Autumn, VegetationKind::Willow) => ([0.86, 0.72, 0.30], [0.42, 0.30, 0.10]),
        (CanopySeason::Autumn, VegetationKind::Broadleaf) => {
            ([0.84, 0.66, 0.20], [0.40, 0.26, 0.08])
        }
        (CanopySeason::Autumn, _) => ([0.62, 0.48, 0.20], [0.28, 0.20, 0.10]),
        (_, VegetationKind::Willow) => ([0.78, 0.80, 0.48], [0.30, 0.38, 0.26]),
        (_, VegetationKind::Broadleaf) => ([0.64, 0.74, 0.42], [0.22, 0.31, 0.21]),
        (_, _) => ([0.42, 0.58, 0.38], [0.13, 0.23, 0.18]),
    }
}

fn snap(value: f32) -> f32 {
    (value / SNAP).round() * SNAP
}

fn pick_step(seed: u64, a: u64, b: u64, base: f32, step: f32, count: usize) -> f32 {
    let index = (rand_unit(seed, a, b) * count as f32).floor() as usize;
    snap(base + step * index.min(count - 1) as f32)
}

fn cardinal(index: usize) -> (f32, f32) {
    match index % 4 {
        0 => (1.0, 0.0),
        1 => (-1.0, 0.0),
        2 => (0.0, 1.0),
        _ => (0.0, -1.0),
    }
}

fn horizontal(rect: Rect, top: f32) -> CanopyPiece {
    CanopyPiece {
        kind: PieceKind::Horizontal,
        center: [rect.cx, top - CANOPY_PLANK_THICKNESS * 0.5, rect.cz],
        half: [rect.hx, CANOPY_PLANK_THICKNESS * 0.5, rect.hz],
    }
}

fn rect_available(pieces: &[CanopyPiece], platform_rects: &[Rect], rect: Rect, hole: f32) -> bool {
    if rect.overlaps_trunk(hole) {
        return false;
    }
    if platform_rects
        .iter()
        .any(|other| rect.gap(other) < GAP_MIN - 1e-3)
    {
        return false;
    }
    let probe = horizontal(rect, 0.0);
    !pieces.iter().any(|piece| piece.overlaps_3d(&probe))
}

pub(crate) fn generate_layout(seed: u64, kind: VegetationKind, scale: f32) -> CanopyLayout {
    if kind == VegetationKind::Willow {
        return generate_sparse(seed, kind, scale);
    }
    generate_voxel_shell(seed, kind, scale)
}

/// Sparse-leaf trees (palm-like): four elongated flat platforms only.
fn generate_sparse(seed: u64, kind: VegetationKind, scale: f32) -> CanopyLayout {
    let base_top = snap((2.25 + 0.15 * (scale - 1.0)).clamp(2.0, 2.6));
    let hole = snap((0.22 * scale.clamp(0.85, 1.25) + 0.15).max(0.30));
    let step_height = base_top / 5.0;
    let trunk_rect = Rect {
        cx: 0.0,
        cz: 0.0,
        hx: hole,
        hz: hole,
    };
    let mut pieces = Vec::new();
    let mut platform_rects: Vec<Rect> = Vec::new();
    for level in 0..4usize {
        let top = snap(step_height * (level + 1) as f32);
        let anchor = platform_rects.last().copied();
        for attempt in 0..240u64 {
            let a = 5000 + level as u64 * 100 + attempt;
            let long_axis_x = rand_unit(seed, a, 1) > 0.5;
            let length = ARM_LENGTH * 2.0;
            let width = ARM_LENGTH;
            let size_x = if long_axis_x { length } else { width };
            let size_z = if long_axis_x { width } else { length };
            let rect = if let Some(anchor) = anchor {
                let (dx, dz) = cardinal(attempt as usize);
                let gap = snap(GAP_MIN + 0.15 * (attempt % 3) as f32);
                let along = if dx != 0.0 { anchor.hx } else { anchor.hz };
                let reach = (if dx != 0.0 { size_x } else { size_z }) * 0.5 + gap;
                let lateral = if attempt < 4 {
                    0.0
                } else {
                    (rand_signed(seed, a, 6) * 0.6 / SNAP).round() * SNAP
                };
                Rect {
                    cx: snap(
                        anchor.cx + dx * (along + reach) + if dx == 0.0 { lateral } else { 0.0 },
                    ),
                    cz: snap(
                        anchor.cz + dz * (along + reach) + if dz == 0.0 { lateral } else { 0.0 },
                    ),
                    hx: size_x * 0.5,
                    hz: size_z * 0.5,
                }
            } else {
                let (dx, dz) = cardinal(attempt as usize);
                let reach = (if dx != 0.0 { size_x } else { size_z }) * 0.5
                    + hole
                    + 0.15
                    + 0.30 * (attempt % 3) as f32;
                let lateral = (rand_signed(seed, a, 6) * 0.5 / SNAP).round() * SNAP;
                Rect {
                    cx: snap(dx * reach + if dx == 0.0 { lateral } else { 0.0 }),
                    cz: snap(dz * reach + if dz == 0.0 { lateral } else { 0.0 }),
                    hx: size_x * 0.5,
                    hz: size_z * 0.5,
                }
            };
            if rect.gap(&trunk_rect) < GAP_MIN - 1e-3 {
                continue;
            }
            if !rect_available(&pieces, &platform_rects, rect, hole) {
                continue;
            }
            let probe = horizontal(rect, top);
            if pieces.iter().any(|piece| probe.overlaps_3d(piece)) {
                continue;
            }
            if let Some(anchor) = anchor {
                let gap = rect.gap(&anchor);
                if !(GAP_MIN - 1e-3..=GAP_MAX).contains(&gap) {
                    continue;
                }
            }
            pieces.push(probe);
            platform_rects.push(rect);
            break;
        }
    }
    let trunk_top = pieces
        .iter()
        .map(|piece| piece.center[1] + piece.half[1])
        .fold(2.0, f32::max)
        + 0.45;
    CanopyLayout {
        kind,
        pieces,
        trunk_top,
    }
}

fn grow_layer(seed: u64, layer: usize, previous: Option<&CellSet>) -> CellSet {
    let mut cells = CellSet::new();
    if let Some(prev) = previous {
        let mut ordered: Vec<(i32, i32)> = prev.iter().copied().collect();
        ordered.sort();
        let start = ordered[(rand_unit(seed, 100 + layer as u64, 1) * ordered.len() as f32)
            .floor()
            .min((ordered.len() - 1) as f32) as usize];
        cells.insert(start);
        let keep_fraction = 0.65 + 0.30 * rand_unit(seed, 100 + layer as u64, 2);
        let keep_target = ((prev.len() as f32 * keep_fraction).ceil() as usize)
            .max(1)
            .min(prev.len());
        let mut frontier = vec![start];
        let mut cursor = 0usize;
        while cells.len() < keep_target && cursor < frontier.len() {
            let (cx, cz) = frontier[cursor];
            cursor += 1;
            let mut neighbors = Vec::new();
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let candidate = (cx + dx, cz + dz);
                    if prev.contains(&candidate) && !cells.contains(&candidate) {
                        neighbors.push(candidate);
                    }
                }
            }
            let mut order = 0usize;
            while cells.len() < keep_target && !neighbors.is_empty() {
                let pick = (rand_unit(
                    seed,
                    200 + layer as u64 * 31 + cursor as u64,
                    7 + order as u64,
                ) * neighbors.len() as f32)
                    .floor() as usize;
                let cell = neighbors.swap_remove(pick.min(neighbors.len() - 1));
                if cells.insert(cell) {
                    frontier.push(cell);
                }
                order += 1;
            }
        }
    } else {
        let (dx, dz) = cardinal((rand_unit(seed, 10, 1) * 4.0).floor() as usize);
        cells.insert((dx as i32, dz as i32));
    }

    let target_size = if let Some(prev) = previous {
        (prev.len() + 2).clamp(3, 9)
    } else {
        (4 + (rand_unit(seed, 20, 1) * 3.0).floor() as usize).clamp(4, 7)
    };
    let max_radius: i32 = 3;
    let mut attempts = 0usize;
    while cells.len() < target_size && attempts < 80 {
        attempts += 1;
        let list: Vec<(i32, i32)> = cells.iter().copied().collect();
        let pick = (rand_unit(seed, 300 + layer as u64 * 37 + attempts as u64, 1)
            * list.len() as f32)
            .floor() as usize;
        let (cx, cz) = list[pick.min(list.len() - 1)];
        let mut candidates = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let candidate = (cx + dx, cz + dz);
                if candidate == (0, 0)
                    || candidate.0.abs() > max_radius
                    || candidate.1.abs() > max_radius
                    || cells.contains(&candidate)
                {
                    continue;
                }
                if let Some(prev) = previous {
                    let near_prev = prev
                        .iter()
                        .any(|p| (p.0 - candidate.0).abs() <= 1 && (p.1 - candidate.1).abs() <= 1);
                    if !near_prev {
                        continue;
                    }
                }
                let touches = cells
                    .iter()
                    .any(|c| (c.0 - candidate.0).abs() <= 1 && (c.1 - candidate.1).abs() <= 1);
                if touches {
                    candidates.push(candidate);
                }
            }
        }
        if candidates.is_empty() {
            continue;
        }
        let pick = (rand_unit(seed, 400 + layer as u64 * 41 + attempts as u64, 2)
            * candidates.len() as f32)
            .floor() as usize;
        cells.insert(candidates[pick.min(candidates.len() - 1)]);
    }
    cells
}

fn voxel_layers(seed: u64, kind: VegetationKind) -> Vec<CellSet> {
    let (min_layers, max_layers) = match kind {
        VegetationKind::Conifer => (3usize, 5usize),
        _ => (2usize, 4usize),
    };
    let span = max_layers - min_layers + 1;
    let layer_count = min_layers + (rand_unit(seed, 1, 1) * span as f32).floor() as usize;
    let mut layers = Vec::with_capacity(layer_count);
    let mut previous: Option<CellSet> = None;
    for layer in 0..layer_count {
        let cells = grow_layer(seed, layer, previous.as_ref());
        previous = Some(cells.clone());
        layers.push(cells);
    }
    layers
}

fn generate_voxel_shell(seed: u64, kind: VegetationKind, scale: f32) -> CanopyLayout {
    let layers = voxel_layers(seed, kind);
    let base_y = snap((2.10 + 0.15 * (scale - 1.0)).clamp(1.80, 2.40));
    let mut pieces: Vec<CanopyPiece> = Vec::new();
    let normals = [
        (Vec3::X, 0usize),
        (Vec3::NEG_X, 1),
        (Vec3::Y, 2),
        (Vec3::NEG_Y, 3),
        (Vec3::Z, 4),
        (Vec3::NEG_Z, 5),
    ];
    for (layer_index, cells) in layers.iter().enumerate() {
        let center_y = base_y + layer_index as f32 * CUBE;
        for &(ix, iz) in cells {
            let center = Vec3::new(ix as f32 * CUBE, center_y, iz as f32 * CUBE);
            for (normal, normal_id) in normals {
                let neighbor_present = match normal_id {
                    0 => cells.contains(&(ix + 1, iz)),
                    1 => cells.contains(&(ix - 1, iz)),
                    2 => layers
                        .get(layer_index + 1)
                        .is_some_and(|next| next.contains(&(ix, iz))),
                    3 => layer_index > 0 && layers[layer_index - 1].contains(&(ix, iz)),
                    4 => cells.contains(&(ix, iz + 1)),
                    _ => cells.contains(&(ix, iz - 1)),
                };
                if neighbor_present {
                    continue;
                }
                let face_center = center + normal * (CUBE * 0.5);
                let (u, v) = if normal_id == 2 || normal_id == 3 {
                    (Vec3::X, Vec3::Z)
                } else if normal_id == 0 || normal_id == 1 {
                    (Vec3::Z, Vec3::Y)
                } else {
                    (Vec3::X, Vec3::Y)
                };
                let grid_seed = 500u64
                    .wrapping_add(layer_index as u64)
                    .wrapping_add((ix as u64).wrapping_mul(17))
                    .wrapping_add((iz as u64).wrapping_mul(31))
                    .wrapping_add(normal_id as u64 * 7);
                let grid = if rand_unit(seed, grid_seed, 1) > 0.5 {
                    2usize
                } else {
                    3usize
                };
                let panel_size = CUBE / grid as f32;
                let keep_probability = 0.74;
                let face_key = 600u64
                    .wrapping_add(layer_index as u64 * 1009)
                    .wrapping_add((ix as u64).wrapping_mul(31))
                    .wrapping_add((iz as u64).wrapping_mul(131))
                    .wrapping_add(normal_id as u64 * 7);
                let mut kept = Vec::new();
                for pu in 0..grid {
                    for pv in 0..grid {
                        let b = (pu * grid + pv) as u64 + 1;
                        if rand_unit(seed, face_key, b) < keep_probability {
                            kept.push((pu, pv));
                        }
                    }
                }
                if kept.is_empty() {
                    let pick =
                        (rand_unit(seed, face_key, 99) * (grid * grid) as f32).floor() as usize;
                    kept.push((pick / grid, pick % grid));
                }
                for (pu, pv) in kept {
                    let u_offset = (pu as f32 + 0.5 - grid as f32 * 0.5) * panel_size;
                    let v_offset = (pv as f32 + 0.5 - grid as f32 * 0.5) * panel_size;
                    let stagger = pick_step(
                        seed,
                        face_key,
                        1000 + (pu * grid + pv) as u64,
                        -0.30,
                        0.15,
                        5,
                    );
                    let panel_center = face_center + u * u_offset + v * v_offset + normal * stagger;
                    let panel_half_uv = panel_size * 0.42;
                    let piece = if normal_id == 2 || normal_id == 3 {
                        CanopyPiece {
                            kind: PieceKind::Horizontal,
                            center: [snap(panel_center.x), panel_center.y, snap(panel_center.z)],
                            half: [panel_half_uv, CANOPY_PLANK_THICKNESS * 0.5, panel_half_uv],
                        }
                    } else if normal_id == 0 || normal_id == 1 {
                        CanopyPiece {
                            kind: PieceKind::Vertical,
                            center: [panel_center.x, panel_center.y, snap(panel_center.z)],
                            half: [CANOPY_PLANK_THICKNESS * 0.5, panel_half_uv, panel_half_uv],
                        }
                    } else {
                        CanopyPiece {
                            kind: PieceKind::Vertical,
                            center: [snap(panel_center.x), panel_center.y, panel_center.z],
                            half: [panel_half_uv, panel_half_uv, CANOPY_PLANK_THICKNESS * 0.5],
                        }
                    };
                    if pieces.iter().any(|other| piece.overlaps_3d(other)) {
                        continue;
                    }
                    pieces.push(piece);
                }
            }
        }
    }
    let trunk_top = base_y + (layers.len() as f32 - 0.75) * CUBE;
    CanopyLayout {
        kind,
        pieces,
        trunk_top,
    }
}

/// Spatial hash of accepted pieces so later canopies only test nearby cells.
#[derive(Debug, Default)]
pub(crate) struct OverlapIndex {
    cells: HashMap<(i32, i32), Vec<WorldPiece>>,
}

const OVERLAP_CELL: f32 = 2.0;

impl OverlapIndex {
    /// Later canopy loses pieces overlapping any earlier canopy (time order;
    /// no global consistency needed). Accepted pieces are indexed in place.
    pub(crate) fn carve_overlaps(&mut self, layout: &mut CanopyLayout, origin: Vec3) {
        let mut kept = Vec::with_capacity(layout.pieces.len());
        for piece in layout.pieces.drain(..) {
            let world = WorldPiece {
                center: [
                    piece.center[0] + origin.x,
                    piece.center[1] + origin.y,
                    piece.center[2] + origin.z,
                ],
                half: piece.half,
            };
            let x0 = ((world.center[0] - world.half[0]) / OVERLAP_CELL).floor() as i32;
            let x1 = ((world.center[0] + world.half[0]) / OVERLAP_CELL).floor() as i32;
            let z0 = ((world.center[2] - world.half[2]) / OVERLAP_CELL).floor() as i32;
            let z1 = ((world.center[2] + world.half[2]) / OVERLAP_CELL).floor() as i32;
            let mut collides = false;
            'probe: for cx in x0..=x1 {
                for cz in z0..=z1 {
                    if let Some(list) = self.cells.get(&(cx, cz)) {
                        for other in list {
                            if overlap_aabb(world.center, world.half, other.center, other.half) {
                                collides = true;
                                break 'probe;
                            }
                        }
                    }
                }
            }
            if collides {
                continue;
            }
            for cx in x0..=x1 {
                for cz in z0..=z1 {
                    self.cells.entry((cx, cz)).or_default().push(world);
                }
            }
            kept.push(piece);
        }
        layout.pieces = kept;
    }
}

impl CanopyLayout {
    pub(crate) fn build_meshes(&self, sun: Vec3) -> CanopyMeshes {
        let sun = sun.try_normalize().unwrap_or(Vec3::Y);
        let mut lit = FlatMesh::default();
        let mut shadow = FlatMesh::default();
        let mut outline = FlatMesh::default();
        let mut edge_lines: Vec<[f32; 3]> = Vec::new();
        for piece in &self.pieces {
            let center = Vec3::from_array(piece.center);
            let half = Vec3::from_array(piece.half);
            push_box_faces(&mut lit, &mut shadow, center, half, sun);
            push_box_faces(
                &mut FlatMesh::default(),
                &mut outline,
                center,
                half + Vec3::splat(OUTLINE_MARGIN),
                Vec3::ZERO,
            );
            push_box_edge_lines(&mut edge_lines, center, half);
        }
        CanopyMeshes {
            lit: lit.into_bevy(),
            shadow: shadow.into_bevy(),
            outline: outline.into_bevy(),
            edges: edge_lines_mesh(&edge_lines),
        }
    }

    pub(crate) fn platforms(&self, origin: Vec3) -> Vec<CanopyPlatform> {
        self.pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Horizontal)
            .map(|piece| CanopyPlatform {
                center: [origin.x + piece.center[0], origin.z + piece.center[2]],
                half: [piece.half[0], piece.half[2]],
                top: origin.y + piece.center[1] + piece.half[1],
                thickness: piece.half[1] * 2.0,
            })
            .collect()
    }

    /// Vertical panels only occlude sight; list kept for future line-of-sight
    /// queries, not for movement collision.
    pub(crate) fn boards(&self, origin: Vec3) -> Vec<CanopyBoard> {
        self.pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Vertical)
            .map(|piece| {
                let thin_axis_x = piece.half[0] < piece.half[2];
                CanopyBoard {
                    center: [origin.x + piece.center[0], origin.z + piece.center[2]],
                    half_length: if thin_axis_x {
                        piece.half[2]
                    } else {
                        piece.half[0]
                    },
                    half_thickness: if thin_axis_x {
                        piece.half[0]
                    } else {
                        piece.half[2]
                    },
                    normal: if thin_axis_x { [1.0, 0.0] } else { [0.0, 1.0] },
                    bottom: origin.y + piece.center[1] - piece.half[1],
                    top: origin.y + piece.center[1] + piece.half[1],
                }
            })
            .collect()
    }
}

fn push_box_faces(lit: &mut FlatMesh, shadow: &mut FlatMesh, center: Vec3, half: Vec3, sun: Vec3) {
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
        let target = if sun != Vec3::ZERO && normal.dot(sun) > 0.0 {
            &mut *lit
        } else {
            &mut *shadow
        };
        target.triangle(a, b, c, normal);
        target.triangle(a, c, d, normal);
    }
}

/// Twelve thin line pairs along a box's edges, used for leafless winter trees.
fn push_box_edge_lines(lines: &mut Vec<[f32; 3]>, center: Vec3, half: Vec3) {
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;
    for (y, z) in [(y0, z0), (y0, z1), (y1, z0), (y1, z1)] {
        lines.push([x0, y, z]);
        lines.push([x1, y, z]);
    }
    for (x, z) in [(x0, z0), (x0, z1), (x1, z0), (x1, z1)] {
        lines.push([x, y0, z]);
        lines.push([x, y1, z]);
    }
    for (x, y) in [(x0, y0), (x0, y1), (x1, y0), (x1, y1)] {
        lines.push([x, y, z0]);
        lines.push([x, y, z1]);
    }
}

fn edge_lines_mesh(lines: &[[f32; 3]]) -> BevyMesh {
    let mut mesh = BevyMesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default());
    if !lines.is_empty() {
        let count = lines.len();
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_POSITION,
            VertexAttributeValues::Float32x3(lines.to_vec()),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_NORMAL,
            VertexAttributeValues::Float32x3(vec![[0.0, 1.0, 0.0]; count]),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_UV_0,
            VertexAttributeValues::Float32x2(vec![[0.0, 0.0]; count]),
        );
    }
    mesh
}

pub(crate) struct LudifexCanopyPlugin;

impl Plugin for LudifexCanopyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CanopySun>()
            .init_resource::<CanopyRuntime>()
            .insert_resource(CanopySeason::from_env())
            .add_systems(Update, (check_canopy_sunlight, apply_canopy_season));
    }
}

/// Square timber trunk prism reaching from the ground into the canopy.
pub(crate) fn square_trunk_mesh(width: f32, height: f32) -> BevyMesh {
    let mut mesh = FlatMesh::default();
    let mut unused = FlatMesh::default();
    push_box_faces(
        &mut unused,
        &mut mesh,
        Vec3::new(0.0, height * 0.5, 0.0),
        Vec3::new(width * 0.5, height * 0.5, width * 0.5),
        Vec3::ZERO,
    );
    mesh.into_bevy()
}

pub(crate) fn spawn_canopy(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &CanopyMaterials,
    layout: CanopyLayout,
    origin: Vec3,
    season: CanopySeason,
) -> Entity {
    let sun = CanopySun::default().normalized();
    let built = layout.build_meshes(sun);
    let lit_mesh = meshes.add(built.lit);
    let shadow_mesh = meshes.add(built.shadow);
    let outline_mesh = meshes.add(built.outline);
    let edges_mesh = meshes.add(built.edges);
    let lit_material = materials
        .lit
        .get(&(season, layout.kind))
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    let shadow_material = materials
        .shadow
        .get(&(season, layout.kind))
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    let winter = season.is_winter();
    let hide_surface = if winter {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let show_edges = if winter {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let root = commands
        .spawn((Transform::from_translation(origin), Visibility::Inherited))
        .id();
    let outline_child = commands
        .spawn((
            Mesh3d(outline_mesh),
            MeshMaterial3d(materials.outline.clone()),
            hide_surface,
        ))
        .id();
    let shadow_child = commands
        .spawn((
            Mesh3d(shadow_mesh.clone()),
            MeshMaterial3d(shadow_material),
            hide_surface,
        ))
        .id();
    let lit_child = commands
        .spawn((
            Mesh3d(lit_mesh.clone()),
            MeshMaterial3d(lit_material),
            hide_surface,
        ))
        .id();
    let edges_child = commands
        .spawn((
            Mesh3d(edges_mesh),
            MeshMaterial3d(materials.edges.clone()),
            show_edges,
        ))
        .id();
    commands
        .entity(root)
        .add_children(&[outline_child, shadow_child, lit_child, edges_child]);
    commands.entity(root).insert(CanopyVisual {
        layout,
        lit_mesh,
        shadow_mesh,
        outline_child,
        shadow_child,
        lit_child,
        edges_child,
    });
    root
}

fn apply_canopy_season(
    season: Res<CanopySeason>,
    materials: Option<Res<CanopyMaterials>>,
    visuals: Query<&CanopyVisual>,
    mut nodes: Query<(&mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !season.is_changed() {
        return;
    }
    let Some(materials) = materials else {
        return;
    };
    let winter = season.is_winter();
    let surface_visibility = if winter {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let edges_visibility = if winter {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for visual in &visuals {
        if let Ok((mut visibility, _)) = nodes.get_mut(visual.edges_child) {
            *visibility = edges_visibility;
        }
        for child in [visual.outline_child, visual.shadow_child, visual.lit_child] {
            if let Ok((mut visibility, _)) = nodes.get_mut(child) {
                *visibility = surface_visibility;
            }
        }
        if !winter {
            if let Some(material) = materials.lit.get(&(*season, visual.layout.kind))
                && let Ok((_, mut mesh_material)) = nodes.get_mut(visual.lit_child)
            {
                mesh_material.0 = material.clone();
            }
            if let Some(material) = materials.shadow.get(&(*season, visual.layout.kind))
                && let Ok((_, mut mesh_material)) = nodes.get_mut(visual.shadow_child)
            {
                mesh_material.0 = material.clone();
            }
        }
    }
}

fn check_canopy_sunlight(
    time: Res<Time>,
    sun: Res<CanopySun>,
    mut runtime: ResMut<CanopyRuntime>,
    visuals: Query<&CanopyVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
) {
    runtime.timer += time.delta_secs();
    if runtime.timer < SUN_CHECK_INTERVAL {
        return;
    }
    runtime.timer = 0.0;
    let direction = sun.normalized();
    if (direction - runtime.applied).length_squared() < 1e-8 {
        return;
    }
    runtime.applied = direction;
    for visual in &visuals {
        let built = visual.layout.build_meshes(direction);
        if let Some(mut mesh) = meshes.get_mut(&visual.lit_mesh) {
            *mesh = built.lit;
        }
        if let Some(mut mesh) = meshes.get_mut(&visual.shadow_mesh) {
            *mesh = built.shadow;
        }
    }
}

pub(crate) fn seed_for(tree_position: [f32; 3], seed: u64) -> u64 {
    let x = tree_position[0].to_bits() as u64;
    let z = tree_position[2].to_bits() as u64;
    seed ^ x.rotate_left(17) ^ z.rotate_left(41)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voxel_layers_are_connected_and_stacked() {
        for kind in [VegetationKind::Broadleaf, VegetationKind::Conifer] {
            for seed in [1u64, 7, 42, 2026] {
                let layers = voxel_layers(seed, kind);
                assert!(!layers.is_empty());
                if kind == VegetationKind::Conifer {
                    assert!((3..=5).contains(&layers.len()));
                } else {
                    assert!((2..=4).contains(&layers.len()));
                }
                for (index, cells) in layers.iter().enumerate() {
                    assert!(!cells.is_empty());
                    assert!(!cells.contains(&(0, 0)));
                    // 8-neighbour connectivity within a layer.
                    let mut stack: Vec<(i32, i32)> = vec![*cells.iter().next().unwrap()];
                    let mut seen = BTreeSet::new();
                    seen.insert(stack[0]);
                    while let Some((cx, cz)) = stack.pop() {
                        for dx in -1..=1 {
                            for dz in -1..=1 {
                                let next = (cx + dx, cz + dz);
                                if (dx != 0 || dz != 0)
                                    && cells.contains(&next)
                                    && seen.insert(next)
                                {
                                    stack.push(next);
                                }
                            }
                        }
                    }
                    assert_eq!(seen.len(), cells.len(), "layer {index} disconnected");
                    if index > 0 {
                        assert!(
                            layers[index - 1].iter().any(|cell| cells.contains(cell)),
                            "layers {index} and {} do not connect",
                            index - 1
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn shell_panels_are_axis_aligned_valid_and_do_not_overlap() {
        for kind in [VegetationKind::Broadleaf, VegetationKind::Conifer] {
            let layout = generate_layout(19, kind, 1.0);
            assert!(layout.pieces.len() > 20);
            for (i, a) in layout.pieces.iter().enumerate() {
                for b in layout.pieces.iter().skip(i + 1) {
                    assert!(!a.overlaps_3d(b), "overlap {a:?} {b:?}");
                }
                match a.kind {
                    PieceKind::Horizontal => {
                        assert!((a.half[1] * 2.0 - CANOPY_PLANK_THICKNESS).abs() < 1e-4);
                    }
                    PieceKind::Vertical => {
                        assert!(
                            (a.half[0].min(a.half[2]) * 2.0 - CANOPY_PLANK_THICKNESS).abs() < 1e-4
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn sparse_tree_uses_four_elongated_flat_platforms() {
        let layout = generate_layout(11, VegetationKind::Willow, 1.0);
        assert_eq!(layout.pieces.len(), 4);
        for piece in &layout.pieces {
            assert_eq!(piece.kind, PieceKind::Horizontal);
            let long = piece.half[0].max(piece.half[2]) * 2.0;
            let short = piece.half[0].min(piece.half[2]) * 2.0;
            assert!((long - 1.2).abs() < 1e-3, "length {long}");
            assert!((short - 0.6).abs() < 1e-3, "width {short}");
        }
    }

    #[test]
    fn later_canopy_cancels_overlapping_pieces() {
        let mut index = OverlapIndex::default();
        let mut first = generate_layout(3, VegetationKind::Broadleaf, 1.0);
        index.carve_overlaps(&mut first, Vec3::ZERO);
        let first_count = first.pieces.len();
        assert!(first_count > 0);
        let mut second = generate_layout(3, VegetationKind::Broadleaf, 1.0);
        let second_before = second.pieces.len();
        index.carve_overlaps(&mut second, Vec3::ZERO);
        assert!(
            second.pieces.len() < second_before,
            "overlapping second canopy should lose pieces"
        );
        assert!(second.pieces.is_empty());
        // Unrelated earlier canopy is not modified.
        assert_eq!(first.pieces.len(), first_count);
    }

    #[test]
    fn sunlight_only_classifies_face_colours_and_edges_exist() {
        let layout = generate_layout(5, VegetationKind::Broadleaf, 1.0);
        let sun = default_sun_direction();
        let a = layout.build_meshes(sun);
        let b = layout.build_meshes(-sun);
        assert!(a.lit.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(a.shadow.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(a.edges.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(b.lit.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(a.outline.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        let platforms = layout.platforms(Vec3::ZERO);
        assert!(!platforms.is_empty());
        let boards = layout.boards(Vec3::ZERO);
        assert!(!boards.is_empty());
    }

    #[test]
    fn autumn_is_yellow_and_winter_is_edge_only() {
        let (lit, shadow) = palette(CanopySeason::Autumn, VegetationKind::Broadleaf);
        assert!(lit[0] > lit[2] && lit[0] > 0.7 && shadow[0] > shadow[2]);
        assert!(CanopySeason::Winter.is_winter());
        assert!(!CanopySeason::Autumn.is_winter());
    }
}
