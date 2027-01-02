//! House build kind. Stages are enum variants: Outline → Frame → Hollow →
//! Hollowed, each carrying only its own data and rendering.

use bevy::prelude::*;
use ludifex_bevy::{CollisionBox, CollisionCylinder};
use ludifex_world::HeightMap;
use std::f32::consts::{PI, TAU};

use crate::build_kind::{
    BuildHandleSpec, BuildKey, BuildKind, BuildPlan, BuiltObstacles, DEFAULT_HEIGHT,
    DecorationInput, DeleteOutcome, FoundationInput, LineSegments, MAX_HEIGHT, MIN_HEIGHT,
    PointerCtx, STEP_PIXELS, StagedBuildingInputs, WIRE_WIDTH, format_length, push_box_edge,
    push_ground_line, snap_steps,
};

const FOUNDATION_HALF: f32 = 2.0;
const ENCLOSURE_SHELL: f32 = 0.3;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FoundationDrag {
    Draw,
    Move,
    Squash,
    Rotate,
}

#[derive(Debug, Clone)]
pub(crate) enum EnclosureStage {
    /// Stage 0: foundations drawn/edited as thin ground outlines.
    Outline {
        foundations: Vec<Foundation>,
        selected_foundation: Option<usize>,
        shape: FoundationShape,
        drag: Option<FoundationDrag>,
        grab_offset: [f32; 2],
        ground_y: f32,
    },
    /// Stage 1: outer vertical frame, height adjustable.
    Frame {
        foundations: Vec<Foundation>,
        selected_foundation: Option<usize>,
        height: f32,
    },
    /// Stage 2: frame confirmed, ready to hollow the interior.
    Hollow {
        foundations: Vec<Foundation>,
        selected_foundation: Option<usize>,
        height: f32,
    },
    /// Stage 3: hollow frame with inner cavity wireframe.
    Hollowed {
        foundations: Vec<Foundation>,
        selected_foundation: Option<usize>,
        height: f32,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct EnclosurePlan {
    pub stage: EnclosureStage,
}

impl EnclosurePlan {
    pub(crate) fn new() -> Self {
        Self {
            stage: EnclosureStage::Outline {
                foundations: Vec::new(),
                selected_foundation: None,
                shape: FoundationShape::Square,
                drag: None,
                grab_offset: [0.0; 2],
                ground_y: 0.0,
            },
        }
    }

    pub(crate) fn foundations(&self) -> &[Foundation] {
        match &self.stage {
            EnclosureStage::Outline { foundations, .. }
            | EnclosureStage::Frame { foundations, .. }
            | EnclosureStage::Hollow { foundations, .. }
            | EnclosureStage::Hollowed { foundations, .. } => foundations,
        }
    }

    fn height(&self) -> Option<f32> {
        match &self.stage {
            EnclosureStage::Outline { .. } => None,
            EnclosureStage::Frame { height, .. }
            | EnclosureStage::Hollow { height, .. }
            | EnclosureStage::Hollowed { height, .. } => Some(*height),
        }
    }

    pub(crate) fn foundations_mut(&mut self) -> Option<(&mut Vec<Foundation>, &mut Option<usize>)> {
        match &mut self.stage {
            EnclosureStage::Outline {
                foundations,
                selected_foundation,
                ..
            }
            | EnclosureStage::Frame {
                foundations,
                selected_foundation,
                ..
            }
            | EnclosureStage::Hollow {
                foundations,
                selected_foundation,
                ..
            }
            | EnclosureStage::Hollowed {
                foundations,
                selected_foundation,
                ..
            } => Some((foundations, selected_foundation)),
        }
    }

    fn foundation_at(&self, point: [f32; 2]) -> Option<usize> {
        self.foundations()
            .iter()
            .enumerate()
            .rev()
            .find(|(_, foundation)| point_in_foundation(foundation, point))
            .map(|(index, _)| index)
    }

    #[cfg(test)]
    pub(crate) fn add_foundation(&mut self, point: [f32; 2]) -> Option<usize> {
        if let EnclosureStage::Outline {
            foundations,
            selected_foundation,
            shape,
            ..
        } = &mut self.stage
        {
            foundations.push(Foundation {
                shape: *shape,
                center: point,
                half: [FOUNDATION_HALF, FOUNDATION_HALF],
                rotation: 0.0,
                partition: true,
            });
            let index = foundations.len() - 1;
            *selected_foundation = Some(index);
            Some(index)
        } else {
            None
        }
    }

    pub(crate) fn subdivide_foundation(&mut self) -> bool {
        let EnclosureStage::Outline {
            foundations,
            selected_foundation,
            ..
        } = &mut self.stage
        else {
            return false;
        };
        let Some(foundation_index) = *selected_foundation else {
            return false;
        };
        let Some(original) = foundations.get(foundation_index).cloned() else {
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
        foundations[foundation_index] = left;
        foundations.push(right);
        *selected_foundation = Some(foundation_index);
        true
    }

    pub(crate) fn delete_partition(&mut self) -> bool {
        let Some((foundations, selected)) = self.foundations_mut() else {
            return false;
        };
        let Some(foundation) = selected.and_then(|index| foundations.get_mut(index)) else {
            return false;
        };
        if foundation.partition {
            foundation.partition = false;
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub(crate) fn step_height(&mut self, y_steps: i32) -> bool {
        let EnclosureStage::Frame { height, .. } = &mut self.stage else {
            return false;
        };
        if y_steps == 0 {
            return false;
        }
        let next = snap_steps(*height, y_steps, MIN_HEIGHT, MAX_HEIGHT);
        if next == *height {
            return false;
        }
        *height = next;
        true
    }

    pub(crate) fn handle_positions(
        &self,
        foundation: &Foundation,
        base_top: f32,
    ) -> Option<(Vec3, Vec3, Vec3)> {
        let _ = self;
        let (sin, cos) = foundation.rotation.sin_cos();
        let x_axis = Vec2::new(cos, sin);
        let z_axis = Vec2::new(-sin, cos);
        let center = Vec2::new(foundation.center[0], foundation.center[1]);
        let lift = |axis: Vec2, amount: f32| -> Vec3 {
            let p = center + axis * amount;
            Vec3::new(p.x, base_top + 0.35, p.y)
        };
        Some((
            lift(Vec2::ZERO, 0.0),
            lift(x_axis, foundation.half[0] + 0.4),
            lift(z_axis, foundation.half[1] + 0.8),
        ))
    }
}

pub(crate) struct EnclosureKind;

impl BuildKind for EnclosureKind {
    fn id(&self) -> &'static str {
        "enclosure"
    }
    fn label(&self) -> &'static str {
        "Enclosure"
    }
    fn create_plan(&self) -> Box<dyn BuildPlan> {
        Box::new(EnclosurePlan::new())
    }
}

impl BuildPlan for EnclosurePlan {
    fn kind_id(&self) -> &'static str {
        "enclosure"
    }

    fn stage(&self) -> u8 {
        match self.stage {
            EnclosureStage::Outline { .. } => 0,
            EnclosureStage::Frame { .. } => 1,
            EnclosureStage::Hollow { .. } => 2,
            EnclosureStage::Hollowed { .. } => 3,
        }
    }

    fn confirm(&mut self) -> bool {
        let placeholder = EnclosureStage::Outline {
            foundations: Vec::new(),
            selected_foundation: None,
            shape: FoundationShape::Square,
            drag: None,
            grab_offset: [0.0; 2],
            ground_y: 0.0,
        };
        match std::mem::replace(&mut self.stage, placeholder) {
            EnclosureStage::Outline {
                foundations,
                selected_foundation,
                shape,
                ..
            } => {
                if foundations.is_empty() {
                    self.stage = EnclosureStage::Outline {
                        foundations,
                        selected_foundation,
                        shape,
                        drag: None,
                        grab_offset: [0.0; 2],
                        ground_y: 0.0,
                    };
                    false
                } else {
                    self.stage = EnclosureStage::Frame {
                        foundations,
                        selected_foundation,
                        height: DEFAULT_HEIGHT,
                    };
                    true
                }
            }
            EnclosureStage::Frame {
                foundations,
                selected_foundation,
                height,
            } => {
                self.stage = EnclosureStage::Hollow {
                    foundations,
                    selected_foundation,
                    height,
                };
                true
            }
            EnclosureStage::Hollow {
                foundations,
                selected_foundation,
                height,
            } => {
                self.stage = EnclosureStage::Hollowed {
                    foundations,
                    selected_foundation,
                    height,
                };
                true
            }
            EnclosureStage::Hollowed {
                foundations,
                selected_foundation,
                height,
            } => {
                self.stage = EnclosureStage::Hollowed {
                    foundations,
                    selected_foundation,
                    height,
                };
                false
            }
        }
    }

    fn delete_latest(&mut self) -> DeleteOutcome {
        let placeholder = EnclosureStage::Outline {
            foundations: Vec::new(),
            selected_foundation: None,
            shape: FoundationShape::Square,
            drag: None,
            grab_offset: [0.0; 2],
            ground_y: 0.0,
        };
        match std::mem::replace(&mut self.stage, placeholder) {
            EnclosureStage::Hollowed {
                foundations,
                selected_foundation,
                height,
            } => {
                self.stage = EnclosureStage::Hollow {
                    foundations,
                    selected_foundation,
                    height,
                };
            }
            EnclosureStage::Hollow {
                foundations,
                selected_foundation,
                height: _,
            } => {
                self.stage = EnclosureStage::Frame {
                    foundations,
                    selected_foundation,
                    height: DEFAULT_HEIGHT,
                };
            }
            EnclosureStage::Frame {
                foundations: _,
                selected_foundation: _,
                height: _,
            } => {
                self.stage = EnclosureStage::Outline {
                    foundations: Vec::new(),
                    selected_foundation: None,
                    shape: FoundationShape::Square,
                    drag: None,
                    grab_offset: [0.0; 2],
                    ground_y: 0.0,
                };
            }
            EnclosureStage::Outline {
                mut foundations,
                selected_foundation,
                shape,
                drag,
                grab_offset,
                ground_y,
            } => {
                if let Some(index) = selected_foundation {
                    if index < foundations.len() {
                        foundations.remove(index);
                    }
                } else {
                    foundations.pop();
                }
                self.stage = EnclosureStage::Outline {
                    foundations,
                    selected_foundation: None,
                    shape,
                    drag,
                    grab_offset,
                    ground_y,
                };
            }
        }
        DeleteOutcome::Changed
    }

    fn key(&mut self, key: BuildKey) -> bool {
        match key {
            BuildKey::Digit1 | BuildKey::Digit2 | BuildKey::Digit3 | BuildKey::Cycle => {
                if let EnclosureStage::Outline { shape, .. } = &mut self.stage {
                    let next = match key {
                        BuildKey::Digit1 => FoundationShape::Square,
                        BuildKey::Digit2 => FoundationShape::Circle,
                        BuildKey::Digit3 => FoundationShape::Polygon,
                        BuildKey::Cycle => shape.cycle(),
                        _ => *shape,
                    };
                    if *shape != next {
                        *shape = next;
                        return true;
                    }
                }
                false
            }
            BuildKey::Subdivide => self.subdivide_foundation(),
            BuildKey::DeletePartition => self.delete_partition(),
            BuildKey::ToggleClosed => false,
        }
    }

    fn hit_test(&self, point: [f32; 2], _map: &HeightMap) -> bool {
        self.foundation_at(point).is_some()
    }

    fn select_click(&mut self, ctx: &mut PointerCtx<'_>) {
        let Some(point) = ctx.point else { return };
        let Some(index) = self.foundation_at(point) else {
            return;
        };
        let center = self.foundations()[index].center;
        if let EnclosureStage::Outline {
            selected_foundation,
            drag,
            grab_offset,
            ..
        } = &mut self.stage
        {
            *selected_foundation = Some(index);
            *drag = Some(FoundationDrag::Move);
            *grab_offset = [center[0] - point[0], center[1] - point[1]];
        }
    }

    fn handle_press(&mut self, handle: &str, ctx: &mut PointerCtx<'_>) {
        let EnclosureStage::Outline {
            selected_foundation,
            drag,
            grab_offset,
            foundations,
            ..
        } = &mut self.stage
        else {
            return;
        };
        let Some(index) = *selected_foundation else {
            return;
        };
        let Some(foundation) = foundations.get(index) else {
            return;
        };
        let offset = if let Some(point) = ctx.point {
            [
                foundation.center[0] - point[0],
                foundation.center[1] - point[1],
            ]
        } else {
            [0.0, 0.0]
        };
        *drag = match handle {
            "rotate" => Some(FoundationDrag::Rotate),
            "squash" => Some(FoundationDrag::Squash),
            "move" => {
                *grab_offset = offset;
                Some(FoundationDrag::Move)
            }
            _ => None,
        };
    }

    fn pointer(&mut self, ctx: &mut PointerCtx<'_>) -> bool {
        let mut changed = false;
        match &mut self.stage {
            EnclosureStage::Outline {
                foundations,
                selected_foundation,
                shape,
                drag,
                grab_offset,
                ground_y,
            } => {
                if ctx.left_pressed
                    && let Some(point) = ctx.point
                {
                    foundations.push(Foundation {
                        shape: *shape,
                        center: point,
                        half: [FOUNDATION_HALF, FOUNDATION_HALF],
                        rotation: 0.0,
                        partition: true,
                    });
                    let index = foundations.len() - 1;
                    *selected_foundation = Some(index);
                    *drag = Some(FoundationDrag::Draw);
                    *grab_offset = point;
                    *ground_y = ctx.ground_y(point);
                    changed = true;
                }
                if ctx.left_released {
                    if *drag == Some(FoundationDrag::Draw)
                        && let Some(index) = *selected_foundation
                        && let Some(foundation) = foundations.get_mut(index)
                        && foundation.half[0] <= 0.3
                        && foundation.half[1] <= 0.3
                    {
                        foundation.half = [FOUNDATION_HALF, FOUNDATION_HALF];
                        changed = true;
                    }
                    *drag = None;
                }
                if ctx.left_held
                    && let Some(kind) = *drag
                {
                    match kind {
                        FoundationDrag::Draw => {
                            if let Some(cursor) = ctx.cursor
                                && let Some(end) = (ctx.plane_at)(cursor, *ground_y)
                                && let Some(index) = *selected_foundation
                                && let Some(foundation) = foundations.get_mut(index)
                            {
                                let start = *grab_offset;
                                let min_x = start[0].min(end[0]);
                                let max_x = start[0].max(end[0]);
                                let min_z = start[1].min(end[1]);
                                let max_z = start[1].max(end[1]);
                                foundation.center = [(min_x + max_x) * 0.5, (min_z + max_z) * 0.5];
                                foundation.half = [
                                    ((max_x - min_x) * 0.5).max(0.25),
                                    ((max_z - min_z) * 0.5).max(0.25),
                                ];
                                foundation.rotation = 0.0;
                                changed = true;
                            }
                        }
                        FoundationDrag::Move => {
                            if let Some(cursor) = ctx.cursor
                                && let Some(point) = (ctx.ground_at)(cursor)
                                && let Some(index) = *selected_foundation
                                && let Some(foundation) = foundations.get_mut(index)
                            {
                                foundation.center =
                                    [point[0] + grab_offset[0], point[1] + grab_offset[1]];
                                changed = true;
                            }
                        }
                        FoundationDrag::Squash => {
                            if (ctx.mdx.abs() > 0.0 || ctx.mdy.abs() > 0.0)
                                && let Some(index) = *selected_foundation
                                && let Some(foundation) = foundations.get_mut(index)
                            {
                                let half_x = (foundation.half[0] + ctx.mdx * 0.03).clamp(0.5, 12.0);
                                let half_z = (foundation.half[1] + ctx.mdy * 0.03).clamp(0.5, 12.0);
                                if foundation.half != [half_x, half_z] {
                                    foundation.half = [half_x, half_z];
                                    changed = true;
                                }
                            }
                        }
                        FoundationDrag::Rotate => {
                            if let Some(cursor) = ctx.cursor
                                && let Some(point) = (ctx.ground_at)(cursor)
                                && let Some(index) = *selected_foundation
                                && let Some(foundation) = foundations.get_mut(index)
                            {
                                let dx = point[0] - foundation.center[0];
                                let dz = point[1] - foundation.center[1];
                                if dx * dx + dz * dz > 0.04 {
                                    foundation.rotation = dz.atan2(dx);
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
            EnclosureStage::Frame { height, .. } => {
                ctx.accum_y -= ctx.mdy;
                let sy = (ctx.accum_y / STEP_PIXELS).trunc() as i32;
                if sy != 0 {
                    let next = snap_steps(*height, sy, MIN_HEIGHT, MAX_HEIGHT);
                    if next != *height {
                        *height = next;
                        changed = true;
                    }
                    ctx.accum_y -= sy as f32 * STEP_PIXELS;
                }
            }
            EnclosureStage::Hollow { .. } | EnclosureStage::Hollowed { .. } => {}
        }
        changed
    }

    fn wire(&self, out: &mut LineSegments, map: &HeightMap) {
        build_enclosure_wire(out, self, map);
    }

    fn obstacles(&self, out: &mut BuiltObstacles, map: &HeightMap) {
        let Some(height) = self.height() else {
            return;
        };
        let height = height.max(MIN_HEIGHT);
        for foundation in self.foundations() {
            let base = map.height_at(foundation.center[0], foundation.center[1]);
            match foundation.shape {
                FoundationShape::Circle => out.cylinders.push(CollisionCylinder {
                    center: foundation.center,
                    radius: foundation.half[0].max(foundation.half[1]),
                    bottom: base,
                    top: base + height,
                }),
                _ => out.boxes.push(CollisionBox {
                    center: foundation.center,
                    half: foundation.half,
                    rotation: foundation.rotation,
                    bottom: base,
                    top: base + height,
                }),
            }
        }
    }

    fn handles(&self, map: &HeightMap) -> Vec<BuildHandleSpec> {
        let EnclosureStage::Outline {
            foundations,
            selected_foundation,
            ..
        } = &self.stage
        else {
            return Vec::new();
        };
        let Some(foundation) = selected_foundation.and_then(|index| foundations.get(index)) else {
            return Vec::new();
        };
        let base = map.height_at(foundation.center[0], foundation.center[1]);
        let Some((move_pos, squash_pos, rotate_pos)) = self.handle_positions(foundation, base)
        else {
            return Vec::new();
        };
        vec![
            BuildHandleSpec {
                id: "move",
                position: move_pos,
                scale: 1.0,
            },
            BuildHandleSpec {
                id: "squash",
                position: squash_pos,
                scale: 0.85,
            },
            BuildHandleSpec {
                id: "rotate",
                position: rotate_pos,
                scale: 0.85,
            },
        ]
    }

    fn prompt(&self) -> String {
        match &self.stage {
            EnclosureStage::Outline { .. } => "Enclosure stage 1 foundation: click ground to place outline (1 square 2 circle 3 polygon)  drag handles move/squash/rotate  I subdivide  X delete partition  Enter finish  Esc deselect".to_string(),
            EnclosureStage::Frame { height, .. } => format!(
                "Enclosure stage 2 frame: move mouse up/down height {}  Enter confirm frame  Del undo  Esc deselect",
                format_length(*height)
            ),
            EnclosureStage::Hollow { .. } => "Enclosure stage 3 hollow: Enter hollow interior  Del undo stage  Esc deselect".to_string(),
            EnclosureStage::Hollowed { .. } => "Enclosure hollow frame done  Del undo stage  Esc deselect".to_string(),
        }
    }

    fn banner(&self) -> String {
        "BUILD MODE · ENCLOSURE — Esc/B exit".to_string()
    }

    fn hints(&self) -> Vec<(&'static str, String)> {
        let mut hints = Vec::new();
        match &self.stage {
            EnclosureStage::Outline { .. } => {
                hints.push(("1", "Square".to_string()));
                hints.push(("2", "Circle".to_string()));
                hints.push(("3", "Polygon".to_string()));
                hints.push(("R", "Cycle shape".to_string()));
                hints.push(("I", "Subdivide".to_string()));
                hints.push(("X", "Delete partition".to_string()));
                hints.push(("Enter", "Finish foundation".to_string()));
            }
            EnclosureStage::Frame { height, .. } => {
                hints.push(("Mouse ↕", format!("Height {}", format_length(*height))));
                hints.push(("Enter", "Confirm frame".to_string()));
                hints.push(("Del", "Undo stage".to_string()));
            }
            EnclosureStage::Hollow { .. } => {
                hints.push(("Enter", "Hollow interior".to_string()));
                hints.push(("Del", "Undo stage".to_string()));
            }
            EnclosureStage::Hollowed { .. } => {
                hints.push(("Del", "Undo stage".to_string()));
            }
        }
        hints
    }

    fn staged_data(&self) -> Option<StagedBuildingInputs> {
        let (foundations, height, stage) = match &self.stage {
            EnclosureStage::Outline { foundations, .. } => {
                if foundations.is_empty() {
                    return None;
                }
                (foundations, 0.0, 0)
            }
            EnclosureStage::Frame {
                foundations,
                height,
                ..
            } => (foundations, *height, 1),
            EnclosureStage::Hollow {
                foundations,
                height,
                ..
            } => (foundations, *height, 2),
            EnclosureStage::Hollowed {
                foundations,
                height,
                ..
            } => (foundations, *height, 3),
        };
        Some(StagedBuildingInputs {
            kind: "enclosure".to_string(),
            stage,
            curve: Vec::new(),
            closed: false,
            thickness: 0.0,
            height,
            foundations: foundations
                .iter()
                .map(|foundation| FoundationInput {
                    shape: match foundation.shape {
                        FoundationShape::Square => "square",
                        FoundationShape::Circle => "circle",
                        FoundationShape::Polygon => "polygon",
                    }
                    .to_string(),
                    center: foundation.center,
                    half: foundation.half,
                    rotation: foundation.rotation,
                    partition: foundation.partition,
                })
                .collect(),
            decorations: Vec::<DecorationInput>::new(),
            fill_progress: if stage == 3 { 1.0 } else { 0.0 },
            ridge_length: 0.0,
        })
    }

    fn restore_staged(&mut self, data: &StagedBuildingInputs) -> bool {
        if !matches!(data.kind.as_str(), "enclosure" | "house") || data.foundations.is_empty() {
            return false;
        }
        let foundations: Vec<Foundation> = data
            .foundations
            .iter()
            .map(|input| Foundation {
                shape: match input.shape.as_str() {
                    "circle" => FoundationShape::Circle,
                    "polygon" => FoundationShape::Polygon,
                    _ => FoundationShape::Square,
                },
                center: input.center,
                half: input.half,
                rotation: input.rotation,
                partition: input.partition,
            })
            .collect();
        let height = if data.height > 0.0 {
            data.height
        } else {
            DEFAULT_HEIGHT
        };
        self.stage = match data.stage {
            0 => EnclosureStage::Outline {
                foundations,
                selected_foundation: None,
                shape: FoundationShape::Square,
                drag: None,
                grab_offset: [0.0; 2],
                ground_y: 0.0,
            },
            1 => EnclosureStage::Frame {
                foundations,
                selected_foundation: None,
                height,
            },
            2 => EnclosureStage::Hollow {
                foundations,
                selected_foundation: None,
                height,
            },
            _ => EnclosureStage::Hollowed {
                foundations,
                selected_foundation: None,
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

fn build_enclosure_wire(mesh: &mut LineSegments, house: &EnclosurePlan, map: &HeightMap) {
    let stage = house.stage();
    let height = house.height().unwrap_or(DEFAULT_HEIGHT);
    for foundation in house.foundations() {
        let outline = foundation_outline(foundation);
        if outline.len() < 3 {
            continue;
        }
        let base = map.height_at(foundation.center[0], foundation.center[1]);
        if stage == 0 {
            for index in 0..outline.len() {
                let p = outline[index];
                let q = outline[(index + 1) % outline.len()];
                push_ground_line(mesh, p, q, 0.14, map);
            }
            continue;
        }
        let top = base + height.max(MIN_HEIGHT);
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
        if stage >= 3 {
            let inner = inset_foundation(foundation, ENCLOSURE_SHELL);
            let inner_outline = foundation_outline(&inner);
            let inner_bottom = base + ENCLOSURE_SHELL;
            let inner_top = base + height - ENCLOSURE_SHELL;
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
    for (index, a) in house.foundations().iter().enumerate() {
        for b in house.foundations().iter().skip(index + 1) {
            if a.partition
                && b.partition
                && foundations_adjacent(a, b)
                && let Some((p, q)) = partition_segment(a, b)
            {
                let y0 = map.height_at(p.x, p.y) + 0.16;
                let y1 = map.height_at(q.x, q.y) + 0.16;
                let v = |point: Vec2, y: f32| Vec3::new(point.x, y, point.y);
                push_box_edge(mesh, v(p, y0), v(q, y1), WIRE_WIDTH);
                if stage >= 1 {
                    let top = map.height_at(
                        (a.center[0] + b.center[0]) * 0.5,
                        (a.center[1] + b.center[1]) * 0.5,
                    ) + height.max(MIN_HEIGHT);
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

pub(crate) fn foundation_outline(foundation: &Foundation) -> Vec<[f32; 2]> {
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
