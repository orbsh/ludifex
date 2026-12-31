//! Ground-selection build kind: drags a ground-plane box projected onto the
//! terrain. Registered like every other build kind.

use bevy::prelude::*;
use ludifex_world::HeightMap;

use crate::build_kind::{
    BuildKey, BuildKind, BuildPlan, BuiltObstacles, DeleteOutcome, LineSegments, PointerCtx,
    push_ground_line,
};
use crate::lowpoly::FlatMesh;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GroundBox {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub ground_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SelectStage {
    Empty,
    Box(GroundBox),
}

#[derive(Debug, Clone)]
pub(crate) struct SelectPlan {
    pub stage: SelectStage,
}

impl SelectPlan {
    pub(crate) fn new() -> Self {
        Self {
            stage: SelectStage::Empty,
        }
    }
}

pub(crate) struct SelectKind;

impl BuildKind for SelectKind {
    fn id(&self) -> &'static str {
        "select"
    }
    fn label(&self) -> &'static str {
        "Select"
    }
    fn ground_pointer(&self) -> bool {
        false
    }
    fn create_plan(&self) -> Box<dyn BuildPlan> {
        Box::new(SelectPlan::new())
    }
}

impl BuildPlan for SelectPlan {
    fn kind_id(&self) -> &'static str {
        "select"
    }

    fn stage(&self) -> u8 {
        match self.stage {
            SelectStage::Empty => 0,
            SelectStage::Box(_) => 1,
        }
    }

    fn delete_latest(&mut self) -> DeleteOutcome {
        if self.stage == SelectStage::Empty {
            DeleteOutcome::Unchanged
        } else {
            self.stage = SelectStage::Empty;
            DeleteOutcome::Changed
        }
    }

    fn clear_on_cancel(&mut self) -> bool {
        if self.stage != SelectStage::Empty {
            self.stage = SelectStage::Empty;
            true
        } else {
            false
        }
    }

    fn exit_when_deselected(&self) -> bool {
        true
    }

    fn key(&mut self, _key: BuildKey) -> bool {
        false
    }

    fn pointer(&mut self, ctx: &mut PointerCtx<'_>) -> bool {
        let mut changed = false;
        if ctx.left_pressed
            && let Some(point) = ctx.point
        {
            let ground_y = ctx.ground_y(point);
            self.stage = SelectStage::Box(GroundBox {
                start: point,
                end: point,
                ground_y,
            });
            changed = true;
        }
        if ctx.left_held
            && let SelectStage::Box(ground_box) = &mut self.stage
            && let Some(cursor) = ctx.cursor
            && let Some(end) = (ctx.plane_at)(cursor, ground_box.ground_y)
            && ground_box.end != end
        {
            ground_box.end = end;
            changed = true;
        }
        changed
    }

    fn wire(&self, out: &mut LineSegments, map: &HeightMap) {
        let SelectStage::Box(box_state) = self.stage else {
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
            push_ground_line(out, corners[index], corners[(index + 1) % 4], 0.16, map);
        }
    }

    fn fill(&self, _out: &mut FlatMesh, _map: &HeightMap) {}
    fn obstacles(&self, _out: &mut BuiltObstacles, _map: &HeightMap) {}

    fn prompt(&self) -> String {
        match self.stage {
            SelectStage::Empty => "Ground select: drag a box on the ground (plane normal = ground normal, projected onto terrain)  Esc exit".to_string(),
            SelectStage::Box(box_state) => format!(
                "Ground box: x {:.1}..{:.1}  z {:.1}..{:.1}   drag again to redraw  Esc exit",
                box_state.start[0].min(box_state.end[0]),
                box_state.start[0].max(box_state.end[0]),
                box_state.start[1].min(box_state.end[1]),
                box_state.start[1].max(box_state.end[1]),
            ),
        }
    }

    fn banner(&self) -> String {
        "BUILD MODE · GROUND SELECT — Esc/B exit".to_string()
    }

    fn hints(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Drag", "Draw ground box".to_string()),
            ("RMB", "Cancel box".to_string()),
        ]
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
