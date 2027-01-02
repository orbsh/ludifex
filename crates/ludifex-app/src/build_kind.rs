//! Dynamic build-kind extension mechanism.
//!
//! A [`BuildKind`] is a registered factory for [`BuildPlan`] objects. Build
//! plans are stage-typed (each kind owns an enum whose variants carry only the
//! data and rendering for that stage) and expose all lifecycle, rendering,
//! collision, prompt, handle and pointer hooks through the object-safe
//! [`BuildPlan`] trait. `build.rs` only orchestrates the generic flow; adding a
//! new build kind means registering one [`BuildKind`] implementation.

use std::any::Any;
use std::collections::HashMap;

use bevy::prelude::*;
use ludifex_bevy::{CollisionBox, CollisionCylinder, CollisionSegment};
use ludifex_world::HeightMap;
use serde::{Deserialize, Serialize};

use crate::lowpoly::FlatMesh;

/// Human-scale duodecimal units: 1 尺 = 12 寸 = 0.30 m.
pub(crate) const CHI_METERS: f32 = 0.30;
pub(crate) const CUN_PER_CHI: i32 = 12;
pub(crate) const CUN_METERS: f32 = CHI_METERS / CUN_PER_CHI as f32;
pub(crate) const UNIT_STEP: f32 = CUN_METERS;
pub(crate) const DEFAULT_THICKNESS: f32 = 6.0 * CUN_METERS;
pub(crate) const MIN_THICKNESS: f32 = 2.0 * CUN_METERS;
pub(crate) const MAX_THICKNESS: f32 = 10.0 * CHI_METERS;
pub(crate) const MIN_HEIGHT: f32 = 1.0 * CHI_METERS;
pub(crate) const MAX_HEIGHT: f32 = 100.0 * CHI_METERS;
pub(crate) const DEFAULT_HEIGHT: f32 = 10.0 * CHI_METERS;
pub(crate) const STEP_PIXELS: f32 = 16.0;
pub(crate) const HANDLE_HIT: f32 = 22.0;

pub(crate) fn snap_steps(value: f32, steps: i32, min: f32, max: f32) -> f32 {
    let next = value + steps as f32 * UNIT_STEP;
    next.clamp(min, max)
}

pub(crate) fn format_length(meters: f32) -> String {
    let total_cun = (meters / CUN_METERS).round() as i32;
    let chi = total_cun / CUN_PER_CHI;
    let cun = total_cun % CUN_PER_CHI;
    let human = if chi > 0 && cun > 0 {
        format!("{chi}尺{cun}寸")
    } else if chi > 0 {
        format!("{chi}尺")
    } else {
        format!("{cun}寸")
    };
    format!("{human} ({meters:.2}m)")
}

pub(crate) fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[1] - b[1];
    (dx * dx + dz * dz).sqrt()
}

pub(crate) fn point_segment_distance(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [point[0] - a[0], point[1] - a[1]];
    let len_sq = ab[0] * ab[0] + ab[1] * ab[1];
    if len_sq < 1e-9 {
        return dist2(point, a);
    }
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / len_sq).clamp(0.0, 1.0);
    dist2(point, [a[0] + ab[0] * t, a[1] + ab[1] * t])
}

/// World-space line segments (expanded to pixel-wide quads at mesh build time
/// using the current camera).
#[derive(Default)]
pub(crate) struct LineSegments {
    pub segments: Vec<(Vec3, Vec3)>,
}

impl LineSegments {
    pub(crate) fn push(&mut self, a: Vec3, b: Vec3) {
        if a.distance_squared(b) > 1e-8 {
            self.segments.push((a, b));
        }
    }
}

pub(crate) const WIRE_WIDTH: f32 = 0.07;

pub(crate) fn push_ground_line(
    mesh: &mut LineSegments,
    a: [f32; 2],
    b: [f32; 2],
    lift: f32,
    map: &HeightMap,
) {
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

pub(crate) fn push_box_edge(mesh: &mut LineSegments, a: Vec3, b: Vec3, _width: f32) {
    mesh.push(a, b);
}

pub(crate) fn quad(mesh: &mut FlatMesh, a: Vec3, b: Vec3, c: Vec3, d: Vec3, hint: Vec3) {
    triangle(mesh, a, b, c, hint);
    triangle(mesh, a, c, d, hint);
}

pub(crate) fn triangle(mesh: &mut FlatMesh, a: Vec3, b: Vec3, c: Vec3, hint: Vec3) {
    let normal = (b - a).cross(c - a);
    if normal.length_squared() < 1e-12 {
        return;
    }
    mesh.triangle(a, b, c, hint);
}

/// Collision volumes contributed by all build plans in one pass.
#[derive(Default)]
pub(crate) struct BuiltObstacles {
    pub cylinders: Vec<CollisionCylinder>,
    pub segments: Vec<CollisionSegment>,
    pub boxes: Vec<CollisionBox>,
}

/// Keys routed generically to the selected plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildKey {
    Digit1,
    Digit2,
    Digit3,
    Cycle,
    Subdivide,
    DeletePartition,
    ToggleClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeleteOutcome {
    Unchanged,
    Changed,
    Remove,
}

/// A screen-space handle owned by a build plan (for example house foundation
/// move/squash/rotate spheres).
#[derive(Debug, Clone)]
pub(crate) struct BuildHandleSpec {
    /// Stable id passed back to [`BuildPlan::handle_press`].
    pub id: &'static str,
    pub position: Vec3,
    pub scale: f32,
}

/// Per-frame pointer context handed to build plans. It carries the raw input
/// plus helpers for ground/plane projection so plans stay independent of Bevy
/// camera queries.
pub(crate) struct PointerCtx<'a> {
    pub cursor: Option<Vec2>,
    pub point: Option<[f32; 2]>,
    pub left_pressed: bool,
    pub left_released: bool,
    pub left_held: bool,
    pub mdx: f32,
    pub mdy: f32,
    pub wheel: f32,
    pub map: Option<&'a HeightMap>,
    pub ground_at: &'a dyn Fn(Vec2) -> Option<[f32; 2]>,
    pub plane_at: &'a dyn Fn(Vec2, f32) -> Option<[f32; 2]>,
    pub accum_x: f32,
    pub accum_y: f32,
    pub accum_wheel: f32,
}

impl PointerCtx<'_> {
    pub(crate) fn ground_y(&self, point: [f32; 2]) -> f32 {
        self.map
            .map(|map| map.height_at(point[0], point[1]))
            .unwrap_or(0.0)
    }
}

/// Stage-1 input: one ground-space curve control point with its symmetric
/// tangent handle (position and angle/length are carried by point/handle).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct CurvePointInput {
    pub point: [f32; 2],
    pub handle: [f32; 2],
}

/// Stage-3 decoration input placeholder; decorations are not built yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct DecorationInput {
    pub kind: String,
    pub position: [f32; 3],
    pub yaw: f32,
}

/// House foundation input (outline stage user data).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FoundationInput {
    /// `"square"`, `"circle"` or `"polygon"`.
    pub shape: String,
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub rotation: f32,
    pub partition: bool,
}

/// Persisted user inputs at every build stage (not final node/geometry data).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub(crate) struct StagedBuildingInputs {
    /// Build kind id (`"wall"`, `"house"`, or cabin-style `"cabin"`).
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub stage: u8,
    #[serde(default)]
    pub curve: Vec<CurvePointInput>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub thickness: f32,
    #[serde(default)]
    pub height: f32,
    #[serde(default)]
    pub foundations: Vec<FoundationInput>,
    #[serde(default)]
    pub decorations: Vec<DecorationInput>,
    /// How much material has been filled (0..=1).
    #[serde(default)]
    pub fill_progress: f32,
    /// Tent/roof ridge length along the base length axis (0 = point apex).
    #[serde(default)]
    pub ridge_length: f32,
}

/// One build instance, stage-typed inside its implementation.
pub(crate) trait BuildPlan: Send + Sync {
    fn kind_id(&self) -> &'static str;
    fn stage(&self) -> u8;

    // Lifecycle
    fn confirm(&mut self) -> bool {
        false
    }
    fn delete_latest(&mut self) -> DeleteOutcome {
        DeleteOutcome::Unchanged
    }
    /// Deselecting the plan at this stage should discard it (empty draft).
    fn should_discard_on_cancel(&self) -> bool {
        false
    }
    /// Cancel should mutate the plan and keep it selected (return true) rather
    /// than deselecting/removing it.
    fn clear_on_cancel(&mut self) -> bool {
        false
    }
    /// After a cancel deselects (or discards) this plan, leave the kind mode
    /// entirely instead of staying with no selection.
    fn exit_when_deselected(&self) -> bool {
        false
    }

    // Keys
    fn key(&mut self, _key: BuildKey) -> bool {
        false
    }

    // Pointer
    fn hit_test(&self, _point: [f32; 2], _map: &HeightMap) -> bool {
        false
    }
    fn pre_click(&mut self, _ctx: &mut PointerCtx<'_>) -> bool {
        false
    }
    fn select_click(&mut self, _ctx: &mut PointerCtx<'_>) {}
    fn handle_press(&mut self, _handle: &str, _ctx: &mut PointerCtx<'_>) {}
    fn pointer(&mut self, _ctx: &mut PointerCtx<'_>) -> bool {
        false
    }

    // Presentation / geometry
    fn wire(&self, _out: &mut LineSegments, _map: &HeightMap) {}
    fn fill(&self, _out: &mut FlatMesh, _map: &HeightMap) {}
    fn obstacles(&self, _out: &mut BuiltObstacles, _map: &HeightMap) {}
    fn handles(&self, _map: &HeightMap) -> Vec<BuildHandleSpec> {
        Vec::new()
    }
    fn prompt(&self) -> String {
        String::new()
    }
    fn banner(&self) -> String {
        String::new()
    }
    fn hints(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    /// Export current user inputs at every stage as persisted building data.
    fn staged_data(&self) -> Option<StagedBuildingInputs> {
        None
    }
    /// Restore stage inputs from persisted building data.
    fn restore_staged(&mut self, _data: &StagedBuildingInputs) -> bool {
        false
    }

    #[allow(dead_code)]
    fn as_any(&self) -> &dyn Any;
    #[allow(dead_code)]
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A registered build kind: metadata + plan factory.
pub(crate) trait BuildKind: Send + Sync {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    /// Whether the CAD ground cross is drawn in this kind's mode (false for
    /// arrow-pointer kinds such as ground selection).
    fn ground_pointer(&self) -> bool {
        true
    }
    fn create_plan(&self) -> Box<dyn BuildPlan>;
}

#[derive(Resource, Default)]
pub(crate) struct BuildRegistry {
    order: Vec<&'static str>,
    kinds: HashMap<&'static str, Box<dyn BuildKind>>,
}

impl BuildRegistry {
    pub(crate) fn register(&mut self, kind: Box<dyn BuildKind>) -> Result<(), String> {
        let id = kind.id();
        if self.kinds.contains_key(id) {
            return Err(format!("duplicate build kind id: {id}"));
        }
        self.order.push(id);
        self.kinds.insert(id, kind);
        Ok(())
    }

    pub(crate) fn get(&self, id: &str) -> Option<&dyn BuildKind> {
        self.kinds.get(id).map(|kind| kind.as_ref())
    }

    pub(crate) fn ordered(&self) -> impl Iterator<Item = &dyn BuildKind> {
        self.order
            .iter()
            .filter_map(|id| self.kinds.get(id).map(|kind| kind.as_ref()))
    }

    pub(crate) fn len(&self) -> usize {
        self.order.len()
    }

    /// Kind id for the 1-based radial hotkey index.
    pub(crate) fn id_at(&self, one_based: usize) -> Option<&'static str> {
        self.order.get(one_based.checked_sub(1)?).copied()
    }
}
