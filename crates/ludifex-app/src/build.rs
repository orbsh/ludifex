//! Staged parametric building and terrain editing (ADR-0023).
//!
//! Default pointer actions never sculpt or build. `b` opens the build radial
//! menu (city wall, house), `Ctrl-b` toggles the terrain editing mode. Each
//! object is edited in ordered stages that stay visible and re-enterable:
//! `Enter` confirms the current stage, `Esc`/right click deselects, deletion
//! removes the latest stage (`Shift-Del` deletes all stages).
//!
//! - City wall: stage 1 draw the route curve on the ground; stage 2 scroll
//!   the wheel up for thickness and move the mouse up/down for height, both
//!   locked to 1 寸 (human-scale game unit: 1 尺 = 12 寸 = 0.30 m, mannequin
//!   1.80 m = 6 尺).
//! - House: stage 1 place square/circle/polygon foundations (move, squash,
//!   rotate; adjacent foundations share an internal partition that can be
//!   deleted with `X`); stage 2 drag up/down for the vertical space.
//! - Terrain: click the ground to pick a vertex; the vertex handle drags
//!   left/right for the influence radius and up/down for the height, and the
//!   influence area is outlined with a border ring.

use std::f32::consts::{PI, TAU};

use bevy::camera::RenderTarget;
use bevy::image::Image;
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{
    CollisionBox, CollisionCylinder, CollisionSegment, LudifexConsole, LudifexObstacles,
    LudifexWorld, TerrainSculptMode,
};
use ludifex_world::{Command, HeightMap, SculptMode, apply};

use crate::FollowCamera;
use crate::lowpoly::FlatMesh;
use crate::viewport_frame::{ViewportFrame, ray_from_screen, world_to_frame_screen};

/// Human-scale game unit: the wooden mannequin is 1.80 m tall and defined as
/// 6 尺, so 1 尺 = 0.30 m. Each 尺 splits into 12 寸 (duodecimal), giving a
/// 1 寸 = 0.025 m locked step.
pub(crate) const CHI_METERS: f32 = 0.30;
pub(crate) const CUN_PER_CHI: i32 = 12;
pub(crate) const CUN_METERS: f32 = CHI_METERS / CUN_PER_CHI as f32;
pub(crate) const UNIT_STEP: f32 = CUN_METERS;
/// Half a 尺 = 6 寸 = 0.15 m, about one human face width.
pub(crate) const DEFAULT_THICKNESS: f32 = 6.0 * CUN_METERS;
pub(crate) const MIN_THICKNESS: f32 = 2.0 * CUN_METERS;
pub(crate) const MAX_THICKNESS: f32 = 10.0 * CHI_METERS;
pub(crate) const MIN_HEIGHT: f32 = 1.0 * CHI_METERS;
pub(crate) const MAX_HEIGHT: f32 = 100.0 * CHI_METERS;
pub(crate) const DEFAULT_HEIGHT: f32 = 10.0 * CHI_METERS;

/// Moves `value` by `steps` locked units (1 寸 each), snapping to the grid so
/// repeated mouse deltas do not accumulate floating drift.
fn snap_steps(value: f32, steps: i32, min: f32, max: f32) -> f32 {
    let units = (value / UNIT_STEP).round() as i32 + steps;
    (units as f32 * UNIT_STEP).clamp(min, max)
}

/// Renders a length in the game's human unit (尺/寸, duodecimal) together
/// with its metric value.
pub(crate) fn format_length(meters: f32) -> String {
    let total_cun = (meters / CUN_METERS).round() as i32;
    let chi = total_cun.div_euclid(CUN_PER_CHI);
    let cun = total_cun.rem_euclid(CUN_PER_CHI);
    let human = match (chi, cun) {
        (0, cun) => format!("{cun}寸"),
        (chi, 0) => format!("{chi}尺"),
        (chi, cun) => format!("{chi}尺{cun}寸"),
    };
    format!("{human} ({meters:.2}m)")
}
const FOUNDATION_HALF: f32 = 2.0;
const STEP_PIXELS: f32 = 16.0;
const HANDLE_HIT: f32 = 22.0;
const RADIAL_W: f32 = 156.0;
const RADIAL_H: f32 = 54.0;
const RADIAL_GAP: f32 = 14.0;
const RADIAL_TOP_OFFSET: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BuildMode {
    #[default]
    Idle,
    Radial,
    Wall,
    House,
    Select,
    Terrain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildCategory {
    Wall,
    House,
    Select,
}

/// Ground-plane box (normal = ground normal, projected onto terrain).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GroundBox {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub ground_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FoundationShape {
    #[default]
    Square,
    Circle,
    Polygon,
}

impl FoundationShape {
    fn cycle(self) -> Self {
        match self {
            FoundationShape::Square => FoundationShape::Circle,
            FoundationShape::Circle => FoundationShape::Polygon,
            FoundationShape::Polygon => FoundationShape::Square,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CurvePoint {
    pub point: [f32; 2],
    /// Symmetric bezier tangent pulled out of the control point by click-drag.
    pub handle: [f32; 2],
}

#[derive(Debug, Clone)]
pub(crate) struct WallPlan {
    pub route: Vec<CurvePoint>,
    /// Cyclic route: the last point wraps back to the first (Blender-style
    /// closed curve).
    pub closed: bool,
    /// Completed stages: 0 curve input in progress, 1 curve line confirmed
    /// (frame input: thickness/height), 2 frame confirmed (wireframe with
    /// volume), 3 filled with material.
    pub stage: u8,
    pub thickness: f32,
    pub height: f32,
}

impl WallPlan {
    fn new() -> Self {
        Self {
            route: Vec::new(),
            closed: false,
            stage: 0,
            thickness: DEFAULT_THICKNESS,
            height: DEFAULT_HEIGHT,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Foundation {
    pub shape: FoundationShape,
    pub center: [f32; 2],
    /// Half extents along local X/Z (squash).
    pub half: [f32; 2],
    pub rotation: f32,
    /// Internal partition present on a shared edge with a neighbour;
    /// `false` after the partition is deleted.
    pub partition: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct HousePlan {
    pub foundations: Vec<Foundation>,
    pub selected_foundation: Option<usize>,
    pub stage: u8,
    pub height: f32,
}

impl HousePlan {
    fn new() -> Self {
        Self {
            foundations: Vec::new(),
            selected_foundation: None,
            stage: 0,
            height: DEFAULT_HEIGHT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TerrainEdit {
    pub point: [f32; 2],
    pub radius: f64,
}

#[derive(Resource, Default)]
pub(crate) struct BuildState {
    pub mode: BuildMode,
    pub walls: Vec<WallPlan>,
    pub houses: Vec<HousePlan>,
    pub selected_wall: Option<usize>,
    pub selected_house: Option<usize>,
    pub terrain: Option<TerrainEdit>,
    pub shape: FoundationShape,
    /// Ground-plane box drag result (base ground tool).
    pub ground_box: Option<GroundBox>,
    /// Ground point under the pointer while a ground tool is active.
    pub cursor_ground: Option<[f32; 2]>,
    pub revision: u64,
}

impl BuildState {
    pub(crate) fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn open_radial(&mut self) {
        self.mode = BuildMode::Radial;
        self.selected_wall = None;
        self.selected_house = None;
        self.touch();
    }

    pub(crate) fn toggle_terrain(&mut self) {
        if self.mode == BuildMode::Terrain {
            self.mode = BuildMode::Idle;
            self.terrain = None;
        } else {
            self.mode = BuildMode::Terrain;
            self.terrain = None;
            self.selected_wall = None;
            self.selected_house = None;
        }
        self.touch();
    }

    pub(crate) fn choose_category(&mut self, category: BuildCategory) {
        match category {
            BuildCategory::Wall => {
                self.walls.push(WallPlan::new());
                self.selected_wall = Some(self.walls.len() - 1);
                self.selected_house = None;
                self.mode = BuildMode::Wall;
            }
            BuildCategory::House => {
                self.houses.push(HousePlan::new());
                self.selected_house = Some(self.houses.len() - 1);
                self.selected_wall = None;
                self.mode = BuildMode::House;
            }
            BuildCategory::Select => {
                self.selected_wall = None;
                self.selected_house = None;
                self.mode = BuildMode::Select;
            }
        }
        self.touch();
    }

    /// Leave build/terrain mode completely (B toggle / Esc). Plan geometry is
    /// kept and stays re-enterable.
    pub(crate) fn exit_mode(&mut self) {
        if self.mode == BuildMode::Idle {
            return;
        }
        self.mode = BuildMode::Idle;
        self.selected_wall = None;
        self.selected_house = None;
        self.terrain = None;
        self.ground_box = None;
        self.cursor_ground = None;
        self.touch();
    }

    /// `Esc` / right click: deselect the active plan or leave the mode.
    pub(crate) fn cancel_or_exit(&mut self) {
        match self.mode {
            BuildMode::Wall => {
                if let Some(index) = self.selected_wall.take() {
                    let discard = self
                        .walls
                        .get(index)
                        .is_some_and(|wall| wall.stage == 0 && wall.route.len() < 2);
                    if discard {
                        self.walls.remove(index);
                    }
                } else {
                    self.mode = BuildMode::Idle;
                }
            }
            BuildMode::House => {
                if self.selected_house.is_some() {
                    self.selected_house = None;
                } else {
                    self.mode = BuildMode::Idle;
                }
            }
            BuildMode::Terrain => {
                if self.terrain.is_some() {
                    self.terrain = None;
                } else {
                    self.mode = BuildMode::Idle;
                }
            }
            BuildMode::Select => {
                if self.ground_box.take().is_none() {
                    self.mode = BuildMode::Idle;
                }
            }
            BuildMode::Radial => self.mode = BuildMode::Idle,
            BuildMode::Idle => return,
        }
        self.touch();
    }

    /// `Enter`: confirm the current stage of the selected plan.
    pub(crate) fn confirm_stage(&mut self) {
        match self.mode {
            BuildMode::Wall => {
                if let Some(wall) = self.selected_wall.and_then(|i| self.walls.get_mut(i)) {
                    match wall.stage {
                        0 if wall.route.len() >= 2 => wall.stage = 1,
                        1 | 2 => wall.stage += 1,
                        _ => {}
                    }
                }
            }
            BuildMode::House => {
                if let Some(house) = self.selected_house.and_then(|i| self.houses.get_mut(i)) {
                    match house.stage {
                        0 if !house.foundations.is_empty() => house.stage = 1,
                        1 | 2 => house.stage += 1,
                        _ => {}
                    }
                }
            }
            _ => return,
        }
        self.touch();
    }

    /// Delete the latest stage of the selected (or most recent) plan.
    pub(crate) fn delete_latest_stage(&mut self) {
        match self.mode {
            BuildMode::Wall => {
                self.selected_wall = self
                    .selected_wall
                    .or_else(|| self.walls.len().checked_sub(1));
                let Some(index) = self.selected_wall else {
                    return;
                };
                let Some(wall) = self.walls.get_mut(index) else {
                    return;
                };
                match wall.stage {
                    3 => wall.stage = 2,
                    2 => {
                        wall.stage = 1;
                        wall.thickness = DEFAULT_THICKNESS;
                        wall.height = DEFAULT_HEIGHT;
                    }
                    1 => {
                        self.walls.remove(index);
                        self.selected_wall = None;
                    }
                    _ => {
                        wall.route.pop();
                        if wall.route.is_empty() {
                            self.walls.remove(index);
                            self.selected_wall = None;
                        }
                    }
                }
            }
            BuildMode::House => {
                self.selected_house = self
                    .selected_house
                    .or_else(|| self.houses.len().checked_sub(1));
                let Some(index) = self.selected_house else {
                    return;
                };
                let Some(house) = self.houses.get_mut(index) else {
                    return;
                };
                match house.stage {
                    3 => house.stage = 2,
                    2 => {
                        house.stage = 1;
                        house.height = DEFAULT_HEIGHT;
                    }
                    1 => {
                        house.stage = 0;
                        house.foundations.clear();
                        house.selected_foundation = None;
                    }
                    _ => {
                        if let Some(foundation) = house.selected_foundation.take() {
                            if foundation < house.foundations.len() {
                                house.foundations.remove(foundation);
                            }
                        } else {
                            house.foundations.pop();
                        }
                    }
                }
            }
            _ => return,
        }
        self.touch();
    }

    pub(crate) fn delete_all(&mut self) {
        self.walls.clear();
        self.houses.clear();
        self.selected_wall = None;
        self.selected_house = None;
        self.touch();
    }

    /// Interior subdivision (a separate interleavable flow): split the
    /// selected foundation into two rooms along its local X axis; their
    /// shared edge is an internal partition (deletable with `X`).
    pub(crate) fn subdivide_foundation(&mut self) -> bool {
        let Some(house_index) = self.selected_house else {
            return false;
        };
        let Some(house) = self.houses.get_mut(house_index) else {
            return false;
        };
        let Some(foundation_index) = house.selected_foundation else {
            return false;
        };
        let Some(original) = house.foundations.get(foundation_index).cloned() else {
            return false;
        };
        if original.half[0] < 1.0 {
            return false;
        }
        let (sin, cos) = original.rotation.sin_cos();
        let offset = original.half[0] * 0.5;
        let center = original.center;
        let mut left = original.clone();
        left.half[0] = offset;
        left.center = [center[0] - cos * offset, center[1] - sin * offset];
        let mut right = original;
        right.half[0] = offset;
        right.center = [center[0] + cos * offset, center[1] + sin * offset];
        right.partition = true;
        left.partition = true;
        house.foundations[foundation_index] = left;
        house.foundations.push(right);
        house.selected_foundation = Some(foundation_index);
        self.touch();
        true
    }

    /// Delete the internal partition between the selected foundation and its
    /// neighbours (merges the rooms into one open space).
    pub(crate) fn delete_partition(&mut self) {
        let Some(house) = self.selected_house.and_then(|i| self.houses.get_mut(i)) else {
            return;
        };
        let Some(foundation) = house
            .selected_foundation
            .and_then(|i| house.foundations.get_mut(i))
        else {
            return;
        };
        if foundation.partition {
            foundation.partition = false;
            self.touch();
        }
    }

    pub(crate) fn step_wall_dimensions(&mut self, x_steps: i32, y_steps: i32) {
        let changed = {
            let Some(wall) = self.selected_wall.and_then(|i| self.walls.get_mut(i)) else {
                return;
            };
            if wall.stage != 1 {
                return;
            }
            let mut changed = false;
            if x_steps != 0 {
                let next = snap_steps(wall.thickness, x_steps, MIN_THICKNESS, MAX_THICKNESS);
                if next != wall.thickness {
                    wall.thickness = next;
                    changed = true;
                }
            }
            if y_steps != 0 {
                let next = snap_steps(wall.height, y_steps, MIN_HEIGHT, MAX_HEIGHT);
                if next != wall.height {
                    wall.height = next;
                    changed = true;
                }
            }
            changed
        };
        if changed {
            self.touch();
        }
    }

    pub(crate) fn step_house_height(&mut self, y_steps: i32) {
        let changed = {
            let Some(house) = self.selected_house.and_then(|i| self.houses.get_mut(i)) else {
                return;
            };
            if house.stage != 1 || y_steps == 0 {
                return;
            }
            let next = snap_steps(house.height, y_steps, MIN_HEIGHT, MAX_HEIGHT);
            if next == house.height {
                return;
            }
            house.height = next;
            true
        };
        if changed {
            self.touch();
        }
    }

    /// Click in wall mode: select the wall under the pointer (resuming its
    /// next stage), extend the selected draft curve, or start a new wall.
    /// Returns `true` when a new control point was appended.
    pub(crate) fn select_or_start_wall(&mut self, point: [f32; 2]) -> bool {
        if let Some(index) = self.wall_at(point) {
            self.selected_wall = Some(index);
            self.touch();
            return false;
        }
        if let Some(index) = self.selected_wall {
            let changed = {
                let Some(wall) = self.walls.get_mut(index) else {
                    return false;
                };
                if wall.stage == 0 {
                    wall.route.push(CurvePoint {
                        point,
                        handle: [0.0, 0.0],
                    });
                    true
                } else {
                    false
                }
            };
            if changed {
                self.touch();
            }
            return changed;
        }
        let mut wall = WallPlan::new();
        wall.route.push(CurvePoint {
            point,
            handle: [0.0, 0.0],
        });
        self.walls.push(wall);
        self.selected_wall = Some(self.walls.len() - 1);
        self.touch();
        true
    }

    /// Pull the bezier handle of the most recently added control point out by
    /// `handle` (ground-space offset from the control point).
    pub(crate) fn set_last_curve_handle(&mut self, handle: [f32; 2]) {
        let changed = {
            let Some(wall) = self.selected_wall.and_then(|i| self.walls.get_mut(i)) else {
                return;
            };
            if wall.stage != 0 {
                return;
            }
            let Some(point) = wall.route.last_mut() else {
                return;
            };
            if point.handle == handle {
                return;
            }
            point.handle = handle;
            true
        };
        if changed {
            self.touch();
        }
    }

    /// Cyclic toggle for the selected wall curve (stage 0 only, at least 3
    /// control points).
    pub(crate) fn toggle_wall_closed(&mut self) {
        let changed = {
            let Some(wall) = self.selected_wall.and_then(|i| self.walls.get_mut(i)) else {
                return;
            };
            if wall.stage != 0 || wall.route.len() < 3 {
                return;
            }
            wall.closed = !wall.closed;
            true
        };
        if changed {
            self.touch();
        }
    }

    pub(crate) fn wall_at(&self, point: [f32; 2]) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (index, wall) in self.walls.iter().enumerate().rev() {
            let threshold = (wall.thickness * 0.75).max(1.2);
            let sampled = sample_curve(&wall.route, wall.closed);
            let distance = if sampled.len() == 1 {
                dist2(point, sampled[0])
            } else {
                sampled
                    .windows(2)
                    .map(|pair| point_segment_distance(point, pair[0], pair[1]))
                    .fold(f32::MAX, f32::min)
            };
            if distance <= threshold && best.is_none_or(|(_, best_d)| distance < best_d) {
                best = Some((index, distance));
            }
        }
        best.map(|(index, _)| index)
    }

    pub(crate) fn add_foundation(&mut self, point: [f32; 2]) -> Option<(usize, usize)> {
        let index = self.selected_house?;
        let house = self.houses.get_mut(index)?;
        house.foundations.push(Foundation {
            shape: self.shape,
            center: point,
            half: [FOUNDATION_HALF, FOUNDATION_HALF],
            rotation: 0.0,
            partition: true,
        });
        let foundation = house.foundations.len() - 1;
        house.selected_foundation = Some(foundation);
        self.touch();
        Some((index, foundation))
    }

    pub(crate) fn foundation_at(&self, point: [f32; 2]) -> Option<(usize, usize)> {
        for (house_index, house) in self.houses.iter().enumerate().rev() {
            for (foundation_index, foundation) in house.foundations.iter().enumerate().rev() {
                if point_in_foundation(foundation, point) {
                    return Some((house_index, foundation_index));
                }
            }
        }
        None
    }

    pub(crate) fn selected_foundation(&self) -> Option<(usize, usize)> {
        let house_index = self.selected_house?;
        let house = self.houses.get(house_index)?;
        let foundation_index = house.selected_foundation?;
        house.foundations.get(foundation_index)?;
        Some((house_index, foundation_index))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragKind {
    TerrainHandle,
    CurveHandle,
    GroundBox,
    FoundationDraw,
    FoundationMove,
    FoundationSquash,
    FoundationRotate,
}

#[derive(Resource, Default)]
struct BuildDrag {
    kind: Option<DragKind>,
    grab_offset: [f32; 2],
    ground_y: f32,
    accum_x: f32,
    accum_y: f32,
    accum_wheel: f32,
}

impl BuildDrag {
    fn reset(&mut self) {
        self.kind = None;
        self.grab_offset = [0.0; 2];
        self.ground_y = 0.0;
        self.accum_x = 0.0;
        self.accum_y = 0.0;
        self.accum_wheel = 0.0;
    }

    fn begin(&mut self, kind: DragKind) {
        self.kind = Some(kind);
        self.accum_x = 0.0;
        self.accum_y = 0.0;
        self.accum_wheel = 0.0;
    }

    fn end(&mut self) {
        self.kind = None;
    }

    fn reset_accumulators(&mut self) {
        self.accum_x = 0.0;
        self.accum_y = 0.0;
        self.accum_wheel = 0.0;
    }
}

#[derive(Component)]
struct BuildPromptText;

#[derive(Component)]
struct BuildRadialRoot;

#[derive(Component)]
struct BuildBannerText;

#[derive(Resource)]
struct BuildVisuals {
    last_revision: u64,
    wall_entity: Entity,
    line_entity: Entity,
    line_handle: Option<Handle<BevyMesh>>,
    terrain_handle: Entity,
    move_handle: Entity,
    squash_handle: Entity,
    rotate_handle: Entity,
}

/// Screen-space line style for build wire visuals: constant `pixel_width`
/// pixels wide and a high-brightness, high-chroma colour. Configurable with
/// `LUDIFEX_BUILD_LINE_WIDTH` (pixels) and `LUDIFEX_BUILD_LINE_COLOR` ("r,g,b"
/// in 0..=1).
#[derive(Resource, Clone, Debug)]
pub(crate) struct BuildLineStyle {
    pub pixel_width: f32,
    pub color: Color,
}

impl Default for BuildLineStyle {
    fn default() -> Self {
        Self {
            pixel_width: 1.0,
            color: Color::srgb(0.05, 0.95, 1.0),
        }
    }
}

impl BuildLineStyle {
    fn from_env() -> Self {
        let mut style = Self::default();
        if let Ok(width) = std::env::var("LUDIFEX_BUILD_LINE_WIDTH")
            && let Ok(value) = width.trim().parse::<f32>()
            && value > 0.0
        {
            style.pixel_width = value;
        }
        if let Ok(color) = std::env::var("LUDIFEX_BUILD_LINE_COLOR") {
            let parts: Vec<f32> = color
                .split(',')
                .filter_map(|part| part.trim().parse::<f32>().ok())
                .collect();
            if parts.len() == 3 {
                style.color = Color::srgb(parts[0], parts[1], parts[2]);
            }
        }
        style
    }
}

/// World-space line segments (expanded to pixel-wide quads at mesh build time
/// using the current camera).
#[derive(Default)]
struct LineSegments {
    segments: Vec<(Vec3, Vec3)>,
}

impl LineSegments {
    fn push(&mut self, a: Vec3, b: Vec3) {
        if a.distance_squared(b) > 1e-8 {
            self.segments.push((a, b));
        }
    }
}

pub struct LudifexBuildPlugin;

impl Plugin for LudifexBuildPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuildState>()
            .init_resource::<BuildDrag>()
            .insert_resource(BuildLineStyle::from_env())
            .add_systems(Startup, spawn_build_visuals)
            .add_systems(
                Update,
                (
                    build_hotkeys,
                    build_pointer,
                    sync_build_meshes,
                    sync_build_obstacles,
                    sync_build_handles,
                    sync_build_ui,
                    sync_terrain_armed,
                    sync_build_lines,
                )
                    .chain(),
            );
    }
}

fn spawn_build_visuals(
    mut commands: Commands,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let wall_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.59, 0.53),
        perceptual_roughness: 0.95,
        reflectance: 0.02,
        ..default()
    });
    let wire_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        perceptual_roughness: 0.8,
        reflectance: 0.0,
        ..default()
    });
    let handle_mesh = meshes.add(Sphere::new(0.17));
    let mut handle = |color: Color| {
        let material = materials.add(StandardMaterial {
            base_color: color,
            emissive: color.into(),
            perceptual_roughness: 0.6,
            reflectance: 0.0,
            ..default()
        });
        (handle_mesh.clone(), material)
    };
    let (terrain_mesh, terrain_mat) = handle(Color::srgb(0.98, 0.92, 0.35));
    let (move_mesh, move_mat) = handle(Color::srgb(0.45, 0.95, 0.55));
    let (squash_mesh, squash_mat) = handle(Color::srgb(0.42, 0.72, 1.0));
    let (rotate_mesh, rotate_mat) = handle(Color::srgb(1.0, 0.62, 0.3));
    // Entities start without a mesh: an attribute-less empty mesh is rejected
    // by the PBR prepass pipeline, so meshes are attached only once non-empty.
    let wall_entity = commands
        .spawn((MeshMaterial3d(wall_material), Visibility::Hidden))
        .id();
    let line_entity = commands
        .spawn((
            MeshMaterial3d(wire_material),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    let terrain_handle = commands
        .spawn((
            Mesh3d(terrain_mesh),
            MeshMaterial3d(terrain_mat),
            Transform::default(),
            Visibility::Hidden,
        ))
        .id();
    let move_handle = commands
        .spawn((
            Mesh3d(move_mesh),
            MeshMaterial3d(move_mat),
            Transform::default(),
            Visibility::Hidden,
        ))
        .id();
    let squash_handle = commands
        .spawn((
            Mesh3d(squash_mesh),
            MeshMaterial3d(squash_mat),
            Transform::default(),
            Visibility::Hidden,
        ))
        .id();
    let rotate_handle = commands
        .spawn((
            Mesh3d(rotate_mesh),
            MeshMaterial3d(rotate_mat),
            Transform::default(),
            Visibility::Hidden,
        ))
        .id();

    commands.spawn((
        BuildRadialRoot,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: px(RADIAL_W * 3.0 + RADIAL_GAP * 2.0),
            height: px(RADIAL_H),
            column_gap: px(RADIAL_GAP),
            ..default()
        },
        GlobalZIndex(70),
        Visibility::Hidden,
        children![
            radial_button("1  City Wall"),
            radial_button("2  House"),
            radial_button("3  Select"),
        ],
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            bottom: px(14),
            justify_content: JustifyContent::Center,
            ..default()
        },
        GlobalZIndex(70),
        children![(
            BuildPromptText,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::srgb(0.94, 0.97, 1.0)),
        )],
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(16),
            justify_content: JustifyContent::Center,
            ..default()
        },
        GlobalZIndex(70),
        children![(
            BuildBannerText,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.45)),
        )],
    ));

    commands.insert_resource(BuildVisuals {
        last_revision: u64::MAX,
        wall_entity,
        line_entity,
        line_handle: None,
        terrain_handle,
        move_handle,
        squash_handle,
        rotate_handle,
    });
}

fn radial_button(label: &str) -> impl Bundle {
    (
        Node {
            width: px(RADIAL_W),
            height: px(RADIAL_H),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.07, 0.11, 0.17, 0.92)),
        BorderColor::all(Color::srgba(0.56, 0.76, 0.96, 0.85)),
        children![(
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.97, 1.0)),
        )],
    )
}

fn radial_button_rects(window: Vec2) -> [(Rect, BuildCategory); 3] {
    let total = RADIAL_W * 3.0 + RADIAL_GAP * 2.0;
    let left = window.x * 0.5 - total * 0.5;
    let top = window.y * 0.5 - RADIAL_H * 0.5 - RADIAL_TOP_OFFSET;
    [
        (
            Rect::from_corners(
                Vec2::new(left, top),
                Vec2::new(left + RADIAL_W, top + RADIAL_H),
            ),
            BuildCategory::Wall,
        ),
        (
            Rect::from_corners(
                Vec2::new(left + RADIAL_W + RADIAL_GAP, top),
                Vec2::new(left + RADIAL_W * 2.0 + RADIAL_GAP, top + RADIAL_H),
            ),
            BuildCategory::House,
        ),
        (
            Rect::from_corners(
                Vec2::new(left + (RADIAL_W + RADIAL_GAP) * 2.0, top),
                Vec2::new(left + total, top + RADIAL_H),
            ),
            BuildCategory::Select,
        ),
    ]
}

fn build_hotkeys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    console: Res<LudifexConsole>,
    mut state: ResMut<BuildState>,
    mut drag: ResMut<BuildDrag>,
) {
    if console.open || console.help_open {
        return;
    }
    let Some(keys) = keys else {
        return;
    };
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::KeyB) {
        if ctrl {
            state.toggle_terrain();
        } else if state.mode == BuildMode::Idle {
            state.open_radial();
        } else {
            state.exit_mode();
        }
        drag.reset();
        return;
    }
    match state.mode {
        BuildMode::Radial => {
            if keys.just_pressed(KeyCode::Digit1) || keys.just_pressed(KeyCode::Numpad1) {
                state.choose_category(BuildCategory::Wall);
                drag.reset();
            } else if keys.just_pressed(KeyCode::Digit2) || keys.just_pressed(KeyCode::Numpad2) {
                state.choose_category(BuildCategory::House);
                drag.reset();
            } else if keys.just_pressed(KeyCode::Digit3) || keys.just_pressed(KeyCode::Numpad3) {
                state.choose_category(BuildCategory::Select);
                drag.reset();
            }
        }
        BuildMode::House => {
            if keys.just_pressed(KeyCode::Digit1) {
                state.shape = FoundationShape::Square;
                state.touch();
            } else if keys.just_pressed(KeyCode::Digit2) {
                state.shape = FoundationShape::Circle;
                state.touch();
            } else if keys.just_pressed(KeyCode::Digit3) {
                state.shape = FoundationShape::Polygon;
                state.touch();
            } else if keys.just_pressed(KeyCode::KeyR) {
                state.shape = state.shape.cycle();
                state.touch();
            } else if keys.just_pressed(KeyCode::KeyI) {
                state.subdivide_foundation();
            }
        }
        _ => {}
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        state.confirm_stage();
        drag.reset_accumulators();
    }
    if keys.just_pressed(KeyCode::KeyC) {
        state.toggle_wall_closed();
        drag.reset();
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.exit_mode();
        drag.reset();
    }
    if keys.just_pressed(KeyCode::Delete) || keys.just_pressed(KeyCode::Backspace) {
        if shift {
            state.delete_all();
        } else {
            state.delete_latest_stage();
        }
        drag.reset();
    }
    if keys.just_pressed(KeyCode::KeyX) {
        state.delete_partition();
    }
}

fn sync_terrain_armed(state: Res<BuildState>, mut armed: ResMut<TerrainSculptMode>) {
    let value = state.mode == BuildMode::Terrain;
    if armed.0 != value {
        armed.0 = value;
    }
}

/// Cursor ray onto the heightfield; returns the XZ hit point.
fn ground_point(
    frame: &ViewportFrame,
    cameras: &Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    world: &ludifex_world::World,
    cursor: Vec2,
) -> Option<[f32; 2]> {
    let (camera, transform) = cameras.iter().next()?;
    let (origin, direction) = ray_from_screen(frame, camera, transform, cursor)?;
    let hit = world
        .heightmap()?
        .raycast(origin.to_array(), direction.to_array(), 400.0)?;
    Some([hit[0], hit[2]])
}

fn plane_ground_point(
    frame: &ViewportFrame,
    cameras: &Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    cursor: Vec2,
    plane_y: f32,
) -> Option<[f32; 2]> {
    let (camera, transform) = cameras.iter().next()?;
    let (origin, direction) = ray_from_screen(frame, camera, transform, cursor)?;
    if direction.y.abs() < 1e-5 {
        return None;
    }
    let t = (plane_y - origin.y) / direction.y;
    (t > 0.0).then_some([origin.x + direction.x * t, origin.z + direction.z * t])
}

fn project_point(
    frame: &ViewportFrame,
    cameras: &Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    position: Vec3,
) -> Option<Vec2> {
    let (camera, transform) = cameras.iter().next()?;
    world_to_frame_screen(frame, camera, transform, position)
}

fn snap_to_vertex(map: &HeightMap, point: [f32; 2]) -> [f32; 2] {
    let cell = map.cell_size.max(1e-3);
    let extent = map.cells as f32 * cell;
    [
        (point[0] / cell).round() * cell,
        (point[1] / cell).round() * cell,
    ]
    .map(|value| value.clamp(0.0, extent))
}

#[allow(clippy::too_many_arguments)]
fn build_pointer(
    buttons: Res<ButtonInput<MouseButton>>,
    mut motion: MessageReader<MouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    windows: Query<&Window, With<PrimaryWindow>>,
    frames: Res<ViewportFrame>,
    cameras: Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    console: Res<LudifexConsole>,
    mut state: ResMut<BuildState>,
    mut drag: ResMut<BuildDrag>,
    mut world: ResMut<LudifexWorld>,
) {
    let mut mdx = 0.0f32;
    let mut mdy = 0.0f32;
    for event in motion.read() {
        mdx += event.delta.x;
        mdy += event.delta.y;
    }
    let mut wheel_scroll = 0.0f32;
    for event in wheel.read() {
        wheel_scroll += match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 60.0,
        };
    }
    if console.open || console.help_open || state.mode == BuildMode::Idle {
        drag.reset();
        return;
    }
    let Some(window) = windows.iter().next() else {
        return;
    };
    let window_size = Vec2::new(window.width(), window.height());
    let cursor = window.cursor_position();
    let cursor_ground = cursor.and_then(|c| ground_point(&frames, &cameras, &world.0, c));
    let hover = if matches!(
        state.mode,
        BuildMode::Wall | BuildMode::House | BuildMode::Select
    ) {
        cursor_ground
    } else {
        None
    };
    if state.cursor_ground != hover {
        state.cursor_ground = hover;
        state.touch();
    }

    match state.mode {
        BuildMode::Idle => {}
        BuildMode::Radial => {
            if buttons.just_pressed(MouseButton::Left)
                && let Some(cursor) = cursor
            {
                for (rect, category) in radial_button_rects(window_size) {
                    if rect.contains(cursor) {
                        state.choose_category(category);
                        drag.reset();
                        break;
                    }
                }
            }
        }
        BuildMode::Select => {
            if buttons.just_pressed(MouseButton::Left)
                && let Some(point) = cursor_ground
            {
                let ground_y = world
                    .0
                    .heightmap()
                    .map(|map| map.height_at(point[0], point[1]))
                    .unwrap_or(0.0);
                drag.begin(DragKind::GroundBox);
                drag.grab_offset = point;
                drag.ground_y = ground_y;
                state.ground_box = Some(GroundBox {
                    start: point,
                    end: point,
                    ground_y,
                });
                state.touch();
            }
            if buttons.just_pressed(MouseButton::Right) {
                state.cancel_or_exit();
                drag.reset();
            }
            if buttons.just_released(MouseButton::Left) {
                drag.end();
            }
            if drag.kind == Some(DragKind::GroundBox)
                && buttons.pressed(MouseButton::Left)
                && let Some(cursor) = cursor
                && let Some(end) = plane_ground_point(&frames, &cameras, cursor, drag.ground_y)
            {
                let mut changed = false;
                if let Some(box_state) = state.ground_box.as_mut()
                    && box_state.end != end
                {
                    box_state.end = end;
                    changed = true;
                }
                if changed {
                    state.touch();
                }
            }
        }
        BuildMode::Terrain => {
            if buttons.just_pressed(MouseButton::Left)
                && let Some(cursor) = cursor
            {
                let mut hit_handle = false;
                if let Some(selection) = state.terrain
                    && let Some(map) = world.0.heightmap()
                {
                    let position = Vec3::new(
                        selection.point[0],
                        map.height_at(selection.point[0], selection.point[1]) + 0.7,
                        selection.point[1],
                    );
                    if let Some(screen) = project_point(&frames, &cameras, position) {
                        hit_handle = screen.distance(cursor) <= HANDLE_HIT;
                    }
                }
                if hit_handle {
                    drag.begin(DragKind::TerrainHandle);
                } else if let Some(point) = ground_point(&frames, &cameras, &world.0, cursor) {
                    let Some(map) = world.0.heightmap() else {
                        return;
                    };
                    let point = snap_to_vertex(map, point);
                    let radius = state
                        .terrain
                        .map(|selection| selection.radius)
                        .unwrap_or(3.0);
                    state.terrain = Some(TerrainEdit { point, radius });
                    state.touch();
                }
            }
            if buttons.just_released(MouseButton::Left) {
                drag.end();
            }
            if buttons.just_pressed(MouseButton::Right) {
                if state.terrain.take().is_some() {
                    state.touch();
                }
                drag.end();
            }
            if drag.kind == Some(DragKind::TerrainHandle) && buttons.pressed(MouseButton::Left) {
                let mut changed = false;
                let mut sculpt = None;
                if let Some(selection) = state.terrain.as_mut() {
                    if mdx.abs() > 0.0 {
                        let next = (selection.radius as f32 + mdx * 0.04).clamp(0.5, 24.0) as f64;
                        if (next - selection.radius).abs() > 1e-4 {
                            selection.radius = next;
                            changed = true;
                        }
                    }
                    if mdy.abs() > 0.0 {
                        let strength = (-mdy * 0.012).clamp(-0.8, 0.8);
                        if strength.abs() > 0.002 {
                            sculpt = Some((
                                [selection.point[0] as f64, selection.point[1] as f64],
                                selection.radius,
                                strength,
                            ));
                        }
                    }
                }
                if let Some((center, radius, strength)) = sculpt {
                    let mode = if strength >= 0.0 {
                        SculptMode::Raise
                    } else {
                        SculptMode::Lower
                    };
                    let command = Command::SculptTerrain {
                        center,
                        radius,
                        strength: strength.abs(),
                        mode,
                    };
                    if let Err(error) = apply(&mut world.0, command) {
                        warn!(%error, "ludifex terrain sculpt refused");
                    }
                    changed = true;
                }
                if changed {
                    state.touch();
                }
            }
        }
        BuildMode::Wall => {
            if buttons.just_pressed(MouseButton::Left)
                && let Some(point) = cursor_ground
            {
                let close_hit = state
                    .selected_wall
                    .and_then(|index| state.walls.get(index))
                    .is_some_and(|wall| {
                        wall.stage == 0
                            && wall.route.len() >= 3
                            && dist2(point, wall.route[0].point) <= 0.6 * 0.6
                    });
                if close_hit {
                    state.toggle_wall_closed();
                    drag.reset();
                } else {
                    let added = state.select_or_start_wall(point);
                    drag.reset_accumulators();
                    if added {
                        drag.begin(DragKind::CurveHandle);
                        drag.grab_offset = point;
                    }
                }
            }
            if buttons.just_pressed(MouseButton::Right) {
                state.cancel_or_exit();
                drag.reset();
            }
            if buttons.just_released(MouseButton::Left) {
                drag.end();
            }
            if buttons.pressed(MouseButton::Left)
                && drag.kind == Some(DragKind::CurveHandle)
                && let Some(point) =
                    cursor.and_then(|c| ground_point(&frames, &cameras, &world.0, c))
            {
                let handle = [
                    point[0] - drag.grab_offset[0],
                    point[1] - drag.grab_offset[1],
                ];
                state.set_last_curve_handle(handle);
            }
            let active = state
                .selected_wall
                .and_then(|index| state.walls.get(index))
                .is_some_and(|wall| wall.stage == 1);
            if active && drag.kind.is_none() {
                drag.accum_y -= mdy;
                drag.accum_wheel += wheel_scroll;
                let sy = (drag.accum_y / STEP_PIXELS).trunc() as i32;
                let sw = drag.accum_wheel.trunc() as i32;
                if sw != 0 || sy != 0 {
                    state.step_wall_dimensions(sw, sy);
                    drag.accum_y -= sy as f32 * STEP_PIXELS;
                    drag.accum_wheel -= sw as f32;
                }
            }
        }
        BuildMode::House => {
            let foundation_editing = state
                .selected_house
                .and_then(|index| state.houses.get(index))
                .is_some_and(|house| house.stage == 0);
            if buttons.just_pressed(MouseButton::Left)
                && let Some(cursor) = cursor
            {
                let mut handled = false;
                if foundation_editing
                    && let Some((house_index, foundation_index)) = state.selected_foundation()
                    && let Some((move_pos, squash_pos, rotate_pos)) =
                        foundation_handle_positions(&state, &world.0, house_index, foundation_index)
                {
                    if let Some(screen) = project_point(&frames, &cameras, rotate_pos)
                        && screen.distance(cursor) <= HANDLE_HIT
                    {
                        drag.begin(DragKind::FoundationRotate);
                        handled = true;
                    }
                    if !handled
                        && let Some(screen) = project_point(&frames, &cameras, squash_pos)
                        && screen.distance(cursor) <= HANDLE_HIT
                    {
                        drag.begin(DragKind::FoundationSquash);
                        handled = true;
                    }
                    if !handled
                        && let Some(screen) = project_point(&frames, &cameras, move_pos)
                        && screen.distance(cursor) <= HANDLE_HIT
                    {
                        drag.begin(DragKind::FoundationMove);
                        if let Some((house_index, foundation_index)) = state.selected_foundation() {
                            let point = ground_point(&frames, &cameras, &world.0, cursor)
                                .unwrap_or([0.0, 0.0]);
                            drag.grab_offset = foundation_center_offset(
                                &state,
                                house_index,
                                foundation_index,
                                point,
                            );
                        }
                        handled = true;
                    }
                }
                if !handled && let Some(point) = ground_point(&frames, &cameras, &world.0, cursor) {
                    if let Some((house_index, foundation_index)) = state.foundation_at(point) {
                        let stage_zero = state
                            .houses
                            .get(house_index)
                            .is_some_and(|house| house.stage == 0);
                        if let Some(house) = state.houses.get_mut(house_index) {
                            house.selected_foundation = Some(foundation_index);
                        }
                        state.selected_house = Some(house_index);
                        if stage_zero {
                            drag.begin(DragKind::FoundationMove);
                            drag.grab_offset = foundation_center_offset(
                                &state,
                                house_index,
                                foundation_index,
                                point,
                            );
                        }
                        state.touch();
                    } else if state
                        .selected_house
                        .and_then(|index| state.houses.get(index))
                        .is_some_and(|house| house.stage == 0)
                    {
                        let ground_y = world
                            .0
                            .heightmap()
                            .map(|map| map.height_at(point[0], point[1]))
                            .unwrap_or(0.0);
                        state.add_foundation(point);
                        drag.begin(DragKind::FoundationDraw);
                        drag.grab_offset = point;
                        drag.ground_y = ground_y;
                    } else if state.selected_house.is_none() {
                        state.houses.push(HousePlan::new());
                        let index = state.houses.len() - 1;
                        state.selected_house = Some(index);
                        state.mode = BuildMode::House;
                        let ground_y = world
                            .0
                            .heightmap()
                            .map(|map| map.height_at(point[0], point[1]))
                            .unwrap_or(0.0);
                        state.add_foundation(point);
                        drag.begin(DragKind::FoundationDraw);
                        drag.grab_offset = point;
                        drag.ground_y = ground_y;
                    }
                }
            }
            if buttons.just_released(MouseButton::Left) {
                if drag.kind == Some(DragKind::FoundationDraw) {
                    let changed = {
                        if let Some((house_index, foundation_index)) = state.selected_foundation()
                            && let Some(foundation) = state
                                .houses
                                .get_mut(house_index)
                                .and_then(|house| house.foundations.get_mut(foundation_index))
                            && foundation.half[0] <= 0.3
                            && foundation.half[1] <= 0.3
                        {
                            foundation.half = [FOUNDATION_HALF, FOUNDATION_HALF];
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        state.touch();
                    }
                }
                drag.end();
            }
            if buttons.just_pressed(MouseButton::Right) {
                state.cancel_or_exit();
                drag.reset();
            }
            if buttons.pressed(MouseButton::Left) {
                match drag.kind {
                    Some(DragKind::FoundationDraw) => {
                        if let Some(cursor) = cursor
                            && let Some(end) =
                                plane_ground_point(&frames, &cameras, cursor, drag.ground_y)
                        {
                            let start = drag.grab_offset;
                            let min_x = start[0].min(end[0]);
                            let max_x = start[0].max(end[0]);
                            let min_z = start[1].min(end[1]);
                            let max_z = start[1].max(end[1]);
                            let changed = {
                                let Some((house_index, foundation_index)) =
                                    state.selected_foundation()
                                else {
                                    return;
                                };
                                if let Some(foundation) = state
                                    .houses
                                    .get_mut(house_index)
                                    .and_then(|house| house.foundations.get_mut(foundation_index))
                                {
                                    foundation.center =
                                        [(min_x + max_x) * 0.5, (min_z + max_z) * 0.5];
                                    foundation.half = [
                                        ((max_x - min_x) * 0.5).max(0.25),
                                        ((max_z - min_z) * 0.5).max(0.25),
                                    ];
                                    foundation.rotation = 0.0;
                                    true
                                } else {
                                    false
                                }
                            };
                            if changed {
                                state.touch();
                            }
                        }
                    }
                    Some(DragKind::FoundationMove) => {
                        if let Some(point) =
                            cursor.and_then(|c| ground_point(&frames, &cameras, &world.0, c))
                        {
                            let offset = drag.grab_offset;
                            let changed = {
                                let Some((house_index, foundation_index)) =
                                    state.selected_foundation()
                                else {
                                    return;
                                };
                                if let Some(foundation) = state
                                    .houses
                                    .get_mut(house_index)
                                    .and_then(|house| house.foundations.get_mut(foundation_index))
                                {
                                    foundation.center =
                                        [point[0] + offset[0], point[1] + offset[1]];
                                    true
                                } else {
                                    false
                                }
                            };
                            if changed {
                                state.touch();
                            }
                        }
                    }
                    Some(DragKind::FoundationSquash) => {
                        if mdx.abs() > 0.0 || mdy.abs() > 0.0 {
                            let changed = {
                                let Some((house_index, foundation_index)) =
                                    state.selected_foundation()
                                else {
                                    return;
                                };
                                if let Some(foundation) = state
                                    .houses
                                    .get_mut(house_index)
                                    .and_then(|house| house.foundations.get_mut(foundation_index))
                                {
                                    let half_x = (foundation.half[0] + mdx * 0.03).clamp(0.5, 12.0);
                                    let half_z = (foundation.half[1] + mdy * 0.03).clamp(0.5, 12.0);
                                    foundation.half = [half_x, half_z];
                                    true
                                } else {
                                    false
                                }
                            };
                            if changed {
                                state.touch();
                            }
                        }
                    }
                    Some(DragKind::FoundationRotate) => {
                        if let Some(point) =
                            cursor.and_then(|c| ground_point(&frames, &cameras, &world.0, c))
                        {
                            let changed = {
                                let Some((house_index, foundation_index)) =
                                    state.selected_foundation()
                                else {
                                    return;
                                };
                                if let Some(foundation) = state
                                    .houses
                                    .get_mut(house_index)
                                    .and_then(|house| house.foundations.get_mut(foundation_index))
                                {
                                    let dx = point[0] - foundation.center[0];
                                    let dz = point[1] - foundation.center[1];
                                    if dx * dx + dz * dz > 0.04 {
                                        foundation.rotation = dz.atan2(dx);
                                    }
                                    true
                                } else {
                                    false
                                }
                            };
                            if changed {
                                state.touch();
                            }
                        }
                    }
                    _ => {}
                }
            }
            let vertical = state
                .selected_house
                .and_then(|index| state.houses.get(index))
                .is_some_and(|house| house.stage == 1);
            if vertical && drag.kind.is_none() {
                drag.accum_y -= mdy;
                let sy = (drag.accum_y / STEP_PIXELS).trunc() as i32;
                if sy != 0 {
                    state.step_house_height(sy);
                    drag.accum_y -= sy as f32 * STEP_PIXELS;
                }
            }
        }
    }
}

fn foundation_center_offset(
    state: &BuildState,
    house_index: usize,
    foundation_index: usize,
    point: [f32; 2],
) -> [f32; 2] {
    let center = state
        .houses
        .get(house_index)
        .and_then(|house| house.foundations.get(foundation_index))
        .map(|foundation| foundation.center)
        .unwrap_or(point);
    [center[0] - point[0], center[1] - point[1]]
}

fn foundation_handle_positions(
    state: &BuildState,
    world: &ludifex_world::World,
    house_index: usize,
    foundation_index: usize,
) -> Option<(Vec3, Vec3, Vec3)> {
    let map = world.heightmap()?;
    let house = state.houses.get(house_index)?;
    let foundation = house.foundations.get(foundation_index)?;
    let base = map.height_at(foundation.center[0], foundation.center[1]);
    let top = base + if house.stage >= 1 { house.height } else { 0.35 };
    let (sin, cos) = foundation.rotation.sin_cos();
    let x_axis = Vec2::new(cos, sin);
    let z_axis = Vec2::new(-sin, cos);
    let center = Vec2::new(foundation.center[0], foundation.center[1]);
    let lift = |axis: Vec2, amount: f32| -> Vec3 {
        let p = center + axis * amount;
        Vec3::new(p.x, top + 0.35, p.y)
    };
    Some((
        lift(Vec2::ZERO, 0.0),
        lift(x_axis, foundation.half[0] + 0.4),
        lift(z_axis, foundation.half[1] + 0.8),
    ))
}

fn sync_build_meshes(
    state: Res<BuildState>,
    world: Res<LudifexWorld>,
    mut visuals: ResMut<BuildVisuals>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut commands: Commands,
) {
    if visuals.last_revision == state.revision {
        return;
    }
    visuals.last_revision = state.revision;
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let mut wall_solid = FlatMesh::default();
    for plan in &state.walls {
        build_wall_fill(&mut wall_solid, plan, map);
    }
    if wall_solid.is_empty() {
        commands
            .entity(visuals.wall_entity)
            .insert(Visibility::Hidden);
    } else {
        commands.entity(visuals.wall_entity).insert((
            Mesh3d(meshes.add(wall_solid.into_bevy())),
            Visibility::Inherited,
        ));
    }
}

/// Rebuilds the wire mesh every frame from ground-conforming 3D line
/// segments expanded to a constant 1-screen-pixel width; rendered in the 3D
/// scene so it depth-tests against terrain and objects.
#[allow(clippy::too_many_arguments)]
fn sync_build_lines(
    state: Res<BuildState>,
    world: Res<LudifexWorld>,
    style: Res<BuildLineStyle>,
    time: Option<Res<Time>>,
    cameras: Query<(&GlobalTransform, &Projection, &RenderTarget), With<FollowCamera>>,
    images: Res<Assets<Image>>,
    mut visuals: ResMut<BuildVisuals>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut commands: Commands,
) {
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let mut segments = LineSegments::default();
    for plan in &state.walls {
        build_wall_wire(&mut segments, plan, map);
    }
    for plan in &state.houses {
        build_house_wire(&mut segments, plan, map);
    }
    build_ground_box_wire(&mut segments, state.ground_box, map);
    if matches!(
        state.mode,
        BuildMode::Wall | BuildMode::House | BuildMode::Select
    ) {
        build_cursor_cross(&mut segments, state.cursor_ground, map);
    }
    if let Some(selection) = &state.terrain {
        build_influence_ring(&mut segments, selection, map);
    }
    let Some((camera_transform, projection, target)) = cameras.iter().next() else {
        return;
    };
    if segments.segments.is_empty() {
        commands
            .entity(visuals.line_entity)
            .insert(Visibility::Hidden);
        return;
    }
    let (eye, target_height, fov_y) =
        crate::screen_lines::view_line_metrics(camera_transform, projection, target, &images);
    let elapsed = time.map(|time| time.elapsed_secs()).unwrap_or(0.0);
    let mesh = crate::screen_lines::screen_line_mesh(
        &segments.segments,
        eye,
        target_height,
        fov_y,
        style.pixel_width,
        style.color,
        elapsed,
    );
    let needs_new = visuals
        .line_handle
        .as_ref()
        .is_none_or(|handle| !meshes.contains(handle));
    if needs_new {
        let handle = meshes.add(mesh);
        visuals.line_handle = Some(handle.clone());
        commands
            .entity(visuals.line_entity)
            .insert((Mesh3d(handle), Visibility::Inherited));
    } else if let Some(handle) = visuals.line_handle.clone() {
        if let Some(mut existing) = meshes.get_mut(&handle) {
            *existing = mesh;
        }
        commands
            .entity(visuals.line_entity)
            .insert((Mesh3d(handle), Visibility::Inherited));
    }
}

/// Regenerates collision volumes for built walls and houses from the current
/// build state, so nothing can walk through something that was built.
fn sync_build_obstacles(
    state: Res<BuildState>,
    world: Res<LudifexWorld>,
    mut obstacles: ResMut<LudifexObstacles>,
) {
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let mut cylinders = Vec::new();
    let mut segments = Vec::new();
    let mut boxes = Vec::new();
    for wall in &state.walls {
        if wall.stage < 1 {
            continue;
        }
        let sampled = sample_curve(&wall.route, wall.closed);
        if sampled.len() < 2 {
            continue;
        }
        let radius = wall.thickness.max(MIN_THICKNESS) * 0.5;
        let height = wall.height.max(MIN_HEIGHT);
        for pair in sampled.windows(2) {
            let mid = [
                (pair[0][0] + pair[1][0]) * 0.5,
                (pair[0][1] + pair[1][1]) * 0.5,
            ];
            let bottom = map.height_at(mid[0], mid[1]);
            segments.push(CollisionSegment {
                a: pair[0],
                b: pair[1],
                radius,
                bottom,
                top: bottom + height,
            });
        }
    }
    for house in &state.houses {
        if house.stage < 1 {
            continue;
        }
        let height = house.height.max(MIN_HEIGHT);
        for foundation in &house.foundations {
            let base = map.height_at(foundation.center[0], foundation.center[1]);
            match foundation.shape {
                FoundationShape::Circle => cylinders.push(CollisionCylinder {
                    center: foundation.center,
                    radius: foundation.half[0].max(foundation.half[1]),
                    bottom: base,
                    top: base + height,
                }),
                _ => boxes.push(CollisionBox {
                    center: foundation.center,
                    half: foundation.half,
                    rotation: foundation.rotation,
                    bottom: base,
                    top: base + height,
                }),
            }
        }
    }
    if obstacles.built_cylinders != cylinders
        || obstacles.built_segments != segments
        || obstacles.built_boxes != boxes
    {
        obstacles.built_cylinders = cylinders;
        obstacles.built_segments = segments;
        obstacles.built_boxes = boxes;
    }
}

fn sync_build_handles(
    state: Res<BuildState>,
    world: Res<LudifexWorld>,
    visuals: Res<BuildVisuals>,
    mut transforms: Query<(&mut Transform, &mut Visibility)>,
) {
    let set_handle = |transforms: &mut Query<(&mut Transform, &mut Visibility)>,
                      entity: Entity,
                      position: Option<Vec3>,
                      scale: f32| {
        if let Ok((mut transform, mut visibility)) = transforms.get_mut(entity) {
            if let Some(position) = position {
                transform.translation = position;
                transform.scale = Vec3::splat(scale);
                *visibility = Visibility::Inherited;
            } else {
                *visibility = Visibility::Hidden;
            }
        }
    };
    let terrain_position = if state.mode == BuildMode::Terrain {
        state.terrain.and_then(|selection| {
            let map = world.0.heightmap()?;
            Some(Vec3::new(
                selection.point[0],
                map.height_at(selection.point[0], selection.point[1]) + 0.7,
                selection.point[1],
            ))
        })
    } else {
        None
    };
    set_handle(
        &mut transforms,
        visuals.terrain_handle,
        terrain_position,
        1.0,
    );

    let house_editable = state
        .selected_house
        .and_then(|index| state.houses.get(index))
        .is_some_and(|house| house.stage == 0);
    let house_handles = if state.mode == BuildMode::House && house_editable {
        state.selected_foundation().and_then(|(house, foundation)| {
            foundation_handle_positions(&state, &world.0, house, foundation)
        })
    } else {
        None
    };
    let (move_pos, squash_pos, rotate_pos) = match house_handles {
        Some((m, s, r)) => (Some(m), Some(s), Some(r)),
        None => (None, None, None),
    };
    set_handle(&mut transforms, visuals.move_handle, move_pos, 1.0);
    set_handle(&mut transforms, visuals.squash_handle, squash_pos, 0.85);
    set_handle(&mut transforms, visuals.rotate_handle, rotate_pos, 0.85);
}

fn sync_build_ui(
    state: Res<BuildState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut prompt: Query<&mut Text, (With<BuildPromptText>, Without<BuildBannerText>)>,
    mut banner: Query<&mut Text, With<BuildBannerText>>,
    mut radial: Query<(&mut Node, &mut Visibility), With<BuildRadialRoot>>,
) {
    let text = prompt_text(&state);
    for mut prompt in &mut prompt {
        **prompt = text.clone();
    }
    let banner_text = mode_banner(&state);
    for mut banner in &mut banner {
        **banner = banner_text.clone();
    }
    let window = windows
        .iter()
        .next()
        .map(|window| Vec2::new(window.width(), window.height()))
        .unwrap_or(Vec2::new(1280.0, 720.0));
    let total = RADIAL_W * 3.0 + RADIAL_GAP * 2.0;
    for (mut node, mut visibility) in &mut radial {
        *visibility = if state.mode == BuildMode::Radial {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        node.left = px(window.x * 0.5 - total * 0.5);
        node.top = px(window.y * 0.5 - RADIAL_H * 0.5 - RADIAL_TOP_OFFSET);
    }
}

fn prompt_text(state: &BuildState) -> String {
    match state.mode {
        BuildMode::Idle => "B build   Ctrl-B terrain edit".to_string(),
        BuildMode::Radial => {
            "Build: 1 City Wall  2 House  3 Select   (click or 1/2/3, Esc exit)".to_string()
        }
        BuildMode::Select => match state.ground_box {
            None => "Ground select: drag a box on the ground (plane normal = ground normal, projected onto terrain)  Esc exit".to_string(),
            Some(box_state) => format!(
                "Ground box: x {:.1}..{:.1}  z {:.1}..{:.1}   drag again to redraw  Esc exit",
                box_state.start[0].min(box_state.end[0]),
                box_state.start[0].max(box_state.end[0]),
                box_state.start[1].min(box_state.end[1]),
                box_state.start[1].max(box_state.end[1]),
            ),
        },
        BuildMode::Terrain => match state.terrain {
            None => "Terrain edit: click ground to pick a vertex  (Esc exit)".to_string(),
            Some(selection) => format!(
                "Terrain vertex {:.0},{:.0}  radius {:.1}  drag handle: left/right radius, up/down height  (Esc deselect)",
                selection.point[0], selection.point[1], selection.radius
            ),
        },
        BuildMode::Wall => match state.selected_wall.and_then(|index| state.walls.get(index)) {
            Some(wall) if wall.stage == 0 => format!(
                "City Wall stage 1 curve: click ground adds control point, hold-drag sets curve handle ({} points{})  click first point / C {}  Enter finish  Backspace undo  Esc exit",
                wall.route.len(),
                if wall.closed { ", closed" } else { "" },
                if wall.closed { "open" } else { "close" },
            ),
            Some(wall) if wall.stage == 1 => format!(
                "City Wall stage 2 frame: wheel thickness {}, mouse up/down height {}  volume {:.1} m3  Enter confirm frame  Del undo  Esc deselect",
                format_length(wall.thickness),
                format_length(wall.height),
                wall_volume(wall)
            ),
            Some(wall) if wall.stage == 2 => format!(
                "City Wall stage 3 fill: frame volume {:.1} m3  Enter fill (material debt allowed)  Del undo stage  Esc deselect",
                wall_volume(wall)
            ),
            Some(wall) => format!(
                "City Wall filled: volume {:.1} m3  Del undo fill  Esc deselect",
                wall_volume(wall)
            ),
            None => "City Wall: click a wall to resume or click ground to start  Esc exit".to_string(),
        },
        BuildMode::House => match state.selected_house.and_then(|index| state.houses.get(index)) {
            Some(house) if house.stage == 0 => "House stage 1 foundation: click ground to place outline (1 square 2 circle 3 polygon)  drag handles move/squash/rotate  I subdivide  X delete partition  Enter finish  Esc deselect".to_string(),
            Some(house) if house.stage == 1 => format!(
                "House stage 2 frame: move mouse up/down height {}  Enter confirm frame  Del undo  Esc deselect",
                format_length(house.height)
            ),
            Some(house) if house.stage == 2 => "House stage 3 hollow: Enter hollow interior  Del undo stage  Esc deselect".to_string(),
            Some(_) => "House hollow frame done  Del undo stage  Esc deselect".to_string(),
            None => "House: click a foundation to resume or click ground to start  Esc exit".to_string(),
        },
    }
}

fn mode_banner(state: &BuildState) -> String {
    match state.mode {
        BuildMode::Idle => String::new(),
        BuildMode::Radial => "BUILD MODE · pick a category (Esc exit)".to_string(),
        BuildMode::Wall => "BUILD MODE · CITY WALL — Esc/B exit".to_string(),
        BuildMode::House => "BUILD MODE · HOUSE — Esc/B exit".to_string(),
        BuildMode::Select => "BUILD MODE · GROUND SELECT — Esc/B exit".to_string(),
        BuildMode::Terrain => "TERRAIN EDIT MODE — Ctrl-B/Esc exit".to_string(),
    }
}

fn bezier(a: CurvePoint, b: CurvePoint, t: f32) -> [f32; 2] {
    let p0 = a.point;
    let p1 = [a.point[0] + a.handle[0], a.point[1] + a.handle[1]];
    let p2 = [b.point[0] - b.handle[0], b.point[1] - b.handle[1]];
    let p3 = b.point;
    let u = 1.0 - t;
    let w0 = u * u * u;
    let w1 = 3.0 * u * u * t;
    let w2 = 3.0 * u * t * t;
    let w3 = t * t * t;
    [
        p0[0] * w0 + p1[0] * w1 + p2[0] * w2 + p3[0] * w3,
        p0[1] * w0 + p1[1] * w1 + p2[1] * w2 + p3[1] * w3,
    ]
}

/// Samples the bezier route into a polyline (no extra control rings are
/// introduced; the curve is the authored geometry, not a subdivided wall).
/// A closed route wraps the last span back to the first control point.
pub(crate) fn sample_curve(route: &[CurvePoint], closed: bool) -> Vec<[f32; 2]> {
    if route.is_empty() {
        return Vec::new();
    }
    if route.len() == 1 {
        return vec![route[0].point];
    }
    let spans = if closed { route.len() } else { route.len() - 1 };
    let mut sampled = Vec::with_capacity(spans * 12 + 1);
    for span in 0..spans {
        let a = route[span];
        let b = route[(span + 1) % route.len()];
        for step in 0..12 {
            let t = step as f32 / 12.0;
            sampled.push(bezier(a, b, t));
        }
    }
    if closed {
        sampled.push(route[0].point);
    } else {
        sampled.push(route[route.len() - 1].point);
    }
    sampled
}

/// Wall volume from the evaluated swept solid (length x thickness x height).
pub(crate) fn wall_volume(wall: &WallPlan) -> f32 {
    let sampled = sample_curve(&wall.route, wall.closed);
    if sampled.len() < 2 {
        return 0.0;
    }
    let length: f32 = sampled.windows(2).map(|pair| dist2(pair[0], pair[1])).sum();
    length * wall.thickness.max(MIN_THICKNESS) * wall.height.max(MIN_HEIGHT)
}

/// Filled solid wall (stage 3 only). Adjacent cross-sections share a mitered
/// profile so consecutive segments connect edge-to-edge without gaps or
/// overlaps at bends.
fn build_wall_fill(mesh: &mut FlatMesh, wall: &WallPlan, map: &HeightMap) {
    if wall.stage < 3 {
        return;
    }
    let sampled = sample_curve(&wall.route, wall.closed);
    if sampled.len() < 2 {
        return;
    }
    let closed =
        wall.closed && sampled.len() > 3 && dist2(sampled[0], *sampled.last().unwrap()) < 1e-6;
    let points: &[[f32; 2]] = if closed {
        &sampled[..sampled.len() - 1]
    } else {
        &sampled
    };
    let count = points.len();
    if count < 2 {
        return;
    }
    let half = wall.thickness.max(MIN_THICKNESS) * 0.5;
    let height = wall.height.max(MIN_HEIGHT);
    let unit = |a: [f32; 2], b: [f32; 2]| -> Option<Vec2> {
        let dir = Vec2::new(b[0] - a[0], b[1] - a[1]);
        (dir.length() > 1e-4).then(|| dir.normalize())
    };
    let mut profiles: Vec<(Vec3, Vec3, Vec3, Vec3)> = Vec::with_capacity(count);
    for index in 0..count {
        let point = points[index];
        let prev = if index > 0 {
            Some(points[index - 1])
        } else if closed {
            Some(points[count - 1])
        } else {
            None
        };
        let next = if index + 1 < count {
            Some(points[index + 1])
        } else if closed {
            Some(points[0])
        } else {
            None
        };
        let prev_dir = prev.and_then(|p| unit(p, point));
        let next_dir = next.and_then(|q| unit(point, q));
        let tangent = match (prev_dir, next_dir) {
            (Some(a), Some(b)) => (a + b).try_normalize().unwrap_or(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        let side_for = |dir: Vec2| Vec2::new(-dir.y, dir.x);
        let prev_side = side_for(prev_dir.unwrap_or(tangent));
        let next_side = side_for(next_dir.unwrap_or(tangent));
        let average_side = (prev_side + next_side).try_normalize().unwrap_or(next_side);
        let denominator = average_side.dot(prev_side).max(0.4);
        let offset = average_side * (half / denominator);
        let lx = point[0] + offset.x;
        let lz = point[1] + offset.y;
        let rx = point[0] - offset.x;
        let rz = point[1] - offset.y;
        let top = map.height_at(point[0], point[1]) + height;
        profiles.push((
            Vec3::new(lx, map.height_at(lx, lz), lz),
            Vec3::new(rx, map.height_at(rx, rz), rz),
            Vec3::new(lx, top, lz),
            Vec3::new(rx, top, rz),
        ));
    }
    if profiles.len() != count {
        return;
    }
    let segment_count = if closed { count } else { count - 1 };
    for segment in 0..segment_count {
        let i = segment;
        let j = (segment + 1) % count;
        let Some(dir) = unit(points[i], points[j]) else {
            continue;
        };
        let side = Vec3::new(-dir.y, 0.0, dir.x);
        let (a_bl, a_br, a_tl, a_tr) = profiles[i];
        let (b_bl, b_br, b_tl, b_tr) = profiles[j];
        quad(mesh, a_bl, b_bl, b_tl, a_tl, side);
        quad(mesh, a_br, b_br, b_tr, a_tr, -side);
        quad(mesh, a_tl, a_tr, b_tr, b_tl, Vec3::Y);
    }
    if !closed {
        let (s_bl, s_br, s_tl, s_tr) = profiles[0];
        if let Some(dir) = unit(points[0], points[1]) {
            quad(mesh, s_bl, s_br, s_tr, s_tl, Vec3::new(-dir.x, 0.0, -dir.y));
        }
        let (e_bl, e_br, e_tl, e_tr) = profiles[count - 1];
        if let Some(dir) = unit(points[count - 2], points[count - 1]) {
            quad(mesh, e_bl, e_br, e_tr, e_tl, Vec3::new(dir.x, 0.0, dir.y));
        }
    }
}

/// Wireframe for the curve stage (thin ground line) and the frame stage
/// (edges only where faces meet, no automatic subdivision).
fn build_wall_wire(mesh: &mut LineSegments, wall: &WallPlan, map: &HeightMap) {
    if wall.stage > 2 {
        return;
    }
    let sampled = sample_curve(&wall.route, wall.closed);
    if sampled.is_empty() {
        return;
    }
    // Stage 1 (and the reference line while the frame is being adjusted):
    // the curve itself is a thin ground line following the terrain.
    if wall.stage <= 1 {
        if sampled.len() == 1 {
            let point = sampled[0];
            push_ground_line(
                mesh,
                [point[0] - 0.22, point[1]],
                [point[0] + 0.22, point[1]],
                0.18,
                map,
            );
            push_ground_line(
                mesh,
                [point[0], point[1] - 0.22],
                [point[0], point[1] + 0.22],
                0.18,
                map,
            );
        } else {
            for pair in sampled.windows(2) {
                push_ground_line(mesh, pair[0], pair[1], 0.18, map);
            }
        }
    }
    if wall.stage < 1 || sampled.len() < 2 {
        return;
    }
    let half = wall.thickness.max(MIN_THICKNESS) * 0.5;
    let height = wall.height.max(MIN_HEIGHT);
    let left_top: Vec<(Vec3, Vec3)> = sampled
        .iter()
        .map(|p| {
            let dir = curve_direction(&sampled, p);
            let n = Vec2::new(-dir.y, dir.x) * half;
            let lx = p[0] + n.x;
            let lz = p[1] + n.y;
            let rx = p[0] - n.x;
            let rz = p[1] - n.y;
            (
                Vec3::new(lx, map.height_at(lx, lz), lz),
                Vec3::new(rx, map.height_at(rx, rz), rz),
            )
        })
        .collect();
    let top_y = |p: [f32; 2]| map.height_at(p[0], p[1]) + height;
    // Longitudinal edges: top-left, top-right, bottom-left, bottom-right.
    for i in 0..left_top.len().saturating_sub(1) {
        let (al, ar) = left_top[i];
        let (bl, br) = left_top[i + 1];
        let atl = Vec3::new(al.x, top_y(sampled[i]), al.z);
        let atr = Vec3::new(ar.x, top_y(sampled[i]), ar.z);
        let btl = Vec3::new(bl.x, top_y(sampled[i + 1]), bl.z);
        let btr = Vec3::new(br.x, top_y(sampled[i + 1]), br.z);
        push_box_edge(mesh, al, bl, WIRE_WIDTH);
        push_box_edge(mesh, ar, br, WIRE_WIDTH);
        push_box_edge(mesh, atl, btl, WIRE_WIDTH);
        push_box_edge(mesh, atr, btr, WIRE_WIDTH);
    }
    // Cross-section edges only at face boundaries: the route endpoints and
    // the authored control points (no automatic rings between them).
    let mut boundary_indices = vec![0usize, sampled.len() - 1];
    for control in 1..wall.route.len() {
        boundary_indices.push((control * 12).min(sampled.len() - 1));
    }
    boundary_indices.sort_unstable();
    boundary_indices.dedup();
    for index in boundary_indices {
        let (left, right) = left_top[index];
        let top = top_y(sampled[index]);
        let tl = Vec3::new(left.x, top, left.z);
        let tr = Vec3::new(right.x, top, right.z);
        push_box_edge(mesh, left, tl, WIRE_WIDTH);
        push_box_edge(mesh, right, tr, WIRE_WIDTH);
        push_box_edge(mesh, left, right, WIRE_WIDTH);
        push_box_edge(mesh, tl, tr, WIRE_WIDTH);
    }
}

fn curve_direction(sampled: &[[f32; 2]], p: &[f32; 2]) -> Vec2 {
    let count = sampled.len();
    for (index, sample) in sampled.iter().enumerate() {
        if sample == p {
            let a = sampled[index.saturating_sub(1)];
            let b = sampled[(index + 1).min(count - 1)];
            let dir = Vec2::new(b[0] - a[0], b[1] - a[1]);
            if dir.length() > 1e-5 {
                return dir.normalize();
            }
        }
    }
    Vec2::X
}

const WIRE_WIDTH: f32 = 0.07;
const HOUSE_SHELL: f32 = 0.3;

/// House wireframes: stage 1 thin ground outlines, stage 2/3 vertical frame
/// edges, stage 4 (hollow) adds the inner cavity frame. Edges only where
/// faces meet; faces have no interior grid lines.
fn build_house_wire(mesh: &mut LineSegments, house: &HousePlan, map: &HeightMap) {
    for foundation in &house.foundations {
        let outline = foundation_outline(foundation);
        if outline.len() < 3 {
            continue;
        }
        let base = map.height_at(foundation.center[0], foundation.center[1]);
        if house.stage == 0 {
            for index in 0..outline.len() {
                let p = outline[index];
                let q = outline[(index + 1) % outline.len()];
                push_ground_line(mesh, p, q, 0.14, map);
            }
            continue;
        }
        let height = house.height.max(MIN_HEIGHT);
        let top = base + height;
        let height_at = |p: [f32; 2]| map.height_at(p[0], p[1]);
        for index in 0..outline.len() {
            let p = outline[index];
            let q = outline[(index + 1) % outline.len()];
            let pb = Vec3::new(p[0], height_at(p).min(top), p[1]);
            let qb = Vec3::new(q[0], height_at(q).min(top), q[1]);
            let pt = Vec3::new(p[0], top, p[1]);
            let qt = Vec3::new(q[0], top, q[1]);
            push_box_edge(mesh, pb, qb, WIRE_WIDTH);
            push_box_edge(mesh, pt, qt, WIRE_WIDTH);
            push_box_edge(mesh, pb, pt, WIRE_WIDTH);
        }
        if house.stage >= 3 {
            let inner = inset_foundation(foundation, HOUSE_SHELL);
            let inner_outline = foundation_outline(&inner);
            let inner_bottom = base + HOUSE_SHELL;
            let inner_top = base + height - HOUSE_SHELL;
            if inner_top > inner_bottom && inner_outline.len() >= 3 {
                for index in 0..inner_outline.len() {
                    let p = inner_outline[index];
                    let q = inner_outline[(index + 1) % inner_outline.len()];
                    let pb = Vec3::new(p[0], inner_bottom, p[1]);
                    let qb = Vec3::new(q[0], inner_bottom, q[1]);
                    let pt = Vec3::new(p[0], inner_top, p[1]);
                    let qt = Vec3::new(q[0], inner_top, q[1]);
                    push_box_edge(mesh, pb, qb, WIRE_WIDTH);
                    push_box_edge(mesh, pt, qt, WIRE_WIDTH);
                    push_box_edge(mesh, pb, pt, WIRE_WIDTH);
                }
            }
        }
    }
    for (index, a) in house.foundations.iter().enumerate() {
        for b in house.foundations.iter().skip(index + 1) {
            if a.partition
                && b.partition
                && foundations_adjacent(a, b)
                && let Some((p, q)) = partition_segment(a, b)
            {
                let y0 = map.height_at(p.x, p.y) + 0.16;
                let y1 = map.height_at(q.x, q.y) + 0.16;
                let v = |point: Vec2, y: f32| Vec3::new(point.x, y, point.y);
                push_box_edge(mesh, v(p, y0), v(q, y1), WIRE_WIDTH);
                if house.stage >= 1 {
                    let top = map.height_at(
                        (a.center[0] + b.center[0]) * 0.5,
                        (a.center[1] + b.center[1]) * 0.5,
                    ) + house.height.max(MIN_HEIGHT);
                    let tp = v(p, top);
                    let tq = v(q, top);
                    push_box_edge(mesh, tp, tq, WIRE_WIDTH);
                    push_box_edge(mesh, v(p, y0), tp, WIRE_WIDTH);
                    push_box_edge(mesh, v(q, y1), tq, WIRE_WIDTH);
                }
            }
        }
    }
}

fn inset_foundation(foundation: &Foundation, inset: f32) -> Foundation {
    let mut inner = foundation.clone();
    inner.half = [
        (foundation.half[0] - inset).max(0.05),
        (foundation.half[1] - inset).max(0.05),
    ];
    inner
}

fn partition_segment(a: &Foundation, b: &Foundation) -> Option<(Vec2, Vec2)> {
    let (a_min, a_max) = foundation_aabb(a);
    let (b_min, b_max) = foundation_aabb(b);
    let dx = b.center[0] - a.center[0];
    let dz = b.center[1] - a.center[1];
    if dx.abs() >= dz.abs() {
        let x = if dx >= 0.0 {
            (a_max[0] + b_min[0]) * 0.5
        } else {
            (a_min[0] + b_max[0]) * 0.5
        };
        let z0 = a_min[1].max(b_min[1]);
        let z1 = a_max[1].min(b_max[1]);
        (z1 - z0 > 0.2).then_some((Vec2::new(x, z0), Vec2::new(x, z1)))
    } else {
        let z = if dz >= 0.0 {
            (a_max[1] + b_min[1]) * 0.5
        } else {
            (a_min[1] + b_max[1]) * 0.5
        };
        let x0 = a_min[0].max(b_min[0]);
        let x1 = a_max[0].min(b_max[0]);
        (x1 - x0 > 0.2).then_some((Vec2::new(x0, z), Vec2::new(x1, z)))
    }
}

fn push_ground_line(mesh: &mut LineSegments, a: [f32; 2], b: [f32; 2], lift: f32, map: &HeightMap) {
    let dir = Vec2::new(b[0] - a[0], b[1] - a[1]);
    let length = dir.length();
    if length < 1e-4 {
        return;
    }
    let steps = (length / 0.5).ceil().max(1.0) as usize;
    let v = |p: Vec2| Vec3::new(p.x, map.height_at(p.x, p.y) + lift, p.y);
    for step in 0..steps {
        let t0 = step as f32 / steps as f32;
        let t1 = (step + 1) as f32 / steps as f32;
        let p0 = Vec2::new(a[0], a[1]) + dir * t0;
        let p1 = Vec2::new(a[0], a[1]) + dir * t1;
        mesh.push(v(p0), v(p1));
    }
}

fn push_box_edge(mesh: &mut LineSegments, a: Vec3, b: Vec3, _width: f32) {
    mesh.push(a, b);
}

fn build_ground_box_wire(mesh: &mut LineSegments, box_state: Option<GroundBox>, map: &HeightMap) {
    let Some(box_state) = box_state else {
        return;
    };
    let min_x = box_state.start[0].min(box_state.end[0]);
    let max_x = box_state.start[0].max(box_state.end[0]);
    let min_z = box_state.start[1].min(box_state.end[1]);
    let max_z = box_state.start[1].max(box_state.end[1]);
    if max_x - min_x < 0.05 && max_z - min_z < 0.05 {
        return;
    }
    let corners = [
        [min_x, min_z],
        [max_x, min_z],
        [max_x, max_z],
        [min_x, max_z],
    ];
    for index in 0..4 {
        let a = corners[index];
        let b = corners[(index + 1) % 4];
        push_ground_line(mesh, a, b, 0.16, map);
    }
}

fn build_cursor_cross(mesh: &mut LineSegments, cursor: Option<[f32; 2]>, map: &HeightMap) {
    let Some(center) = cursor else {
        return;
    };
    let arm = 0.34;
    push_ground_line(
        mesh,
        [center[0] - arm, center[1]],
        [center[0] + arm, center[1]],
        0.14,
        map,
    );
    push_ground_line(
        mesh,
        [center[0], center[1] - arm],
        [center[0], center[1] + arm],
        0.14,
        map,
    );
}

fn build_influence_ring(mesh: &mut LineSegments, selection: &TerrainEdit, map: &HeightMap) {
    let segments = 64;
    let radius = selection.radius as f32;
    let point = |angle: f32| -> [f32; 2] {
        [
            selection.point[0] + angle.cos() * radius,
            selection.point[1] + angle.sin() * radius,
        ]
    };
    for index in 0..segments {
        let a0 = index as f32 / segments as f32 * TAU;
        let a1 = (index + 1) as f32 / segments as f32 * TAU;
        push_ground_line(mesh, point(a0), point(a1), 0.3, map);
    }
}

fn foundation_outline(foundation: &Foundation) -> Vec<[f32; 2]> {
    let (sin, cos) = foundation.rotation.sin_cos();
    let cx = foundation.center[0];
    let cz = foundation.center[1];
    let hx = foundation.half[0];
    let hz = foundation.half[1];
    let rot = |x: f32, z: f32| [cx + x * cos - z * sin, cz + x * sin + z * cos];
    match foundation.shape {
        FoundationShape::Square => vec![rot(-hx, -hz), rot(hx, -hz), rot(hx, hz), rot(-hx, hz)],
        FoundationShape::Circle => (0..20)
            .map(|index| {
                let angle = index as f32 / 20.0 * TAU;
                rot(hx * angle.cos(), hz * angle.sin())
            })
            .collect(),
        FoundationShape::Polygon => (0..6)
            .map(|index| {
                let angle = index as f32 / 6.0 * TAU + PI * 0.5;
                rot(hx * angle.cos(), hz * angle.sin())
            })
            .collect(),
    }
}

fn foundation_aabb(foundation: &Foundation) -> ([f32; 2], [f32; 2]) {
    let outline = foundation_outline(foundation);
    let mut min = [f32::MAX, f32::MAX];
    let mut max = [f32::MIN, f32::MIN];
    for point in outline {
        min[0] = min[0].min(point[0]);
        min[1] = min[1].min(point[1]);
        max[0] = max[0].max(point[0]);
        max[1] = max[1].max(point[1]);
    }
    (min, max)
}

fn aabb_gap(a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2])) -> f32 {
    let gap_x = (a.0[0] - b.1[0]).max(b.0[0] - a.1[0]);
    let gap_y = (a.0[1] - b.1[1]).max(b.0[1] - a.1[1]);
    gap_x.max(gap_y).max(0.0)
}

pub(crate) fn foundations_adjacent(a: &Foundation, b: &Foundation) -> bool {
    aabb_gap(foundation_aabb(a), foundation_aabb(b)) <= 0.75
}

/// Maps a world point into a foundation's local rotated/scaled frame and
/// tests whether it lies inside the outline.
pub(crate) fn point_in_foundation(foundation: &Foundation, point: [f32; 2]) -> bool {
    let (sin, cos) = foundation.rotation.sin_cos();
    let dx = point[0] - foundation.center[0];
    let dz = point[1] - foundation.center[1];
    let local_x = dx * cos + dz * sin;
    let local_z = -dx * sin + dz * cos;
    match foundation.shape {
        FoundationShape::Square => {
            local_x.abs() <= foundation.half[0] && local_z.abs() <= foundation.half[1]
        }
        FoundationShape::Circle | FoundationShape::Polygon => {
            let nx = local_x / foundation.half[0].max(1e-3);
            let nz = local_z / foundation.half[1].max(1e-3);
            nx * nx + nz * nz <= 1.0
        }
    }
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn point_segment_distance(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len_sq = ab[0] * ab[0] + ab[1] * ab[1];
    if len_sq < 1e-8 {
        return dist2(point, a);
    }
    let t = (((point[0] - a[0]) * ab[0] + (point[1] - a[1]) * ab[1]) / len_sq).clamp(0.0, 1.0);
    let closest = [a[0] + ab[0] * t, a[1] + ab[1] * t];
    dist2(point, closest)
}

fn quad(mesh: &mut FlatMesh, a: Vec3, b: Vec3, c: Vec3, d: Vec3, hint: Vec3) {
    triangle(mesh, a, b, c, hint);
    triangle(mesh, a, c, d, hint);
}

fn triangle(mesh: &mut FlatMesh, a: Vec3, b: Vec3, c: Vec3, hint: Vec3) {
    let normal = (b - a).cross(c - a);
    if normal.length_squared() < 1e-12 {
        return;
    }
    mesh.triangle(a, b, c, hint);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall_state() -> BuildState {
        let mut state = BuildState::default();
        state.open_radial();
        state.choose_category(BuildCategory::Wall);
        state
    }

    #[test]
    fn wall_stages_confirm_adjust_with_locked_units_and_delete_latest() {
        let mut state = wall_state();
        state.select_or_start_wall([0.0, 0.0]);
        state.select_or_start_wall([10.0, 0.0]);
        assert_eq!(state.walls[0].stage, 0);
        assert_eq!(state.walls[0].route.len(), 2);
        state.confirm_stage();
        assert_eq!(state.walls[0].stage, 1);
        state.step_wall_dimensions(3, 4);
        assert!((state.walls[0].thickness - (DEFAULT_THICKNESS + 3.0 * UNIT_STEP)).abs() < 1e-5);
        assert!((state.walls[0].height - (DEFAULT_HEIGHT + 4.0 * UNIT_STEP)).abs() < 1e-5);
        state.step_wall_dimensions(-1000, -1000);
        assert!((state.walls[0].thickness - MIN_THICKNESS).abs() < 1e-5);
        assert!((state.walls[0].height - MIN_HEIGHT).abs() < 1e-5);
        state.confirm_stage();
        assert_eq!(state.walls[0].stage, 2);
        state.confirm_stage();
        assert_eq!(state.walls[0].stage, 3);

        state.cancel_or_exit();
        assert_eq!(state.mode, BuildMode::Wall);
        assert!(state.selected_wall.is_none());
        assert_eq!(state.wall_at([5.0, 0.0]), Some(0));
        state.delete_latest_stage();
        assert_eq!(state.walls[0].stage, 2);
        state.delete_latest_stage();
        assert_eq!(state.walls[0].stage, 1);
        assert_eq!(state.walls[0].thickness, DEFAULT_THICKNESS);
        state.delete_latest_stage();
        assert!(state.walls.is_empty());
    }

    #[test]
    fn curve_handles_bend_the_route_and_wall_volume_is_positive() {
        let mut state = wall_state();
        state.select_or_start_wall([0.0, 0.0]);
        state.select_or_start_wall([10.0, 0.0]);
        let straight = wall_volume(&state.walls[0]);
        assert!(straight > 0.0);
        state.set_last_curve_handle([0.0, 4.0]);
        let bend = sample_curve(&state.walls[0].route, state.walls[0].closed);
        let min_z = bend.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert!(min_z < -1.0, "bezier handle pulls the curve out ({min_z})");
        assert!(wall_volume(&state.walls[0]) >= straight);
        state.confirm_stage();
        state.step_wall_dimensions(1, 0);
        assert!((state.walls[0].thickness - (DEFAULT_THICKNESS + UNIT_STEP)).abs() < 1e-5);
    }

    #[test]
    fn human_scale_units_are_duodecimal_and_wall_defaults_to_face_width() {
        assert_eq!(CUN_PER_CHI, 12);
        assert!((CHI_METERS - 0.30).abs() < 1e-6);
        assert!((CHI_METERS / CUN_METERS - 12.0).abs() < 1e-5);
        assert!(
            (DEFAULT_THICKNESS - 0.15).abs() < 1e-6,
            "six 寸 = face width"
        );
        assert!((DEFAULT_HEIGHT - 3.0).abs() < 1e-6, "ten 尺 = 3 m");
        assert_eq!(format_length(0.15), "6寸 (0.15m)");
        assert_eq!(format_length(0.30), "1尺 (0.30m)");
        assert_eq!(format_length(3.0), "10尺 (3.00m)");
    }

    #[test]
    fn wall_route_can_be_closed_like_a_cyclic_curve() {
        let mut state = wall_state();
        state.select_or_start_wall([0.0, 0.0]);
        state.select_or_start_wall([6.0, 0.0]);
        state.select_or_start_wall([6.0, 6.0]);
        let open_length: f32 = sample_curve(&state.walls[0].route, false)
            .windows(2)
            .map(|pair| dist2(pair[0], pair[1]))
            .sum();
        state.toggle_wall_closed();
        assert!(state.walls[0].closed);
        let closed = sample_curve(&state.walls[0].route, true);
        assert_eq!(closed.first(), closed.last(), "closed route wraps around");
        let closed_length: f32 = closed.windows(2).map(|pair| dist2(pair[0], pair[1])).sum();
        assert!(
            closed_length > open_length + 5.0,
            "closing adds the last span"
        );
        state.toggle_wall_closed();
        assert!(!state.walls[0].closed);
    }

    #[test]
    fn exit_mode_leaves_build_completely_and_select_mode_has_a_ground_box() {
        let mut state = wall_state();
        state.select_or_start_wall([0.0, 0.0]);
        state.select_or_start_wall([4.0, 0.0]);
        assert_eq!(state.mode, BuildMode::Wall);
        state.exit_mode();
        assert_eq!(state.mode, BuildMode::Idle);
        assert!(state.selected_wall.is_none());
        assert_eq!(state.walls.len(), 1, "plan geometry is kept for re-entry");

        state.open_radial();
        state.choose_category(BuildCategory::Select);
        assert_eq!(state.mode, BuildMode::Select);
        state.ground_box = Some(GroundBox {
            start: [1.0, 2.0],
            end: [5.0, 6.0],
            ground_y: 0.0,
        });
        state.cancel_or_exit();
        assert!(state.ground_box.is_none());
        assert_eq!(state.mode, BuildMode::Select);
        state.cancel_or_exit();
        assert_eq!(state.mode, BuildMode::Idle);
    }

    #[test]
    fn terrain_mode_toggles_and_deselects_before_exit() {
        let mut state = BuildState::default();
        assert_eq!(state.mode, BuildMode::Idle);
        state.toggle_terrain();
        assert_eq!(state.mode, BuildMode::Terrain);
        state.terrain = Some(TerrainEdit {
            point: [4.0, 6.0],
            radius: 3.0,
        });
        state.cancel_or_exit();
        assert_eq!(state.mode, BuildMode::Terrain);
        assert!(state.terrain.is_none());
        state.cancel_or_exit();
        assert_eq!(state.mode, BuildMode::Idle);
    }

    #[test]
    fn house_foundations_merge_on_adjacent_edges_and_partition_is_deletable() {
        let mut state = BuildState::default();
        state.open_radial();
        state.choose_category(BuildCategory::House);
        state.add_foundation([0.0, 0.0]);
        state.add_foundation([3.9, 0.0]);
        let house = &state.houses[0];
        assert!(foundations_adjacent(
            &house.foundations[0],
            &house.foundations[1]
        ));
        assert!(point_in_foundation(&house.foundations[0], [1.0, 0.5]));
        assert!(state.foundation_at([3.9, 0.0]).is_some());

        state.selected_house = Some(0);
        state.houses[0].selected_foundation = Some(0);
        state.delete_partition();
        assert!(!state.houses[0].foundations[0].partition);
        assert!(state.houses[0].foundations[1].partition);
    }

    #[test]
    fn interior_subdivision_splits_a_foundation_into_two_adjacent_rooms() {
        let mut state = BuildState::default();
        state.open_radial();
        state.choose_category(BuildCategory::House);
        state.add_foundation([0.0, 0.0]);
        assert!(state.subdivide_foundation());
        let house = &state.houses[0];
        assert_eq!(house.foundations.len(), 2);
        assert_eq!(house.foundations[0].half[0], FOUNDATION_HALF * 0.5);
        assert_eq!(house.foundations[1].half[0], FOUNDATION_HALF * 0.5);
        assert!(foundations_adjacent(
            &house.foundations[0],
            &house.foundations[1]
        ));
        assert!(house.foundations[0].partition && house.foundations[1].partition);
    }

    #[test]
    fn house_stages_confirm_and_height_steps_by_unit() {
        let mut state = BuildState::default();
        state.open_radial();
        state.choose_category(BuildCategory::House);
        state.add_foundation([0.0, 0.0]);
        state.confirm_stage();
        assert_eq!(state.houses[0].stage, 1);
        state.step_house_height(2);
        assert!((state.houses[0].height - (DEFAULT_HEIGHT + 2.0 * UNIT_STEP)).abs() < 1e-5);
        state.step_house_height(-1000);
        assert!((state.houses[0].height - MIN_HEIGHT).abs() < 1e-5);
        state.confirm_stage();
        assert_eq!(state.houses[0].stage, 2);
        state.confirm_stage();
        assert_eq!(state.houses[0].stage, 3);
        state.delete_latest_stage();
        assert_eq!(state.houses[0].stage, 2);
        state.delete_latest_stage();
        assert_eq!(state.houses[0].stage, 1);
        assert_eq!(state.houses[0].height, DEFAULT_HEIGHT);
        state.delete_latest_stage();
        assert_eq!(state.houses[0].stage, 0);
        assert!(state.houses[0].foundations.is_empty());
    }
}
