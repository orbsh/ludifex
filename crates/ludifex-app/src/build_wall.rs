//! City-wall build kind. Stages are enum variants so each stage carries only
//! its own data and rendering: Curve → Frame → Volume → Filled.

use bevy::prelude::*;
use ludifex_bevy::CollisionSegment;
use ludifex_world::HeightMap;

use crate::build_kind::{
    BuildKey, BuildKind, BuildPlan, BuiltObstacles, CurvePointInput, DEFAULT_HEIGHT,
    DEFAULT_THICKNESS, DecorationInput, DeleteOutcome, LineSegments, MAX_HEIGHT, MAX_THICKNESS,
    MIN_HEIGHT, MIN_THICKNESS, PointerCtx, STEP_PIXELS, StagedBuildingInputs, WIRE_WIDTH, dist2,
    format_length, point_segment_distance, push_box_edge, push_ground_line, quad, snap_steps,
};
use crate::lowpoly::FlatMesh;

#[derive(Debug, Clone, Copy)]
pub(crate) struct CurvePoint {
    pub point: [f32; 2],
    /// Symmetric bezier tangent pulled out of the control point by click-drag.
    pub handle: [f32; 2],
}

#[derive(Debug, Clone)]
pub(crate) enum WallStage {
    /// Stage 0: drawing the ground bezier curve.
    Curve {
        route: Vec<CurvePoint>,
        closed: bool,
        /// Ground-space grab point while dragging the last curve handle.
        grab_offset: Option<[f32; 2]>,
    },
    /// Stage 1: curve confirmed, wheel/mouse adjust thickness and height.
    Frame {
        route: Vec<CurvePoint>,
        closed: bool,
        thickness: f32,
        height: f32,
    },
    /// Stage 2: frame confirmed, wireframe with live volume.
    Volume {
        route: Vec<CurvePoint>,
        closed: bool,
        thickness: f32,
        height: f32,
    },
    /// Stage 3: filled solid (no wireframe).
    Filled {
        route: Vec<CurvePoint>,
        closed: bool,
        thickness: f32,
        height: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WallVariant {
    Wall,
    Fence,
}

impl WallVariant {
    pub(crate) fn id(self) -> &'static str {
        match self {
            WallVariant::Wall => "wall",
            WallVariant::Fence => "fence",
        }
    }
    pub(crate) fn title(self) -> &'static str {
        match self {
            WallVariant::Wall => "Wall",
            WallVariant::Fence => "Fence",
        }
    }
    pub(crate) fn default_thickness(self) -> f32 {
        match self {
            WallVariant::Wall => DEFAULT_THICKNESS,
            WallVariant::Fence => 2.0 * crate::build_kind::CUN_METERS,
        }
    }
    pub(crate) fn default_height(self) -> f32 {
        match self {
            WallVariant::Wall => DEFAULT_HEIGHT,
            WallVariant::Fence => 4.0 * crate::build_kind::CHI_METERS,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WallPlan {
    pub stage: WallStage,
    pub variant: WallVariant,
}

impl WallPlan {
    pub(crate) fn new() -> Self {
        Self::with_variant(WallVariant::Wall)
    }

    pub(crate) fn fence() -> Self {
        Self::with_variant(WallVariant::Fence)
    }

    pub(crate) fn with_variant(variant: WallVariant) -> Self {
        Self {
            stage: WallStage::Curve {
                route: Vec::new(),
                closed: false,
                grab_offset: None,
            },
            variant,
        }
    }

    pub(crate) fn route(&self) -> &[CurvePoint] {
        match &self.stage {
            WallStage::Curve { route, .. }
            | WallStage::Frame { route, .. }
            | WallStage::Volume { route, .. }
            | WallStage::Filled { route, .. } => route,
        }
    }

    pub(crate) fn closed(&self) -> bool {
        match &self.stage {
            WallStage::Curve { closed, .. }
            | WallStage::Frame { closed, .. }
            | WallStage::Volume { closed, .. }
            | WallStage::Filled { closed, .. } => *closed,
        }
    }

    pub(crate) fn dimensions(&self) -> Option<(f32, f32)> {
        match &self.stage {
            WallStage::Frame {
                thickness, height, ..
            }
            | WallStage::Volume {
                thickness, height, ..
            }
            | WallStage::Filled {
                thickness, height, ..
            } => Some((*thickness, *height)),
            WallStage::Curve { .. } => None,
        }
    }

    pub(crate) fn step_dimensions(&mut self, x_steps: i32, y_steps: i32) -> bool {
        let WallStage::Frame {
            thickness, height, ..
        } = &mut self.stage
        else {
            return false;
        };
        let mut changed = false;
        if x_steps != 0 {
            let next = snap_steps(*thickness, x_steps, MIN_THICKNESS, MAX_THICKNESS);
            if next != *thickness {
                *thickness = next;
                changed = true;
            }
        }
        if y_steps != 0 {
            let next = snap_steps(*height, y_steps, MIN_HEIGHT, MAX_HEIGHT);
            if next != *height {
                *height = next;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn volume(&self) -> f32 {
        let (thickness, height) = self
            .dimensions()
            .unwrap_or((DEFAULT_THICKNESS, DEFAULT_HEIGHT));
        let sampled = sample_curve(self.route(), self.closed());
        if sampled.len() < 2 {
            return 0.0;
        }
        let length: f32 = sampled.windows(2).map(|pair| dist2(pair[0], pair[1])).sum();
        length * thickness.max(MIN_THICKNESS) * height.max(MIN_HEIGHT)
    }
}

pub(crate) struct WallKind;

impl BuildKind for WallKind {
    fn id(&self) -> &'static str {
        "wall"
    }
    fn label(&self) -> &'static str {
        "Wall"
    }
    fn create_plan(&self) -> Box<dyn BuildPlan> {
        Box::new(WallPlan::new())
    }
}

pub(crate) struct FenceKind;

impl BuildKind for FenceKind {
    fn id(&self) -> &'static str {
        "fence"
    }
    fn label(&self) -> &'static str {
        "Fence"
    }
    fn create_plan(&self) -> Box<dyn BuildPlan> {
        Box::new(WallPlan::fence())
    }
}

impl BuildPlan for WallPlan {
    fn kind_id(&self) -> &'static str {
        self.variant.id()
    }

    fn stage(&self) -> u8 {
        match self.stage {
            WallStage::Curve { .. } => 0,
            WallStage::Frame { .. } => 1,
            WallStage::Volume { .. } => 2,
            WallStage::Filled { .. } => 3,
        }
    }

    fn confirm(&mut self) -> bool {
        match std::mem::replace(
            &mut self.stage,
            WallStage::Curve {
                route: Vec::new(),
                closed: false,
                grab_offset: None,
            },
        ) {
            WallStage::Curve {
                route,
                closed,
                grab_offset: _,
            } => {
                if route.len() >= 2 {
                    self.stage = WallStage::Frame {
                        route,
                        closed,
                        thickness: self.variant.default_thickness(),
                        height: self.variant.default_height(),
                    };
                    true
                } else {
                    self.stage = WallStage::Curve {
                        route,
                        closed,
                        grab_offset: None,
                    };
                    false
                }
            }
            WallStage::Frame {
                route,
                closed,
                thickness,
                height,
            } => {
                self.stage = WallStage::Volume {
                    route,
                    closed,
                    thickness,
                    height,
                };
                true
            }
            WallStage::Volume {
                route,
                closed,
                thickness,
                height,
            } => {
                self.stage = WallStage::Filled {
                    route,
                    closed,
                    thickness,
                    height,
                };
                true
            }
            WallStage::Filled {
                route,
                closed,
                thickness,
                height,
            } => {
                self.stage = WallStage::Filled {
                    route,
                    closed,
                    thickness,
                    height,
                };
                false
            }
        }
    }

    fn delete_latest(&mut self) -> DeleteOutcome {
        match std::mem::replace(
            &mut self.stage,
            WallStage::Curve {
                route: Vec::new(),
                closed: false,
                grab_offset: None,
            },
        ) {
            WallStage::Filled {
                route,
                closed,
                thickness,
                height,
            } => {
                self.stage = WallStage::Volume {
                    route,
                    closed,
                    thickness,
                    height,
                };
                DeleteOutcome::Changed
            }
            WallStage::Volume {
                route,
                closed,
                thickness: _,
                height: _,
            } => {
                self.stage = WallStage::Frame {
                    route,
                    closed,
                    thickness: self.variant.default_thickness(),
                    height: self.variant.default_height(),
                };
                DeleteOutcome::Changed
            }
            WallStage::Frame { .. } => DeleteOutcome::Remove,
            WallStage::Curve {
                mut route,
                closed,
                grab_offset: _,
            } => {
                route.pop();
                if route.is_empty() {
                    DeleteOutcome::Remove
                } else {
                    self.stage = WallStage::Curve {
                        route,
                        closed,
                        grab_offset: None,
                    };
                    DeleteOutcome::Changed
                }
            }
        }
    }

    fn should_discard_on_cancel(&self) -> bool {
        matches!(&self.stage, WallStage::Curve { route, .. } if route.len() < 2)
    }

    fn key(&mut self, key: BuildKey) -> bool {
        if key != BuildKey::ToggleClosed {
            return false;
        }
        if let WallStage::Curve { route, closed, .. } = &mut self.stage
            && route.len() >= 3
        {
            *closed = !*closed;
            return true;
        }
        false
    }

    fn hit_test(&self, point: [f32; 2], _map: &HeightMap) -> bool {
        let thickness = self
            .dimensions()
            .map(|(thickness, _)| thickness)
            .unwrap_or(self.variant.default_thickness());
        let threshold = (thickness * 0.75).max(1.2);
        let sampled = sample_curve(self.route(), self.closed());
        if sampled.is_empty() {
            return false;
        }
        let distance = if sampled.len() == 1 {
            dist2(point, sampled[0])
        } else {
            sampled
                .windows(2)
                .map(|pair| point_segment_distance(point, pair[0], pair[1]))
                .fold(f32::MAX, f32::min)
        };
        distance <= threshold
    }

    fn pre_click(&mut self, ctx: &mut PointerCtx<'_>) -> bool {
        if !ctx.left_pressed {
            return false;
        }
        let Some(point) = ctx.point else {
            return false;
        };
        if let WallStage::Curve { route, closed, .. } = &mut self.stage
            && route.len() >= 3
            && dist2(point, route[0].point) <= 0.6 * 0.6
        {
            *closed = !*closed;
            return true;
        }
        false
    }

    fn pointer(&mut self, ctx: &mut PointerCtx<'_>) -> bool {
        let mut changed = false;
        match &mut self.stage {
            WallStage::Curve {
                route,
                closed: _,
                grab_offset,
            } => {
                if ctx.left_pressed
                    && let Some(point) = ctx.point
                {
                    route.push(CurvePoint {
                        point,
                        handle: [0.0, 0.0],
                    });
                    *grab_offset = Some(point);
                    ctx.accum_y = 0.0;
                    ctx.accum_wheel = 0.0;
                    changed = true;
                }
                if ctx.left_released {
                    *grab_offset = None;
                }
                if ctx.left_held
                    && let Some(grab) = *grab_offset
                    && let Some(cursor) = ctx.cursor
                    && let Some(point) = (ctx.ground_at)(cursor)
                    && let Some(last) = route.last_mut()
                {
                    let handle = [point[0] - grab[0], point[1] - grab[1]];
                    if last.handle != handle {
                        last.handle = handle;
                        changed = true;
                    }
                }
            }
            WallStage::Frame { .. } => {
                ctx.accum_y -= ctx.mdy;
                ctx.accum_wheel += ctx.wheel;
                let sy = (ctx.accum_y / STEP_PIXELS).trunc() as i32;
                let sw = ctx.accum_wheel.trunc() as i32;
                if sw != 0 || sy != 0 {
                    if self.step_dimensions(sw, sy) {
                        changed = true;
                    }
                    ctx.accum_y -= sy as f32 * STEP_PIXELS;
                    ctx.accum_wheel -= sw as f32;
                }
            }
            WallStage::Volume { .. } | WallStage::Filled { .. } => {}
        }
        changed
    }

    fn wire(&self, out: &mut LineSegments, map: &HeightMap) {
        match &self.stage {
            WallStage::Curve { route, closed, .. } => {
                let sampled = sample_curve(route, *closed);
                if sampled.is_empty() {
                    return;
                }
                if sampled.len() == 1 {
                    let point = sampled[0];
                    push_ground_line(
                        out,
                        [point[0] - 0.22, point[1]],
                        [point[0] + 0.22, point[1]],
                        0.18,
                        map,
                    );
                    push_ground_line(
                        out,
                        [point[0], point[1] - 0.22],
                        [point[0], point[1] + 0.22],
                        0.18,
                        map,
                    );
                } else {
                    for pair in sampled.windows(2) {
                        push_ground_line(out, pair[0], pair[1], 0.18, map);
                    }
                }
            }
            WallStage::Frame {
                route,
                closed,
                thickness,
                height,
            }
            | WallStage::Volume {
                route,
                closed,
                thickness,
                height,
            } => {
                build_wall_frame_wire(out, route, *closed, *thickness, *height, map);
            }
            WallStage::Filled { .. } => {}
        }
    }

    fn fill(&self, out: &mut FlatMesh, map: &HeightMap) {
        if let WallStage::Filled {
            route,
            closed,
            thickness,
            height,
        } = &self.stage
        {
            build_wall_solid(out, route, *closed, *thickness, *height, map);
        }
    }

    fn obstacles(&self, out: &mut BuiltObstacles, map: &HeightMap) {
        let Some((thickness, height)) = self.dimensions() else {
            return;
        };
        let sampled = sample_curve(self.route(), self.closed());
        if sampled.len() < 2 {
            return;
        }
        let radius = thickness.max(MIN_THICKNESS) * 0.5;
        let height = height.max(MIN_HEIGHT);
        for pair in sampled.windows(2) {
            let mid = [
                (pair[0][0] + pair[1][0]) * 0.5,
                (pair[0][1] + pair[1][1]) * 0.5,
            ];
            let bottom = map.height_at(mid[0], mid[1]);
            out.segments.push(CollisionSegment {
                a: pair[0],
                b: pair[1],
                radius,
                bottom,
                top: bottom + height,
            });
        }
    }

    fn prompt(&self) -> String {
        let title = self.variant.title();
        match &self.stage {
            WallStage::Curve { route, closed, .. } => format!(
                "{title} stage 1 curve: click ground adds control point, hold-drag sets curve handle ({} points{})  click first point / C {}  Enter finish  Backspace undo  Esc exit",
                route.len(),
                if *closed { ", closed" } else { "" },
                if *closed { "open" } else { "close" },
            ),
            WallStage::Frame {
                thickness, height, ..
            } => format!(
                "{title} stage 2 frame: wheel thickness {} (up thickens), mouse up/down height {}  volume {:.1} m3  Enter confirm frame  Del undo  Esc deselect",
                format_length(*thickness),
                format_length(*height),
                self.volume()
            ),
            WallStage::Volume { .. } => format!(
                "{title} stage 3 fill: frame volume {:.1} m3  Enter fill (material debt allowed)  Del undo stage  Esc deselect",
                self.volume()
            ),
            WallStage::Filled { .. } => format!(
                "{title} filled: volume {:.1} m3  Del undo fill  Esc deselect",
                self.volume()
            ),
        }
    }

    fn banner(&self) -> String {
        format!(
            "BUILD MODE · {} — Esc/B exit",
            self.variant.title().to_uppercase()
        )
    }

    fn hints(&self) -> Vec<(&'static str, String)> {
        let mut hints = Vec::new();
        match &self.stage {
            WallStage::Curve { route, closed, .. } => {
                hints.push(("Click", "Add control point".to_string()));
                hints.push(("Drag", "Pull curve handle".to_string()));
                hints.push((
                    "C",
                    if *closed {
                        "Open curve".to_string()
                    } else {
                        "Close curve".to_string()
                    },
                ));
                hints.push(("Enter", "Finish curve".to_string()));
                hints.push(("Backspace", "Undo point".to_string()));
                let _ = route;
            }
            WallStage::Frame {
                thickness, height, ..
            } => {
                hints.push((
                    "Wheel",
                    format!("Thickness (up) {}", format_length(*thickness)),
                ));
                hints.push(("Mouse ↕", format!("Height {}", format_length(*height))));
                hints.push(("Enter", "Confirm frame".to_string()));
                hints.push(("Del", "Undo stage".to_string()));
            }
            WallStage::Volume { .. } => {
                hints.push(("Enter", "Fill material".to_string()));
                hints.push(("Del", "Undo stage".to_string()));
            }
            WallStage::Filled { .. } => {
                hints.push(("Del", "Undo fill".to_string()));
            }
        }
        hints
    }

    fn staged_data(&self) -> Option<StagedBuildingInputs> {
        let (route, closed, thickness, height, stage, fill_progress) = match &self.stage {
            WallStage::Curve {
                route,
                closed,
                grab_offset: _,
            } => (route, *closed, 0.0, 0.0, 0, 0.0),
            WallStage::Frame {
                route,
                closed,
                thickness,
                height,
            } => (route, *closed, *thickness, *height, 1, 0.0),
            WallStage::Volume {
                route,
                closed,
                thickness,
                height,
            } => (route, *closed, *thickness, *height, 2, 0.0),
            WallStage::Filled {
                route,
                closed,
                thickness,
                height,
            } => (route, *closed, *thickness, *height, 3, 1.0),
        };
        if stage == 0 && route.len() < 2 {
            return None;
        }
        Some(StagedBuildingInputs {
            kind: self.variant.id().to_string(),
            stage,
            curve: route
                .iter()
                .map(|point| CurvePointInput {
                    point: point.point,
                    handle: point.handle,
                })
                .collect(),
            closed,
            thickness,
            height,
            foundations: Vec::new(),
            decorations: Vec::<DecorationInput>::new(),
            fill_progress,
            ridge_length: 0.0,
        })
    }

    fn restore_staged(&mut self, data: &StagedBuildingInputs) -> bool {
        if data.kind != self.variant.id() || data.curve.len() < 2 {
            return false;
        }
        let route: Vec<CurvePoint> = data
            .curve
            .iter()
            .map(|point| CurvePoint {
                point: point.point,
                handle: point.handle,
            })
            .collect();
        let thickness = if data.thickness > 0.0 {
            data.thickness
        } else {
            self.variant.default_thickness()
        };
        let height = if data.height > 0.0 {
            data.height
        } else {
            self.variant.default_height()
        };
        self.stage = match data.stage {
            0 => WallStage::Curve {
                route,
                closed: data.closed,
                grab_offset: None,
            },
            1 => WallStage::Frame {
                route,
                closed: data.closed,
                thickness,
                height,
            },
            2 => WallStage::Volume {
                route,
                closed: data.closed,
                thickness,
                height,
            },
            _ => WallStage::Filled {
                route,
                closed: data.closed,
                thickness,
                height,
            },
        };
        true
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

pub(crate) fn bezier(a: CurvePoint, b: CurvePoint, t: f32) -> [f32; 2] {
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

/// Samples the bezier route into a polyline; a closed route wraps the last
/// span back to the first control point.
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

fn build_wall_frame_wire(
    mesh: &mut LineSegments,
    route: &[CurvePoint],
    closed: bool,
    thickness: f32,
    height: f32,
    map: &HeightMap,
) {
    let sampled = sample_curve(route, closed);
    if sampled.len() < 2 {
        return;
    }
    let half = thickness.max(MIN_THICKNESS) * 0.5;
    let height = height.max(MIN_HEIGHT);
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
    let mut boundary_indices = vec![0usize, sampled.len() - 1];
    for control in 1..route.len() {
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

fn build_wall_solid(
    mesh: &mut FlatMesh,
    route: &[CurvePoint],
    closed_input: bool,
    thickness: f32,
    height: f32,
    map: &HeightMap,
) {
    let sampled = sample_curve(route, closed_input);
    if sampled.len() < 2 {
        return;
    }
    let closed =
        closed_input && sampled.len() > 3 && dist2(sampled[0], *sampled.last().unwrap()) < 1e-6;
    let points: &[[f32; 2]] = if closed {
        &sampled[..sampled.len() - 1]
    } else {
        &sampled
    };
    let count = points.len();
    if count < 2 {
        return;
    }
    let half = thickness.max(MIN_THICKNESS) * 0.5;
    let height = height.max(MIN_HEIGHT);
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
