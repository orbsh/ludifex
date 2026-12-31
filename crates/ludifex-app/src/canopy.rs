//! Tree canopy as interactive plank platforms.
//!
//! Every broadleaf/willow/conifer tree gets a deterministic 90-degree-grid
//! layout: a base ring around the trunk, a descending staircase of satellite
//! platforms from the ground up to the ring, upward platforms, and sparse
//! vertical baffles on top. All planks are axis-aligned boxes with the fixed
//! plank thickness (half a foot / 半尺 = 0.15 m).
//!
//! Sun-side rule: lit faces are solid, backlit faces are passable. Horizontal
//! planks are one-way platforms (solid top, passable underside); vertical
//! boards are one-way walls (solid lit side, passable backlit side). The sun
//! direction is read through the `Sun` resource and re-checked every ten
//! minutes of game time, not every frame.

use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use ludifex_bevy::{CanopyBoard, CanopyPlatform, LudifexObstacles};
use ludifex_world::VegetationKind;

use crate::lowpoly::{FlatMesh, rand_signed, rand_unit};

const SNAP: f32 = 0.15;
pub(crate) const CANOPY_PLANK_THICKNESS: f32 = 0.15;
const OUTLINE_MARGIN: f32 = 0.022;
/// Approximate human arm length used for plank proportions: 1-2 arm lengths.
const ARM_LENGTH: f32 = 0.60;
const GAP_MIN: f32 = 0.15;
const GAP_MAX: f32 = 1.15;
const STEP_MAX: f32 = 0.62;
const SUN_CHECK_INTERVAL: f32 = 600.0;

/// Sun direction shared by canopy generation, one-way collision and future
/// sun movement. Points from the world towards the sun.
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

/// `DirectionalLight` shines along its local -Z, so towards the sun is +Z.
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
    /// Centre in tree-local coordinates; y is measured from the tree ground.
    pub center: [f32; 3],
    pub half: [f32; 3],
}

impl CanopyPiece {
    fn top(&self) -> f32 {
        self.center[1] + self.half[1]
    }

    fn rect(&self) -> Rect {
        Rect {
            cx: self.center[0],
            cz: self.center[2],
            hx: self.half[0],
            hz: self.half[2],
        }
    }

    fn overlaps_3d(&self, other: &CanopyPiece) -> bool {
        let eps = 1e-4;
        (self.center[0] - other.center[0]).abs() < self.half[0] + other.half[0] - eps
            && (self.center[1] - other.center[1]).abs() < self.half[1] + other.half[1] - eps
            && (self.center[2] - other.center[2]).abs() < self.half[2] + other.half[2] - eps
    }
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
}

#[derive(Debug, Clone)]
pub(crate) struct CanopyMeshes {
    pub lit: BevyMesh,
    pub shadow: BevyMesh,
    pub outline: BevyMesh,
}

#[derive(Component)]
pub(crate) struct CanopyVisual {
    pub layout: CanopyLayout,
    pub origin: Vec3,
    pub lit_mesh: Handle<BevyMesh>,
    pub shadow_mesh: Handle<BevyMesh>,
}

#[derive(Resource)]
pub(crate) struct CanopyMaterials {
    pub outline: Handle<StandardMaterial>,
    pub lit: std::collections::HashMap<VegetationKind, Handle<StandardMaterial>>,
    pub shadow: std::collections::HashMap<VegetationKind, Handle<StandardMaterial>>,
}

#[derive(Clone, Copy)]
struct Profile {
    base_height: f32,
    trunk_radius: f32,
    layers: usize,
    max_radius: f32,
    /// Sparse-leaf trees (palm-like) use a few elongated flat platforms only.
    sparse: bool,
}

fn profile(kind: VegetationKind) -> Profile {
    match kind {
        VegetationKind::Willow => Profile {
            base_height: 2.25,
            trunk_radius: 0.22,
            layers: 0,
            max_radius: 2.4,
            sparse: true,
        },
        VegetationKind::Broadleaf => Profile {
            base_height: 2.35,
            trunk_radius: 0.26,
            layers: 3,
            max_radius: 2.7,
            sparse: false,
        },
        VegetationKind::Conifer => Profile {
            base_height: 2.10,
            trunk_radius: 0.20,
            layers: 3,
            max_radius: 2.25,
            sparse: false,
        },
        _ => Profile {
            base_height: 2.30,
            trunk_radius: 0.24,
            layers: 2,
            max_radius: 2.5,
            sparse: false,
        },
    }
}

fn snap(value: f32) -> f32 {
    (value / SNAP).round() * SNAP
}

fn snap_up(value: f32) -> f32 {
    (value / SNAP).ceil() * SNAP
}

fn pick_step(seed: u64, a: u64, b: u64, base: f32, step: f32, count: usize) -> f32 {
    let index = (rand_unit(seed, a, b) * count as f32).floor() as usize;
    snap(base + step * index.min(count - 1) as f32)
}

fn arm_plate_dim(seed: u64, a: u64, b: u64) -> f32 {
    pick_step(seed, a, b, ARM_LENGTH, 0.30, 3)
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

fn board_piece(
    center_x: f32,
    center_z: f32,
    bottom: f32,
    height: f32,
    long_axis_x: bool,
    length: f32,
) -> CanopyPiece {
    let thin = CANOPY_PLANK_THICKNESS * 0.5;
    let half = if long_axis_x {
        [length * 0.5, height * 0.5, thin]
    } else {
        [thin, height * 0.5, length * 0.5]
    };
    CanopyPiece {
        kind: PieceKind::Vertical,
        center: [center_x, bottom + height * 0.5, center_z],
        half,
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
    let probe = CanopyPiece {
        kind: PieceKind::Horizontal,
        center: [rect.cx, 0.0, rect.cz],
        half: [rect.hx, CANOPY_PLANK_THICKNESS * 0.5, rect.hz],
    };
    !pieces.iter().any(|piece| piece.overlaps_3d(&probe))
}

fn reachable_from(lower: &[(Rect, f32)], candidate_top: f32, candidate: Rect) -> bool {
    lower.iter().any(|(rect, top)| {
        let dy = candidate_top - *top;
        if dy > STEP_MAX + 1e-3 || dy < -STEP_MAX - 1e-3 {
            return false;
        }
        let gap = candidate.gap(rect);
        (GAP_MIN - 1e-3..=GAP_MAX).contains(&gap)
    })
}

pub(crate) fn generate_layout(seed: u64, kind: VegetationKind, scale: f32) -> CanopyLayout {
    let profile = profile(kind);
    let footprint_scale = scale.clamp(0.85, 1.25);
    let base_top = snap((profile.base_height + 0.15 * (scale - 1.0)).clamp(2.0, 2.6));
    let hole = snap_up(profile.trunk_radius * footprint_scale + 0.15).max(0.30);
    let base_seed = seed ^ (kind as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);

    let mut pieces = Vec::new();
    let mut platform_indices = Vec::new();
    let mut platform_rects: Vec<Rect> = Vec::new();
    let mut lower: Vec<(Rect, f32)> = Vec::new();

    if profile.sparse {
        // Palm-like sparse-leaf trees: only a few elongated flat platforms,
        // no dense base ring and no floating vertical baffles.
        let step_count = 4usize;
        let step_height = base_top / (step_count as f32 + 1.0);
        let trunk_rect = Rect {
            cx: 0.0,
            cz: 0.0,
            hx: hole,
            hz: hole,
        };
        for level in 0..step_count {
            let top = snap(step_height * (level + 1) as f32);
            let anchor = platform_rects.last().copied();
            let mut placed = false;
            for attempt in 0..240u64 {
                let a = 5000 + level as u64 * 100 + attempt;
                let long_axis_x = rand_unit(base_seed, a, 1) > 0.5;
                let length = ARM_LENGTH * 2.0;
                let width = ARM_LENGTH;
                let size_x = if long_axis_x { length } else { width };
                let size_z = if long_axis_x { width } else { length };
                let rect = if let Some(anchor) = anchor {
                    let dir = attempt % 4;
                    let (dx, dz) = match dir {
                        0 => (1.0, 0.0),
                        1 => (-1.0, 0.0),
                        2 => (0.0, 1.0),
                        _ => (0.0, -1.0),
                    };
                    let gap = snap(GAP_MIN + 0.15 * (attempt % 3) as f32);
                    let along = if dx != 0.0 { anchor.hx } else { anchor.hz };
                    let reach = (if dx != 0.0 { size_x } else { size_z }) * 0.5 + gap;
                    let lateral = if attempt < 4 {
                        0.0
                    } else {
                        (rand_signed(base_seed, a, 6) * 0.6 / SNAP).round() * SNAP
                    };
                    let cx = snap(
                        anchor.cx + dx * (along + reach) + if dx == 0.0 { lateral } else { 0.0 },
                    );
                    let cz = snap(
                        anchor.cz + dz * (along + reach) + if dz == 0.0 { lateral } else { 0.0 },
                    );
                    Rect {
                        cx,
                        cz,
                        hx: size_x * 0.5,
                        hz: size_z * 0.5,
                    }
                } else {
                    let dir = attempt % 4;
                    let (dx, dz) = match dir {
                        0 => (1.0, 0.0),
                        1 => (-1.0, 0.0),
                        2 => (0.0, 1.0),
                        _ => (0.0, -1.0),
                    };
                    let reach = (if dx != 0.0 { size_x } else { size_z }) * 0.5
                        + hole
                        + 0.15
                        + 0.30 * (attempt % 3) as f32;
                    let lateral = (rand_signed(base_seed, a, 6) * 0.5 / SNAP).round() * SNAP;
                    let cx = snap(dx * reach + if dx == 0.0 { lateral } else { 0.0 });
                    let cz = snap(dz * reach + if dz == 0.0 { lateral } else { 0.0 });
                    Rect {
                        cx,
                        cz,
                        hx: size_x * 0.5,
                        hz: size_z * 0.5,
                    }
                };
                if rect.gap(&trunk_rect) < GAP_MIN - 1e-3 {
                    continue;
                }
                let probe = horizontal(rect, top);
                if !rect_available(&pieces, &platform_rects, rect, hole) {
                    continue;
                }
                if pieces.iter().any(|other| probe.overlaps_3d(other)) {
                    continue;
                }
                if level > 0 {
                    let previous = anchor.unwrap();
                    let gap = rect.gap(&previous);
                    if !(GAP_MIN - 1e-3..=GAP_MAX).contains(&gap) {
                        continue;
                    }
                }
                pieces.push(probe);
                platform_indices.push(pieces.len() - 1);
                platform_rects.push(rect);
                lower.push((rect, top));
                placed = true;
                break;
            }
            let _ = placed;
        }
        let _ = (&platform_indices, &lower);
        return CanopyLayout { kind, pieces };
    }

    // Base cluster: not a complete ring. One larger trunk-connector plank
    // plus a few fragmented pieces around the trunk, leaving open holes.
    let trunk_rect = Rect {
        cx: 0.0,
        cz: 0.0,
        hx: hole,
        hz: hole,
    };
    let connector_side = (rand_unit(base_seed, 10, 1) * 4.0).floor() as usize;
    let (cdx, cdz) = cardinal(connector_side);
    let connector_half = ARM_LENGTH;
    let connector_rect = Rect {
        cx: snap(cdx * (hole + connector_half)),
        cz: snap(cdz * (hole + connector_half)),
        hx: connector_half,
        hz: connector_half,
    };
    if connector_rect.gap(&trunk_rect) >= -1e-3 && !connector_rect.overlaps_trunk(hole) {
        pieces.push(horizontal(connector_rect, base_top));
        platform_indices.push(pieces.len() - 1);
        platform_rects.push(connector_rect);
        lower.push((connector_rect, base_top));
    }
    for fragment in 0..3usize {
        for attempt in 0..80u64 {
            let a = 100 + fragment as u64 * 50 + attempt;
            let side = (connector_side + 1 + fragment + attempt as usize) % 4;
            let (dx, dz) = cardinal(side);
            let size_x = arm_plate_dim(base_seed, a, 1);
            let size_z = arm_plate_dim(base_seed, a, 2);
            let gap_from_trunk = GAP_MIN + 0.15 * ((attempt % 3) as f32);
            let along = if dx != 0.0 { size_x } else { size_z };
            let lateral = if attempt < 4 {
                0.0
            } else {
                (rand_signed(base_seed, a, 3) * 0.45 / SNAP).round() * SNAP
            };
            let cx = snap(
                dx * (hole + along * 0.5 + gap_from_trunk) + if dx == 0.0 { lateral } else { 0.0 },
            );
            let cz = snap(
                dz * (hole + along * 0.5 + gap_from_trunk) + if dz == 0.0 { lateral } else { 0.0 },
            );
            let rect = Rect {
                cx,
                cz,
                hx: size_x * 0.5,
                hz: size_z * 0.5,
            };
            if rect.overlaps_trunk(hole) || rect.gap(&trunk_rect) < GAP_MIN - 1e-3 {
                continue;
            }
            if !rect_available(&pieces, &platform_rects, rect, hole) {
                continue;
            }
            let nearest = platform_rects
                .iter()
                .map(|other| rect.gap(other))
                .fold(f32::INFINITY, f32::min);
            if !(GAP_MIN - 1e-3..=GAP_MAX).contains(&nearest) {
                continue;
            }
            pieces.push(horizontal(rect, base_top));
            platform_indices.push(pieces.len() - 1);
            platform_rects.push(rect);
            lower.push((rect, base_top));
            break;
        }
    }

    // Descending staircase from the base ring down to the ground. It is
    // built top-down, each lower step placed next to the previous higher one,
    // so the whole path is guaranteed jumpable: base -> step N -> ... -> ground.
    let step_count = 4usize;
    let step_height = base_top / (step_count as f32 + 1.0);
    let base_rects_for_stairs: Vec<Rect> = platform_rects.clone();
    let mut staircase: Vec<(Rect, f32)> = Vec::new();
    for step in (1..=step_count).rev() {
        let top = snap(step_height * step as f32);
        let anchor = if step == step_count {
            // Top step attaches to the base ring.
            if base_rects_for_stairs.is_empty() {
                None
            } else {
                let pick = (rand_unit(base_seed, 900 + step as u64, 1)
                    * base_rects_for_stairs.len() as f32)
                    .floor() as usize;
                base_rects_for_stairs
                    .get(pick.min(base_rects_for_stairs.len() - 1))
                    .copied()
            }
        } else {
            staircase.last().map(|entry: &(Rect, f32)| entry.0)
        };
        let Some(anchor) = anchor else {
            continue;
        };
        let mut placed = None;
        for attempt in 0..240u64 {
            let a = step as u64 * 100 + attempt;
            let size_x = pick_step(base_seed, a, 2, 0.90, 0.30, 2);
            let size_z = pick_step(base_seed, a, 3, 0.90, 0.30, 2);
            let dir = attempt % 4;
            let (dx, dz) = match dir {
                0 => (1.0, 0.0),
                1 => (-1.0, 0.0),
                2 => (0.0, 1.0),
                _ => (0.0, -1.0),
            };
            let lateral = if attempt < 4 {
                0.0
            } else {
                (rand_signed(base_seed, a, 6) * 0.6 / SNAP).round() * SNAP
            };
            let gap = if attempt < 12 {
                GAP_MIN
            } else {
                snap(GAP_MIN + 0.15 * (attempt % 3) as f32)
            };
            let along = if dx != 0.0 { anchor.hx } else { anchor.hz };
            let reach = (if dx != 0.0 { size_x } else { size_z }) * 0.5 + gap;
            let cx = snap(anchor.cx + dx * (along + reach));
            let cz = snap(anchor.cz + dz * (along + reach));
            let cx = snap(cx + if dx == 0.0 { lateral } else { 0.0 });
            let cz = snap(cz + if dz == 0.0 { lateral } else { 0.0 });
            let rect = Rect {
                cx,
                cz,
                hx: size_x * 0.5,
                hz: size_z * 0.5,
            };
            if !rect_available(&pieces, &platform_rects, rect, hole) {
                continue;
            }
            let gap_to_anchor = rect.gap(&anchor);
            if !(GAP_MIN - 1e-3..=GAP_MAX).contains(&gap_to_anchor) {
                continue;
            }
            if step == 1 && top > 0.68 {
                continue;
            }
            placed = Some(rect);
            break;
        }
        let Some(rect) = placed else {
            continue;
        };
        pieces.push(horizontal(rect, top));
        platform_indices.push(pieces.len() - 1);
        platform_rects.push(rect);
        lower.push((rect, top));
        staircase.push((rect, top));
    }

    // Upward satellite platforms.
    for layer in 1..=profile.layers {
        let target = 1 + ((rand_unit(base_seed, 50 + layer as u64, 1) * 3.0) as usize);
        for index in 0..target {
            let a = 1000 + layer as u64 * 50 + index as u64;
            let top = snap(base_top + step_height * layer as f32);
            let mut placed = false;
            for attempt in 0..80u64 {
                let b = a * 100 + attempt;
                let size_x = pick_step(base_seed, b, 2, 0.90, 0.30, 2);
                let size_z = pick_step(base_seed, b, 3, 0.90, 0.30, 2);
                let ring = 1.25 + (profile.max_radius - 1.25) * rand_unit(base_seed, b, 4);
                let angle_step = (rand_unit(base_seed, b, 5) * 4.0).floor() as usize;
                let (dx, dz) = match angle_step % 4 {
                    0 => (1.0, 0.0),
                    1 => (-1.0, 0.0),
                    2 => (0.0, 1.0),
                    _ => (0.0, -1.0),
                };
                let lateral = (rand_signed(base_seed, b, 6) * 0.8 / SNAP).round() * SNAP;
                let rect = Rect {
                    cx: snap(dx * ring + if dx == 0.0 { lateral } else { 0.0 }),
                    cz: snap(dz * ring + if dz == 0.0 { lateral } else { 0.0 }),
                    hx: size_x * 0.5,
                    hz: size_z * 0.5,
                };
                if !rect_available(&pieces, &platform_rects, rect, hole) {
                    continue;
                }
                if !reachable_from(&lower, top, rect) {
                    continue;
                }
                pieces.push(horizontal(rect, top));
                platform_indices.push(pieces.len() - 1);
                platform_rects.push(rect);
                lower.push((rect, top));
                placed = true;
                break;
            }
            let _ = placed;
        }
    }

    // Floating vertical baffle clusters: small boards with the same
    // orientation, staggered front/back and left/right, hovering above the
    // platform with a clear gap instead of being attached to it.
    let mut boards_placed = 0usize;
    for (order, &platform_index) in platform_indices.iter().enumerate() {
        let platform = pieces[platform_index];
        let rect = platform.rect();
        let top = platform.top();
        let chance = rand_unit(base_seed, 2000 + order as u64, 1);
        if chance < 0.42 {
            continue;
        }
        let long_axis_x = rand_unit(base_seed, 2100 + order as u64, 1) > 0.5;
        let count = if chance > 0.78 { 3 } else { 2 };
        for board_index in 0..count {
            for attempt in 0..40u64 {
                let a = 3000 + order as u64 * 200 + board_index as u64 * 20 + attempt;
                let length = pick_step(base_seed, a, 1, 0.30, 0.15, 3);
                let height = pick_step(base_seed, a, 2, 0.45, 0.15, 3);
                let gap_above = pick_step(base_seed, a, 3, 0.30, 0.15, 2);
                let along_max = if long_axis_x { rect.hx } else { rect.hz };
                let perp_max = if long_axis_x { rect.hz } else { rect.hx };
                let along_avail = along_max - length * 0.5 - 0.05;
                let perp_avail = perp_max - CANOPY_PLANK_THICKNESS * 0.5 - 0.05;
                if along_avail < 0.0 || perp_avail < 0.0 {
                    continue;
                }
                let along_off = snap(rand_signed(base_seed, a, 4) * along_avail.min(0.30));
                let perp_sign = if (board_index + order) % 2 == 0 {
                    1.0
                } else {
                    -1.0
                };
                let perp_off = snap(perp_sign * perp_avail.min(0.30));
                let (cx, cz) = if long_axis_x {
                    (snap(rect.cx + along_off), snap(rect.cz + perp_off))
                } else {
                    (snap(rect.cx + perp_off), snap(rect.cz + along_off))
                };
                let piece = board_piece(cx, cz, top + gap_above, height, long_axis_x, length);
                if (piece.center[0] - rect.cx).abs() + piece.half[0] > rect.hx + 1e-3
                    || (piece.center[2] - rect.cz).abs() + piece.half[2] > rect.hz + 1e-3
                {
                    continue;
                }
                if pieces.iter().any(|other| piece.overlaps_3d(other)) {
                    continue;
                }
                pieces.push(piece);
                boards_placed += 1;
                break;
            }
        }
    }
    if boards_placed < 3 {
        for &platform_index in platform_indices.iter().cycle().take(4) {
            let platform = pieces[platform_index];
            let rect = platform.rect();
            let top = platform.top();
            let long_axis_x = rand_unit(base_seed, 4000 + platform_index as u64, 1) > 0.5;
            let length = pick_step(base_seed, 4000 + platform_index as u64, 2, 0.30, 0.15, 3);
            let height = 0.60;
            let gap_above = 0.30;
            let inset = CANOPY_PLANK_THICKNESS * 0.5 + 0.05;
            let cx = if long_axis_x {
                snap(rect.cx)
            } else {
                snap(rect.cx + (rect.hx - inset).max(0.0))
            };
            let cz = if long_axis_x {
                snap(rect.cz + (rect.hz - inset).max(0.0))
            } else {
                snap(rect.cz)
            };
            let piece = board_piece(cx, cz, top + gap_above, height, long_axis_x, length);
            if pieces.iter().any(|other| piece.overlaps_3d(other)) {
                continue;
            }
            pieces.push(piece);
            boards_placed += 1;
            if boards_placed >= 3 {
                break;
            }
        }
    }

    let _ = &platform_indices;
    CanopyLayout { kind, pieces }
}

impl CanopyLayout {
    /// Builds lit hull, shadow hull and the dark outline shell for the current
    /// sun direction. Faces are classified per face normal.
    pub(crate) fn build_meshes(&self, sun: Vec3) -> CanopyMeshes {
        let sun = sun.try_normalize().unwrap_or(Vec3::Y);
        let mut lit = FlatMesh::default();
        let mut shadow = FlatMesh::default();
        let mut outline = FlatMesh::default();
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
        }
        CanopyMeshes {
            lit: lit.into_bevy(),
            shadow: shadow.into_bevy(),
            outline: outline.into_bevy(),
        }
    }

    pub(crate) fn platforms(&self, origin: Vec3, sun: Vec3) -> Vec<CanopyPlatform> {
        let solid_top = sun.y > 0.0;
        self.pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Horizontal)
            .map(|piece| CanopyPlatform {
                center: [origin.x + piece.center[0], origin.z + piece.center[2]],
                half: [piece.half[0], piece.half[2]],
                top: origin.y + piece.center[1] + piece.half[1],
                thickness: piece.half[1] * 2.0,
                solid_top,
            })
            .collect()
    }

    pub(crate) fn boards(&self, origin: Vec3, sun: Vec3) -> Vec<CanopyBoard> {
        self.pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Vertical)
            .map(|piece| {
                let thin_axis_x = piece.half[0] < piece.half[2];
                let normal = if thin_axis_x {
                    if sun.x >= 0.0 {
                        [1.0, 0.0]
                    } else {
                        [-1.0, 0.0]
                    }
                } else if sun.z >= 0.0 {
                    [0.0, 1.0]
                } else {
                    [0.0, -1.0]
                };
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
                    normal,
                    bottom: origin.y + piece.center[1] - piece.half[1],
                    top: origin.y + piece.center[1] + piece.half[1],
                }
            })
            .collect()
    }
}

/// Adds the six faces of an axis-aligned box to `lit` or `shadow` based on
/// `normal.dot(sun)`. `sun == ZERO` sends every face to `shadow` (used to
/// build the unclassified outline hull).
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

pub(crate) struct LudifexCanopyPlugin;

impl Plugin for LudifexCanopyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CanopySun>()
            .init_resource::<CanopyRuntime>()
            .add_systems(Update, check_canopy_sunlight);
    }
}

pub(crate) fn spawn_canopy(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &CanopyMaterials,
    layout: CanopyLayout,
    origin: Vec3,
) -> Entity {
    let sun = CanopySun::default().normalized();
    let built = layout.build_meshes(sun);
    let lit_mesh = meshes.add(built.lit);
    let shadow_mesh = meshes.add(built.shadow);
    let outline_mesh = meshes.add(built.outline);
    let lit_material = materials
        .lit
        .get(&layout.kind)
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    let shadow_material = materials
        .shadow
        .get(&layout.kind)
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    commands
        .spawn((
            CanopyVisual {
                layout,
                origin,
                lit_mesh: lit_mesh.clone(),
                shadow_mesh: shadow_mesh.clone(),
            },
            Transform::from_translation(origin),
            children![
                (
                    Mesh3d(outline_mesh),
                    MeshMaterial3d(materials.outline.clone()),
                ),
                (Mesh3d(shadow_mesh), MeshMaterial3d(shadow_material)),
                (Mesh3d(lit_mesh), MeshMaterial3d(lit_material)),
            ],
        ))
        .id()
}

fn check_canopy_sunlight(
    time: Res<Time>,
    sun: Res<CanopySun>,
    mut runtime: ResMut<CanopyRuntime>,
    visuals: Query<&CanopyVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut obstacles: ResMut<LudifexObstacles>,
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
    obstacles.canopy_platforms.clear();
    obstacles.canopy_boards.clear();
    for visual in &visuals {
        let built = visual.layout.build_meshes(direction);
        if let Some(mut mesh) = meshes.get_mut(&visual.lit_mesh) {
            *mesh = built.lit;
        }
        if let Some(mut mesh) = meshes.get_mut(&visual.shadow_mesh) {
            *mesh = built.shadow;
        }
        obstacles
            .canopy_platforms
            .extend(visual.layout.platforms(visual.origin, direction));
        obstacles
            .canopy_boards
            .extend(visual.layout.boards(visual.origin, direction));
    }
}

pub(crate) fn make_canopy_materials(materials: &mut Assets<StandardMaterial>) -> CanopyMaterials {
    let mat = |materials: &mut Assets<StandardMaterial>, r: f32, g: f32, b: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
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
    let mut lit = std::collections::HashMap::new();
    let mut shadow = std::collections::HashMap::new();
    for (kind, lit_color, shadow_color) in [
        (
            VegetationKind::Willow,
            [0.78, 0.80, 0.48],
            [0.30, 0.38, 0.26],
        ),
        (
            VegetationKind::Broadleaf,
            [0.64, 0.74, 0.42],
            [0.22, 0.31, 0.21],
        ),
        (
            VegetationKind::Conifer,
            [0.42, 0.58, 0.38],
            [0.13, 0.23, 0.18],
        ),
    ] {
        lit.insert(
            kind,
            mat(materials, lit_color[0], lit_color[1], lit_color[2]),
        );
        shadow.insert(
            kind,
            mat(materials, shadow_color[0], shadow_color[1], shadow_color[2]),
        );
    }
    CanopyMaterials {
        outline,
        lit,
        shadow,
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

    fn tree_layout(seed: u64, kind: VegetationKind) -> CanopyLayout {
        generate_layout(seed, kind, 1.0)
    }

    #[test]
    fn layout_is_deterministic_and_uses_fixed_grid_and_thickness() {
        for kind in [
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
        ] {
            let a = tree_layout(42, kind);
            let b = tree_layout(42, kind);
            assert_eq!(a.pieces.len(), b.pieces.len());
            assert!(!a.pieces.is_empty());
            let platform_count = a
                .pieces
                .iter()
                .filter(|piece| piece.kind == PieceKind::Horizontal)
                .count();
            if kind == VegetationKind::Willow {
                assert!((3..=6).contains(&platform_count));
            } else {
                assert!(platform_count >= 8);
            }
            for (pa, pb) in a.pieces.iter().zip(b.pieces.iter()) {
                assert_eq!(pa.center, pb.center);
                assert_eq!(pa.half, pb.half);
            }
            for piece in &a.pieces {
                match piece.kind {
                    PieceKind::Horizontal => {
                        for axis in [0usize, 2usize] {
                            for edge in [
                                piece.center[axis] - piece.half[axis],
                                piece.center[axis] + piece.half[axis],
                            ] {
                                assert!(
                                    (edge / SNAP - (edge / SNAP).round()).abs() < 1e-4,
                                    "horizontal edge off grid: {edge}"
                                );
                            }
                        }
                        assert!((piece.half[1] * 2.0 - CANOPY_PLANK_THICKNESS).abs() < 1e-4);
                        assert!(
                            piece.half[0] <= ARM_LENGTH + 1e-4,
                            "wide piece {piece:?} kind {kind:?}"
                        );
                        assert!(
                            piece.half[2] <= ARM_LENGTH + 1e-4,
                            "wide piece {piece:?} kind {kind:?}"
                        );
                        assert!(piece.half[0] >= ARM_LENGTH * 0.5 - 1e-4);
                        assert!(piece.half[2] >= ARM_LENGTH * 0.5 - 1e-4);
                    }
                    PieceKind::Vertical => {
                        let thin = piece.half[0].min(piece.half[2]);
                        assert!((thin * 2.0 - CANOPY_PLANK_THICKNESS).abs() < 1e-4);
                    }
                }
            }
        }
    }

    #[test]
    fn layout_pieces_do_not_overlap_and_platforms_stay_porous() {
        for kind in [
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
        ] {
            let layout = tree_layout(7, kind);
            for (i, a) in layout.pieces.iter().enumerate() {
                for b in layout.pieces.iter().skip(i + 1) {
                    assert!(
                        !a.overlaps_3d(b),
                        "overlapping canopy pieces {a:?} and {b:?}"
                    );
                }
            }
            let platforms: Vec<_> = layout
                .pieces
                .iter()
                .filter(|p| p.kind == PieceKind::Horizontal)
                .collect();
            // Every horizontal platform is separated by a real gap; no giant
            // slab covers the whole canopy.
            for (i, a) in platforms.iter().enumerate() {
                for b in platforms.iter().skip(i + 1) {
                    assert!(a.rect().gap(&b.rect()) >= GAP_MIN - 1e-3);
                }
                let area = 4.0 * a.half[0] * a.half[2];
                assert!(area <= 2.7, "platform too large: {area}");
            }
            let boards: Vec<_> = layout
                .pieces
                .iter()
                .filter(|p| p.kind == PieceKind::Vertical)
                .collect();
            if kind == VegetationKind::Willow {
                assert!(boards.is_empty());
            } else {
                assert!(boards.len() >= 3);
                // Boards are short, same-orientation staggered pieces that
                // float above a platform with a gap, not attached to it.
                for board in &boards {
                    let height = board.half[1] * 2.0;
                    assert!(height <= 0.75 + 1e-3, "board too tall: {height}");
                    let bottom = board.center[1] - board.half[1];
                    let below = layout
                        .pieces
                        .iter()
                        .filter(|p| p.kind == PieceKind::Horizontal)
                        .filter(|p| {
                            let r = p.rect();
                            (board.center[0] - r.cx).abs() <= r.hx + 0.05
                                && (board.center[2] - r.cz).abs() <= r.hz + 0.05
                        })
                        .map(|p| p.center[1] + p.half[1])
                        .filter(|top| *top < bottom)
                        .fold(f32::NEG_INFINITY, f32::max);
                    assert!(
                        bottom - below >= GAP_MIN - 1e-3,
                        "board touches platform: gap {}",
                        bottom - below
                    );
                }
            }
        }
    }

    #[test]
    fn every_platform_is_reachable_from_the_ground() {
        for kind in [
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
        ] {
            for seed in [1u64, 7, 42, 2026] {
                let layout = tree_layout(seed, kind);
                let platforms: Vec<_> = layout
                    .pieces
                    .iter()
                    .filter(|p| p.kind == PieceKind::Horizontal)
                    .collect();
                let mut reached = vec![false; platforms.len()];
                let mut changed = true;
                while changed {
                    changed = false;
                    for (i, platform) in platforms.iter().enumerate() {
                        if reached[i] {
                            continue;
                        }
                        let top = platform.top();
                        let rect = platform.rect();
                        let from_ground = top <= 0.68;
                        let from_other = platforms.iter().enumerate().any(|(j, other)| {
                            reached[j]
                                && (top - other.top()).abs() <= STEP_MAX + 1e-3
                                && (GAP_MIN - 1e-3..=GAP_MAX).contains(&rect.gap(&other.rect()))
                        });
                        if from_ground || from_other {
                            reached[i] = true;
                            changed = true;
                        }
                    }
                }
                assert!(
                    reached.iter().all(|r| *r),
                    "unreachable platforms for {kind:?} seed {seed}: {:?}",
                    platforms
                        .iter()
                        .zip(reached.iter())
                        .filter(|(_, r)| !**r)
                        .map(|(p, _)| p.center)
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn sparse_tree_uses_a_few_elongated_flat_platforms() {
        let layout = tree_layout(11, VegetationKind::Willow);
        let platforms: Vec<_> = layout
            .pieces
            .iter()
            .filter(|p| p.kind == PieceKind::Horizontal)
            .collect();
        assert!((3..=6).contains(&platforms.len()));
        for platform in &platforms {
            let long = platform.half[0].max(platform.half[2]) * 2.0;
            let short = platform.half[0].min(platform.half[2]) * 2.0;
            assert!(long / short >= 1.9, "not elongated: {long} x {short}");
        }
        assert!(
            layout
                .pieces
                .iter()
                .all(|p| p.kind == PieceKind::Horizontal)
        );
    }

    #[test]
    fn sunlight_classifies_solid_faces_and_outline_mesh_is_nonempty() {
        let layout = tree_layout(3, VegetationKind::Broadleaf);
        let sun_up = default_sun_direction();
        let meshes = layout.build_meshes(sun_up);
        assert!(meshes.lit.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(
            meshes
                .shadow
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some()
        );
        assert!(
            meshes
                .outline
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some()
        );
        let platforms = layout.platforms(Vec3::ZERO, sun_up);
        assert!(platforms.iter().all(|p| p.solid_top));
        let boards = layout.boards(Vec3::ZERO, sun_up);
        assert!(!boards.is_empty());
        for board in &boards {
            let normal = Vec2::from(board.normal);
            let sun_xz = Vec2::new(sun_up.x, sun_up.z);
            assert!(normal.dot(sun_xz) >= 0.0);
        }
        let flipped = layout.platforms(Vec3::ZERO, Vec3::NEG_Y);
        assert!(flipped.iter().all(|p| !p.solid_top));
    }
}
