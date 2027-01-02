//! Roof build kind (帐篷/屋顶): rectangular base, a ridge whose length ranges
//! from the full base side (gable-like ridge) down to a point (hip apex),
//! adjustable height and thickness. The same base+ridge+height+thickness
//! generator is the reusable roof construction method for later buildings.

use bevy::prelude::*;
use ludifex_bevy::CollisionBox;
use ludifex_world::HeightMap;

use crate::build_kind::{
    BuildKind, BuildPlan, BuiltObstacles, CHI_METERS, DEFAULT_THICKNESS, DeleteOutcome,
    FoundationInput, LineSegments, MAX_HEIGHT, MAX_THICKNESS, MIN_HEIGHT, MIN_THICKNESS,
    PointerCtx, STEP_PIXELS, StagedBuildingInputs, UNIT_STEP, dist2, format_length,
    push_ground_line, quad, snap_steps, triangle,
};
use crate::lowpoly::FlatMesh;

pub(crate) const ROOF_DEFAULT_HEIGHT: f32 = 8.0 * CHI_METERS;
pub(crate) const ROOF_DEFAULT_THICKNESS: f32 = DEFAULT_THICKNESS;
pub(crate) const ROOF_MIN_BASE_SIDE: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RoofBase {
    pub center: [f32; 2],
    pub half: [f32; 2],
}

impl RoofBase {
    pub(crate) fn from_points(a: [f32; 2], b: [f32; 2]) -> Self {
        let min_x = a[0].min(b[0]);
        let max_x = a[0].max(b[0]);
        let min_z = a[1].min(b[1]);
        let max_z = a[1].max(b[1]);
        Self {
            center: [(min_x + max_x) * 0.5, (min_z + max_z) * 0.5],
            half: [
                ((max_x - min_x) * 0.5).max(ROOF_MIN_BASE_SIDE * 0.5),
                ((max_z - min_z) * 0.5).max(ROOF_MIN_BASE_SIDE * 0.5),
            ],
        }
    }

    pub(crate) fn along_x(&self) -> bool {
        self.half[0] >= self.half[1]
    }

    pub(crate) fn length(&self) -> f32 {
        2.0 * self.half[0].max(self.half[1])
    }

    pub(crate) fn width(&self) -> f32 {
        2.0 * self.half[0].min(self.half[1])
    }

    fn contains(&self, point: [f32; 2], margin: f32) -> bool {
        (point[0] - self.center[0]).abs() <= self.half[0] + margin
            && (point[1] - self.center[1]).abs() <= self.half[1] + margin
    }
}

#[derive(Debug, Clone)]
pub(crate) enum RoofStage {
    /// Stage 0: drag the rectangular ground base.
    Base {
        start: Option<[f32; 2]>,
        current: Option<[f32; 2]>,
    },
    /// Stage 1: ridge length (mouse left/right), height (mouse up/down),
    /// thickness (wheel).
    Frame {
        base: RoofBase,
        ridge_length: f32,
        height: f32,
        thickness: f32,
    },
    /// Stage 2: confirmed frame wireframe with live volume.
    Volume {
        base: RoofBase,
        ridge_length: f32,
        height: f32,
        thickness: f32,
    },
    /// Stage 3: filled thick-roof shell.
    Filled {
        base: RoofBase,
        ridge_length: f32,
        height: f32,
        thickness: f32,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct RoofPlan {
    pub stage: RoofStage,
}

impl RoofPlan {
    pub(crate) fn new() -> Self {
        Self {
            stage: RoofStage::Base {
                start: None,
                current: None,
            },
        }
    }

    pub(crate) fn base(&self) -> Option<RoofBase> {
        match &self.stage {
            RoofStage::Base { start, current } => {
                let (start, current) = ((*start)?, (*current)?);
                Some(RoofBase::from_points(start, current))
            }
            RoofStage::Frame { base, .. }
            | RoofStage::Volume { base, .. }
            | RoofStage::Filled { base, .. } => Some(*base),
        }
    }

    pub(crate) fn dimensions(&self) -> Option<(f32, f32, f32)> {
        match &self.stage {
            RoofStage::Frame {
                ridge_length,
                height,
                thickness,
                ..
            }
            | RoofStage::Volume {
                ridge_length,
                height,
                thickness,
                ..
            }
            | RoofStage::Filled {
                ridge_length,
                height,
                thickness,
                ..
            } => Some((*ridge_length, *height, *thickness)),
            RoofStage::Base { .. } => None,
        }
    }

    pub(crate) fn step_dimensions(
        &mut self,
        ridge_steps: i32,
        height_steps: i32,
        thickness_steps: i32,
    ) -> bool {
        let RoofStage::Frame {
            base,
            ridge_length,
            height,
            thickness,
        } = &mut self.stage
        else {
            return false;
        };
        let mut changed = false;
        if ridge_steps != 0 {
            let next = (*ridge_length + ridge_steps as f32 * UNIT_STEP).clamp(0.0, base.length());
            if next != *ridge_length {
                *ridge_length = next;
                changed = true;
            }
        }
        if height_steps != 0 {
            let next = snap_steps(*height, height_steps, MIN_HEIGHT, MAX_HEIGHT);
            if next != *height {
                *height = next;
                changed = true;
            }
        }
        if thickness_steps != 0 {
            let next = snap_steps(*thickness, thickness_steps, MIN_THICKNESS, MAX_THICKNESS);
            if next != *thickness {
                *thickness = next;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn volume(&self) -> f32 {
        let Some(base) = self.base() else {
            return 0.0;
        };
        let (ridge_length, height, _) = self.dimensions().unwrap_or((
            base.length(),
            ROOF_DEFAULT_HEIGHT,
            ROOF_DEFAULT_THICKNESS,
        ));
        // Approximate enclosed roof volume: prism base*height minus the hip
        // cuts at both ends.
        let full = base.length() * base.width() * height * 0.5;
        let cut_ratio = 1.0 - (ridge_length / base.length().max(1e-3)).clamp(0.0, 1.0);
        full * (1.0 - 0.5 * cut_ratio)
    }
}

pub(crate) struct RoofKind;

impl BuildKind for RoofKind {
    fn id(&self) -> &'static str {
        "roof"
    }
    fn label(&self) -> &'static str {
        "Roof"
    }
    fn create_plan(&self) -> Box<dyn BuildPlan> {
        Box::new(RoofPlan::new())
    }
}

impl BuildPlan for RoofPlan {
    fn kind_id(&self) -> &'static str {
        "roof"
    }

    fn stage(&self) -> u8 {
        match self.stage {
            RoofStage::Base { .. } => 0,
            RoofStage::Frame { .. } => 1,
            RoofStage::Volume { .. } => 2,
            RoofStage::Filled { .. } => 3,
        }
    }

    fn confirm(&mut self) -> bool {
        match std::mem::replace(
            &mut self.stage,
            RoofStage::Base {
                start: None,
                current: None,
            },
        ) {
            RoofStage::Base { start, current } => {
                if let (Some(start), Some(current)) = (start, current)
                    && dist2(start, current) >= ROOF_MIN_BASE_SIDE
                {
                    let base = RoofBase::from_points(start, current);
                    self.stage = RoofStage::Frame {
                        base,
                        ridge_length: base.length(),
                        height: ROOF_DEFAULT_HEIGHT,
                        thickness: ROOF_DEFAULT_THICKNESS,
                    };
                    true
                } else {
                    self.stage = RoofStage::Base { start, current };
                    false
                }
            }
            RoofStage::Frame {
                base,
                ridge_length,
                height,
                thickness,
            } => {
                self.stage = RoofStage::Volume {
                    base,
                    ridge_length,
                    height,
                    thickness,
                };
                true
            }
            RoofStage::Volume {
                base,
                ridge_length,
                height,
                thickness,
            } => {
                self.stage = RoofStage::Filled {
                    base,
                    ridge_length,
                    height,
                    thickness,
                };
                true
            }
            RoofStage::Filled {
                base,
                ridge_length,
                height,
                thickness,
            } => {
                self.stage = RoofStage::Filled {
                    base,
                    ridge_length,
                    height,
                    thickness,
                };
                false
            }
        }
    }

    fn delete_latest(&mut self) -> DeleteOutcome {
        match std::mem::replace(
            &mut self.stage,
            RoofStage::Base {
                start: None,
                current: None,
            },
        ) {
            RoofStage::Filled {
                base,
                ridge_length,
                height,
                thickness,
            } => {
                self.stage = RoofStage::Volume {
                    base,
                    ridge_length,
                    height,
                    thickness,
                };
                DeleteOutcome::Changed
            }
            RoofStage::Volume {
                base,
                ridge_length,
                height,
                thickness,
            } => {
                self.stage = RoofStage::Frame {
                    base,
                    ridge_length,
                    height,
                    thickness,
                };
                DeleteOutcome::Changed
            }
            RoofStage::Frame { .. } => DeleteOutcome::Remove,
            RoofStage::Base { start, current } => {
                let _ = (start, current);
                DeleteOutcome::Remove
            }
        }
    }

    fn should_discard_on_cancel(&self) -> bool {
        matches!(
            &self.stage,
            RoofStage::Base {
                start: None,
                current: None
            }
        )
    }

    fn hit_test(&self, point: [f32; 2], _map: &HeightMap) -> bool {
        self.base().is_some_and(|base| base.contains(point, 0.35))
    }

    fn pointer(&mut self, ctx: &mut PointerCtx<'_>) -> bool {
        let mut changed = false;
        match &mut self.stage {
            RoofStage::Base { start, current } => {
                if ctx.left_pressed
                    && let Some(point) = ctx.point
                {
                    *start = Some(point);
                    *current = Some(point);
                    changed = true;
                }
                if ctx.left_held
                    && let Some(point) = ctx.point
                    && start.is_some()
                    && *current != Some(point)
                {
                    *current = Some(point);
                    changed = true;
                }
            }
            RoofStage::Frame { .. } => {
                ctx.accum_x += ctx.mdx;
                ctx.accum_y -= ctx.mdy;
                ctx.accum_wheel += ctx.wheel;
                let sx = (ctx.accum_x / STEP_PIXELS).trunc() as i32;
                let sy = (ctx.accum_y / STEP_PIXELS).trunc() as i32;
                let sw = ctx.accum_wheel.trunc() as i32;
                if sx != 0 || sy != 0 || sw != 0 {
                    if self.step_dimensions(sx, sy, sw) {
                        changed = true;
                    }
                    ctx.accum_x -= sx as f32 * STEP_PIXELS;
                    ctx.accum_y -= sy as f32 * STEP_PIXELS;
                    ctx.accum_wheel -= sw as f32;
                }
            }
            RoofStage::Volume { .. } | RoofStage::Filled { .. } => {}
        }
        changed
    }

    fn wire(&self, out: &mut LineSegments, map: &HeightMap) {
        match &self.stage {
            RoofStage::Base { start, current } => {
                if let (Some(start), Some(current)) = (*start, *current) {
                    roof_base_wire(out, RoofBase::from_points(start, current), map);
                }
            }
            RoofStage::Frame {
                base,
                ridge_length,
                height,
                thickness: _,
            }
            | RoofStage::Volume {
                base,
                ridge_length,
                height,
                thickness: _,
            } => roof_frame_wire(out, *base, *ridge_length, *height, map),
            RoofStage::Filled { .. } => {}
        }
    }

    fn fill(&self, out: &mut FlatMesh, map: &HeightMap) {
        if let RoofStage::Filled {
            base,
            ridge_length,
            height,
            thickness,
        } = &self.stage
        {
            build_roof_shell(out, *base, *ridge_length, *height, *thickness, map);
        }
    }

    fn obstacles(&self, out: &mut BuiltObstacles, map: &HeightMap) {
        let Some((_, height, _)) = self.dimensions() else {
            return;
        };
        let Some(base) = self.base() else {
            return;
        };
        let bottom = map.height_at(base.center[0], base.center[1]);
        out.boxes.push(CollisionBox {
            center: base.center,
            half: base.half,
            rotation: 0.0,
            bottom,
            top: bottom + height.max(MIN_HEIGHT),
        });
    }

    fn prompt(&self) -> String {
        match &self.stage {
            RoofStage::Base { .. } => {
                "Roof stage 1 base: drag a ground rectangle  Enter finish base  Del clear  Esc exit"
                    .to_string()
            }
            RoofStage::Frame {
                base,
                ridge_length,
                height,
                thickness,
            } => format!(
                "Roof stage 2 frame: ridge {} / {} (mouse left/right) · height {} (mouse up/down) · thickness {} (wheel up thickens)  volume {:.1} m3  Enter confirm frame  Del undo  Esc deselect",
                format_length(*ridge_length),
                format_length(base.length()),
                format_length(*height),
                format_length(*thickness),
                self.volume()
            ),
            RoofStage::Volume { .. } => format!(
                "Roof stage 3 fill: frame volume {:.1} m3  Enter fill (material debt allowed)  Del undo stage  Esc deselect",
                self.volume()
            ),
            RoofStage::Filled { .. } => format!(
                "Roof filled: volume {:.1} m3  Del undo fill  Esc deselect",
                self.volume()
            ),
        }
    }

    fn banner(&self) -> String {
        "BUILD MODE · ROOF — Esc/B exit".to_string()
    }

    fn hints(&self) -> Vec<(&'static str, String)> {
        let mut hints = Vec::new();
        match &self.stage {
            RoofStage::Base { .. } => {
                hints.push(("Drag", "Draw rectangular base".to_string()));
                hints.push(("Enter", "Confirm base".to_string()));
                hints.push(("Del", "Clear base".to_string()));
            }
            RoofStage::Frame {
                ridge_length,
                height,
                thickness,
                ..
            } => {
                hints.push(("Mouse ↔", format!("Ridge {}", format_length(*ridge_length))));
                hints.push(("Mouse ↕", format!("Height {}", format_length(*height))));
                hints.push((
                    "Wheel",
                    format!("Thickness (up) {}", format_length(*thickness)),
                ));
                hints.push(("Enter", "Confirm frame".to_string()));
                hints.push(("Del", "Undo stage".to_string()));
            }
            RoofStage::Volume { .. } => {
                hints.push(("Enter", "Fill roof".to_string()));
                hints.push(("Del", "Undo stage".to_string()));
            }
            RoofStage::Filled { .. } => {
                hints.push(("Del", "Undo fill".to_string()));
            }
        }
        hints
    }

    fn staged_data(&self) -> Option<StagedBuildingInputs> {
        let base = self.base()?;
        let (ridge_length, height, thickness, stage, fill_progress) = match &self.stage {
            RoofStage::Base { .. } => (base.length(), 0.0, 0.0, 0, 0.0),
            RoofStage::Frame {
                ridge_length,
                height,
                thickness,
                ..
            } => (*ridge_length, *height, *thickness, 1, 0.0),
            RoofStage::Volume {
                ridge_length,
                height,
                thickness,
                ..
            } => (*ridge_length, *height, *thickness, 2, 0.0),
            RoofStage::Filled {
                ridge_length,
                height,
                thickness,
                ..
            } => (*ridge_length, *height, *thickness, 3, 1.0),
        };
        Some(StagedBuildingInputs {
            kind: "roof".to_string(),
            stage,
            curve: Vec::new(),
            closed: false,
            thickness,
            height,
            foundations: vec![FoundationInput {
                shape: "rectangle".to_string(),
                center: base.center,
                half: base.half,
                rotation: 0.0,
                partition: false,
            }],
            decorations: Vec::new(),
            fill_progress,
            ridge_length,
        })
    }

    fn restore_staged(&mut self, data: &StagedBuildingInputs) -> bool {
        if data.kind != "roof" {
            return false;
        }
        let Some(foundation) = data.foundations.first() else {
            return false;
        };
        let base = RoofBase {
            center: foundation.center,
            half: [
                foundation.half[0].max(ROOF_MIN_BASE_SIDE * 0.5),
                foundation.half[1].max(ROOF_MIN_BASE_SIDE * 0.5),
            ],
        };
        let thickness = if data.thickness > 0.0 {
            data.thickness
        } else {
            ROOF_DEFAULT_THICKNESS
        };
        let height = if data.height > 0.0 {
            data.height
        } else {
            ROOF_DEFAULT_HEIGHT
        };
        let ridge_length = if data.ridge_length > 0.0 {
            data.ridge_length.min(base.length())
        } else {
            base.length()
        };
        self.stage = match data.stage {
            0 => RoofStage::Base {
                start: Some([base.center[0] - base.half[0], base.center[1] - base.half[1]]),
                current: Some([base.center[0] + base.half[0], base.center[1] + base.half[1]]),
            },
            1 => RoofStage::Frame {
                base,
                ridge_length,
                height,
                thickness,
            },
            2 => RoofStage::Volume {
                base,
                ridge_length,
                height,
                thickness,
            },
            _ => RoofStage::Filled {
                base,
                ridge_length,
                height,
                thickness,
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

fn roof_ground(base: RoofBase, map: &HeightMap) -> f32 {
    map.height_at(base.center[0], base.center[1])
}

fn roof_to_world(base: RoofBase, u: f32, v: f32, y: f32) -> Vec3 {
    if base.along_x() {
        Vec3::new(base.center[0] + u, y, base.center[1] + v)
    } else {
        Vec3::new(base.center[0] + v, y, base.center[1] + u)
    }
}

fn roof_base_corners(base: RoofBase, y: f32) -> [Vec3; 4] {
    let hl = base.length() * 0.5;
    let hw = base.width() * 0.5;
    [
        roof_to_world(base, -hl, -hw, y),
        roof_to_world(base, hl, -hw, y),
        roof_to_world(base, hl, hw, y),
        roof_to_world(base, -hl, hw, y),
    ]
}

fn roof_base_wire(out: &mut LineSegments, base: RoofBase, map: &HeightMap) {
    let c = base.center;
    let corners = [
        [c[0] - base.half[0], c[1] - base.half[1]],
        [c[0] + base.half[0], c[1] - base.half[1]],
        [c[0] + base.half[0], c[1] + base.half[1]],
        [c[0] - base.half[0], c[1] + base.half[1]],
    ];
    for index in 0..4 {
        push_ground_line(out, corners[index], corners[(index + 1) % 4], 0.18, map);
    }
}

fn roof_frame_wire(
    out: &mut LineSegments,
    base: RoofBase,
    ridge_length: f32,
    height: f32,
    map: &HeightMap,
) {
    roof_base_wire(out, base, map);
    let ground = roof_ground(base, map);
    let top = ground + height.max(MIN_HEIGHT);
    let hl = base.length() * 0.5;
    let hw = base.width() * 0.5;
    let ridge_half = ridge_length.clamp(0.0, base.length()) * 0.5;
    let p = roof_base_corners(base, ground);
    let ridge_m = roof_to_world(base, -ridge_half, 0.0, top);
    let ridge_p = roof_to_world(base, ridge_half, 0.0, top);
    if ridge_half <= 0.01 {
        for corner in [p[0], p[1], p[2], p[3]] {
            out.push(corner, ridge_m);
        }
    } else {
        out.push(p[0], ridge_m);
        out.push(p[3], ridge_m);
        out.push(p[1], ridge_p);
        out.push(p[2], ridge_p);
        out.push(ridge_m, ridge_p);
    }
    let _ = (hl, hw);
}

/// Thick roof shell: each outer roof polygon is extruded inward by
/// `thickness` along its own normal, with rim quads closing the edges. This
/// is the shared generator for roof construction beyond the standalone roof.
pub(crate) fn build_roof_shell(
    mesh: &mut FlatMesh,
    base: RoofBase,
    ridge_length: f32,
    height: f32,
    thickness: f32,
    map: &HeightMap,
) {
    let ground = roof_ground(base, map);
    let height = height.max(MIN_HEIGHT);
    let thickness = thickness.min(height * 0.45).max(MIN_THICKNESS);
    let top = ground + height;
    let hl = base.length() * 0.5;
    let hw = base.width() * 0.5;
    let ridge_half = ridge_length.clamp(0.0, base.length()) * 0.5;
    let p = roof_base_corners(base, ground);
    let center = Vec3::new(base.center[0], ground + height * 0.35, base.center[1]);
    let mut faces: Vec<Vec<Vec3>> = Vec::new();
    if ridge_half <= 0.01 {
        let apex = roof_to_world(base, 0.0, 0.0, top);
        faces.push(vec![p[0], p[1], apex]);
        faces.push(vec![p[2], p[3], apex]);
        faces.push(vec![p[3], p[0], apex]);
        faces.push(vec![p[1], p[2], apex]);
    } else {
        let ridge_m = roof_to_world(base, -ridge_half, 0.0, top);
        let ridge_p = roof_to_world(base, ridge_half, 0.0, top);
        faces.push(vec![p[0], p[1], ridge_p, ridge_m]);
        faces.push(vec![p[2], p[3], ridge_m, ridge_p]);
        faces.push(vec![p[3], p[0], ridge_m]);
        faces.push(vec![p[1], p[2], ridge_p]);
    }
    for face in faces {
        let mut normal = Vec3::ZERO;
        for index in 0..face.len() {
            let a = face[index];
            let b = face[(index + 1) % face.len()];
            normal += a.cross(b);
        }
        if normal.length_squared() < 1e-10 {
            continue;
        }
        normal = normal.normalize();
        let centroid = face.iter().copied().sum::<Vec3>() / face.len() as f32;
        if normal.dot(centroid - center) < 0.0 {
            normal = -normal;
        }
        let inner: Vec<Vec3> = face.iter().map(|v| *v - normal * thickness).collect();
        for index in 1..face.len() - 1 {
            triangle(mesh, face[0], face[index], face[index + 1], normal);
            triangle(mesh, inner[0], inner[index], inner[index + 1], -normal);
        }
        for index in 0..face.len() {
            let next = (index + 1) % face.len();
            let edge = face[next] - face[index];
            let rim = edge.cross(normal);
            if rim.length_squared() < 1e-10 {
                continue;
            }
            quad(
                mesh,
                face[index],
                face[next],
                inner[next],
                inner[index],
                rim.normalize(),
            );
        }
    }
    let _ = (hl, hw);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roof_ridge_length_ranges_from_full_base_to_point_and_thickness_steps() {
        let mut plan = RoofPlan::new();
        plan.stage = RoofStage::Base {
            start: Some([0.0, 0.0]),
            current: Some([4.0, 2.0]),
        };
        assert!(plan.confirm());
        assert_eq!(plan.stage(), 1);
        let (ridge, _, thickness) = plan.dimensions().unwrap();
        assert!((ridge - 4.0).abs() < 1e-5);
        // Mouse left shortens the ridge down to 0 (point apex).
        assert!(plan.step_dimensions(-10_000, 0, 0));
        let (ridge, _, _) = plan.dimensions().unwrap();
        assert_eq!(ridge, 0.0);
        // Mouse right cannot exceed the base side length.
        assert!(plan.step_dimensions(10_000, 0, 0));
        let (ridge, _, _) = plan.dimensions().unwrap();
        assert!((ridge - 4.0).abs() < 1e-5);
        // Wheel up thickens.
        let before = thickness;
        assert!(plan.step_dimensions(0, 0, 2));
        let (_, _, after) = plan.dimensions().unwrap();
        assert!(after > before);
        assert!((after - (before + 2.0 * UNIT_STEP)).abs() < 1e-5);
    }

    #[test]
    fn roof_shell_is_non_empty_for_ridge_and_point_apex() {
        let map = HeightMap::new_flat(64, 1.0, 0.0);
        let base = RoofBase {
            center: [4.0, 4.0],
            half: [3.0, 2.0],
        };
        let mut full = FlatMesh::default();
        build_roof_shell(&mut full, base, 6.0, 2.4, 0.15, &map);
        let mut point = FlatMesh::default();
        build_roof_shell(&mut point, base, 0.0, 2.4, 0.15, &map);
        assert!(!full.is_empty());
        assert!(!point.is_empty());
    }
}
