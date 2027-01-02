//! Staged parametric building and terrain editing (ADR-0023), with a dynamic
//! build-kind extension mechanism (`build_kind.rs`).
//!
//! Each build kind registers a `BuildKind` (metadata + plan factory) in
//! `BuildRegistry`; every plan is a `BuildPlan` trait object with stage-typed
//! enums (wall: Curve/Frame/Volume/Filled; house: Outline/Frame/Hollow/Hollowed;
//! select: Empty/Box). `build.rs` orchestrates generic lifecycle, pointer,
//! rendering, collision, handles, prompts and HUD hints; new kinds only add a
//! module implementing the traits and register it in the plugin.

use std::f32::consts::TAU;

use bevy::camera::RenderTarget;
use bevy::image::Image;
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ludifex_bevy::{
    AuxMode, LudifexConsole, LudifexModes, LudifexObstacles, LudifexWorld, MainMode,
    TerrainSculptMode,
};
use ludifex_world::{Command, HeightMap, SculptMode, apply};

use crate::FollowCamera;
use crate::build_enclosure::EnclosureKind;
use crate::build_kind::{
    BuildKey, BuildPlan, BuildRegistry, BuiltObstacles, DeleteOutcome, HANDLE_HIT, PointerCtx,
    StagedBuildingInputs, push_ground_line,
};
use crate::build_roof::RoofKind;
use crate::build_select::SelectKind;
use crate::build_wall::{FenceKind, WallKind};
use crate::lowpoly::FlatMesh;
use crate::viewport_frame::{ViewportFrame, ray_from_screen, world_to_frame_screen};

pub(crate) use crate::build_kind::LineSegments;

/// Build ground-cursor cross arm length in render-target pixels; converted to
/// world units from the camera so its on-screen size is distance-invariant.
pub(crate) const BUILD_CURSOR_ARM_PIXELS: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BuildMode {
    #[default]
    Idle,
    Radial,
    Terrain,
    /// One of the registered build kinds is active; `BuildState::active_kind`
    /// names it.
    Kind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TerrainEdit {
    pub point: [f32; 2],
    pub radius: f64,
}

#[derive(Resource, Default)]
pub(crate) struct BuildState {
    pub mode: BuildMode,
    pub active_kind: Option<&'static str>,
    pub active_ground_pointer: bool,
    pub plans: Vec<Box<dyn BuildPlan>>,
    pub selected: Option<usize>,
    pub terrain: Option<TerrainEdit>,
    pub cursor_ground: Option<[f32; 2]>,
    pub revision: u64,
}

impl BuildState {
    pub(crate) fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn open_radial(&mut self) {
        self.mode = BuildMode::Radial;
        self.selected = None;
        self.touch();
    }

    pub(crate) fn toggle_terrain(&mut self) {
        if self.mode == BuildMode::Terrain {
            self.mode = BuildMode::Idle;
            self.terrain = None;
        } else {
            self.mode = BuildMode::Terrain;
            self.terrain = None;
            self.selected = None;
        }
        self.touch();
    }

    /// Enter a registered build kind by id, creating a fresh plan instance.
    pub(crate) fn choose_kind(&mut self, registry: &BuildRegistry, id: &str) -> bool {
        let Some(kind) = registry.get(id) else {
            return false;
        };
        let kind_id = kind.id();
        let ground_pointer = kind.ground_pointer();
        self.plans.push(kind.create_plan());
        self.selected = Some(self.plans.len() - 1);
        self.active_kind = Some(kind_id);
        self.active_ground_pointer = ground_pointer;
        self.mode = BuildMode::Kind;
        self.terrain = None;
        self.touch();
        true
    }

    /// Enter the kind at the 1-based radial hotkey position.
    pub(crate) fn choose_kind_index(&mut self, registry: &BuildRegistry, one_based: usize) -> bool {
        let Some(id) = registry.id_at(one_based) else {
            return false;
        };
        self.choose_kind(registry, id)
    }

    pub(crate) fn selected_plan<'a>(&'a self) -> Option<&'a (dyn BuildPlan + 'static)> {
        self.selected
            .and_then(|index| self.plans.get(index).map(|plan| plan.as_ref()))
    }

    pub(crate) fn selected_plan_mut<'a>(&'a mut self) -> Option<&'a mut (dyn BuildPlan + 'static)> {
        self.selected
            .and_then(|index| self.plans.get_mut(index).map(|plan| plan.as_mut()))
    }

    /// Export every plan's user inputs at every stage for scene persistence.
    pub(crate) fn staged_plans(&self) -> Vec<StagedBuildingInputs> {
        self.plans
            .iter()
            .filter_map(|plan| plan.staged_data())
            .collect()
    }

    /// Rebuild build-editor plans from persisted staged inputs.
    pub(crate) fn restore_staged_plans(
        &mut self,
        registry: &BuildRegistry,
        data: &[StagedBuildingInputs],
    ) {
        self.mode = BuildMode::Idle;
        self.active_kind = None;
        self.selected = None;
        self.terrain = None;
        self.plans.clear();
        for item in data {
            let Some(kind) = registry.get(&item.kind) else {
                continue;
            };
            let mut plan = kind.create_plan();
            if plan.restore_staged(item) {
                self.plans.push(plan);
            }
        }
        self.touch();
    }

    #[cfg(test)]
    pub(crate) fn selected_stage(&self) -> Option<u8> {
        self.selected_plan().map(|plan| plan.stage())
    }

    pub(crate) fn selected_hints(&self) -> Vec<(&'static str, String)> {
        self.selected_plan()
            .map(|plan| plan.hints())
            .unwrap_or_default()
    }

    /// Leave build/terrain mode completely (B toggle / Esc). Plan geometry is
    /// kept and stays re-enterable.
    pub(crate) fn exit_mode(&mut self) {
        if self.mode == BuildMode::Idle {
            return;
        }
        self.mode = BuildMode::Idle;
        self.selected = None;
        self.terrain = None;
        self.cursor_ground = None;
        self.touch();
    }

    /// `Esc` / right click: mutate/deselect the active plan or leave the mode.
    pub(crate) fn cancel_or_exit(&mut self) {
        match self.mode {
            BuildMode::Kind => {
                if let Some(index) = self.selected {
                    let discard = self.plans[index].should_discard_on_cancel();
                    let exit_after = self.plans[index].exit_when_deselected();
                    if discard {
                        self.plans.remove(index);
                        self.selected = None;
                        if exit_after {
                            self.mode = BuildMode::Idle;
                        }
                    } else if !self.plans[index].clear_on_cancel() {
                        self.selected = None;
                        if exit_after {
                            self.mode = BuildMode::Idle;
                        }
                    }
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
            BuildMode::Radial => self.mode = BuildMode::Idle,
            BuildMode::Idle => return,
        }
        self.touch();
    }

    /// `Enter`: confirm the current stage of the selected plan.
    pub(crate) fn confirm_stage(&mut self) {
        if self.selected_plan_mut().is_some_and(|plan| plan.confirm()) {
            self.touch();
        }
    }

    /// Delete the latest stage of the selected (or most recent) plan.
    pub(crate) fn delete_latest_stage(&mut self) {
        if self.selected.is_none() {
            self.selected = self
                .active_kind
                .and_then(|kind| self.plans.iter().rposition(|plan| plan.kind_id() == kind));
        }
        let Some(index) = self.selected else {
            return;
        };
        match self.plans[index].delete_latest() {
            DeleteOutcome::Unchanged => {}
            DeleteOutcome::Changed => self.touch(),
            DeleteOutcome::Remove => {
                self.plans.remove(index);
                self.selected = None;
                self.touch();
            }
        }
    }

    pub(crate) fn delete_all(&mut self) {
        self.plans.clear();
        self.selected = None;
        self.touch();
    }

    /// Send a generic key to the selected plan.
    pub(crate) fn key(&mut self, key: BuildKey) -> bool {
        let changed = self.selected_plan_mut().is_some_and(|plan| plan.key(key));
        if changed {
            self.touch();
        }
        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragKind {
    TerrainHandle,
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

pub(crate) fn register_builtin_kinds(registry: &mut BuildRegistry) {
    let _ = registry.register(Box::new(WallKind));
    let _ = registry.register(Box::new(EnclosureKind));
    let _ = registry.register(Box::new(SelectKind));
    let _ = registry.register(Box::new(FenceKind));
    let _ = registry.register(Box::new(RoofKind));
}

pub struct LudifexBuildPlugin;

impl Plugin for LudifexBuildPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuildState>()
            .init_resource::<BuildDrag>()
            .init_resource::<BuildRegistry>()
            .insert_resource(BuildLineStyle::from_env());
        {
            let mut registry = app.world_mut().resource_mut::<BuildRegistry>();
            register_builtin_kinds(&mut registry);
        }
        app.add_systems(Startup, spawn_build_visuals).add_systems(
            Update,
            (
                sync_main_mode_with_build,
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
    let wall_faded = materials.add(StandardMaterial {
        base_color: Color::srgba(0.62, 0.59, 0.53, 0.30),
        alpha_mode: bevy::material::AlphaMode::Blend,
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
        .spawn((
            MeshMaterial3d(wall_material.clone()),
            Visibility::Hidden,
            crate::occlusion::BuiltOccluder {
                normal: wall_material,
                faded: wall_faded,
            },
        ))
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
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            bottom: px(96),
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

fn sync_main_mode_with_build(modes: Res<LudifexModes>, mut state: ResMut<BuildState>) {
    // Build is an auxiliary mode of Observer; the locked top-down viewport bounds
    // the buildable area.
    if modes.build_active() {
        if state.mode == BuildMode::Idle {
            state.open_radial();
        }
    } else if state.mode != BuildMode::Idle {
        state.exit_mode();
    }
}

fn build_hotkeys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    console: Res<LudifexConsole>,
    registry: Res<BuildRegistry>,
    mut state: ResMut<BuildState>,
    mut drag: ResMut<BuildDrag>,
    mut modes: ResMut<LudifexModes>,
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
        if modes.main != MainMode::Observer {
            return;
        }
        let build_loaded = modes.has_aux(AuxMode::Build);
        if ctrl {
            if state.mode == BuildMode::Terrain {
                state.exit_mode();
                let _ = modes.set_aux(AuxMode::Build, false);
            } else {
                state.toggle_terrain();
                let _ = modes.set_aux(AuxMode::Build, true);
            }
        } else if state.mode == BuildMode::Idle {
            state.open_radial();
            let _ = modes.set_aux(AuxMode::Build, true);
        } else {
            state.exit_mode();
            if build_loaded {
                let _ = modes.set_aux(AuxMode::Build, false);
            }
        }
        drag.reset();
        return;
    }
    if state.mode == BuildMode::Radial {
        let digit_keys = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        for (index, key) in digit_keys.into_iter().enumerate() {
            if keys.just_pressed(key) && state.choose_kind_index(&registry, index + 1) {
                drag.reset();
                break;
            }
        }
    } else if state.mode == BuildMode::Kind {
        let routed: [(KeyCode, BuildKey); 7] = [
            (KeyCode::KeyC, BuildKey::ToggleClosed),
            (KeyCode::Digit1, BuildKey::Digit1),
            (KeyCode::Digit2, BuildKey::Digit2),
            (KeyCode::Digit3, BuildKey::Digit3),
            (KeyCode::KeyR, BuildKey::Cycle),
            (KeyCode::KeyI, BuildKey::Subdivide),
            (KeyCode::KeyX, BuildKey::DeletePartition),
        ];
        for (code, key) in routed {
            if keys.just_pressed(code) {
                state.key(key);
                if code == KeyCode::KeyC {
                    drag.reset();
                }
            }
        }
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        state.confirm_stage();
        drag.reset_accumulators();
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.exit_mode();
        drag.reset();
        let _ = modes.set_aux(AuxMode::Build, false);
    }
    if keys.just_pressed(KeyCode::Delete) || keys.just_pressed(KeyCode::Backspace) {
        if shift {
            state.delete_all();
        } else {
            state.delete_latest_stage();
        }
        drag.reset();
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
    keys: Option<Res<ButtonInput<KeyCode>>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut motion: MessageReader<MouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    windows: Query<&Window, With<PrimaryWindow>>,
    frames: Res<ViewportFrame>,
    cameras: Query<(&Camera, &GlobalTransform), With<FollowCamera>>,
    console: Res<LudifexConsole>,
    registry: Res<BuildRegistry>,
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
    // Build thickness convention: positive = wheel up = thicker. The platform
    // scroll delta is inverted here once so every thickness control (wall,
    // fence, tent/roof) uses the same "wheel up thickens" sign.
    let mut wheel_scroll = 0.0f32;
    for event in wheel.read() {
        wheel_scroll -= match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 60.0,
        };
    }
    if console.open || console.help_open || state.mode == BuildMode::Idle {
        drag.reset();
        return;
    }
    let alt = keys
        .as_ref()
        .is_some_and(|keys| keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight));
    if alt {
        // Alt is the Observer camera modifier (Alt+wheel zoom, Alt+mouse
        // rotate); build editing pauses so the camera never edits the plan.
        drag.reset();
        return;
    }
    let Some(window) = windows.iter().next() else {
        return;
    };
    let cursor = window.cursor_position();
    let cursor_ground = cursor.and_then(|c| ground_point(&frames, &cameras, &world.0, c));
    let hover = if state.mode == BuildMode::Kind && state.active_ground_pointer {
        cursor_ground
    } else {
        None
    };
    if state.cursor_ground != hover {
        state.cursor_ground = hover;
        state.touch();
    }

    match state.mode {
        BuildMode::Idle | BuildMode::Radial => {}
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
        BuildMode::Kind => {
            let map = world.0.heightmap();
            let ground_at = |c: Vec2| ground_point(&frames, &cameras, &world.0, c);
            let plane_at = |c: Vec2, y: f32| plane_ground_point(&frames, &cameras, c, y);
            let project = |p: Vec3| project_point(&frames, &cameras, p);
            let left_pressed = buttons.just_pressed(MouseButton::Left);
            let left_released = buttons.just_released(MouseButton::Left);
            let left_held = buttons.pressed(MouseButton::Left);
            let right_pressed = buttons.just_pressed(MouseButton::Right);
            let mut ctx = PointerCtx {
                cursor,
                point: cursor_ground,
                left_pressed,
                left_released,
                left_held,
                mdx,
                mdy,
                wheel: wheel_scroll,
                map,
                ground_at: &ground_at,
                plane_at: &plane_at,
                accum_x: drag.accum_x,
                accum_y: drag.accum_y,
                accum_wheel: drag.accum_wheel,
            };
            let mut consumed = false;
            if left_pressed {
                if let Some(index) = state.selected {
                    let handles = map
                        .map(|map| state.plans[index].handles(map))
                        .unwrap_or_default();
                    if let Some(cursor) = cursor {
                        for handle in handles {
                            if let Some(screen) = project(handle.position)
                                && screen.distance(cursor) <= HANDLE_HIT
                            {
                                state.plans[index].handle_press(handle.id, &mut ctx);
                                consumed = true;
                                state.touch();
                                break;
                            }
                        }
                    }
                }
                if !consumed
                    && ctx.point.is_some()
                    && let Some(index) = state.selected
                    && state.plans[index].pre_click(&mut ctx)
                {
                    consumed = true;
                    state.touch();
                }
                if !consumed
                    && let Some(point) = ctx.point
                    && let Some(index) = state
                        .plans
                        .iter()
                        .rposition(|plan| map.is_some_and(|map| plan.hit_test(point, map)))
                {
                    state.selected = Some(index);
                    state.plans[index].select_click(&mut ctx);
                    consumed = true;
                    state.touch();
                }
                if !consumed
                    && state.selected.is_none()
                    && let Some(kind_id) = state.active_kind
                    && let Some(kind) = registry.get(kind_id)
                {
                    state.plans.push(kind.create_plan());
                    state.selected = Some(state.plans.len() - 1);
                    state.active_ground_pointer = kind.ground_pointer();
                    state.touch();
                }
                ctx.left_pressed = left_pressed && !consumed;
            }
            if right_pressed {
                state.cancel_or_exit();
                drag.reset();
            } else if let Some(index) = state.selected {
                if state.plans[index].pointer(&mut ctx) {
                    state.touch();
                }
                drag.accum_x = ctx.accum_x;
                drag.accum_y = ctx.accum_y;
                drag.accum_wheel = ctx.accum_wheel;
            }
        }
    }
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
    for plan in &state.plans {
        plan.fill(&mut wall_solid, map);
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
    let Some((camera_transform, projection, target)) = cameras.iter().next() else {
        return;
    };
    let (eye, target_height, fov_y) =
        crate::screen_lines::view_line_metrics(camera_transform, projection, target, &images);
    let mut segments = LineSegments::default();
    for plan in &state.plans {
        plan.wire(&mut segments, map);
    }
    if state.mode == BuildMode::Kind && state.active_ground_pointer {
        build_cursor_cross(
            &mut segments,
            state.cursor_ground,
            map,
            eye,
            target_height,
            fov_y,
        );
    }
    if let Some(selection) = &state.terrain {
        build_influence_ring(&mut segments, selection, map);
    }
    if segments.segments.is_empty() {
        commands
            .entity(visuals.line_entity)
            .insert(Visibility::Hidden);
        return;
    }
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

/// Regenerates collision volumes for all plans from the current build state.
fn sync_build_obstacles(
    state: Res<BuildState>,
    world: Res<LudifexWorld>,
    mut obstacles: ResMut<LudifexObstacles>,
) {
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let mut built = BuiltObstacles::default();
    for plan in &state.plans {
        plan.obstacles(&mut built, map);
    }
    if obstacles.built_cylinders != built.cylinders
        || obstacles.built_segments != built.segments
        || obstacles.built_boxes != built.boxes
    {
        obstacles.built_cylinders = built.cylinders;
        obstacles.built_segments = built.segments;
        obstacles.built_boxes = built.boxes;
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
                      position: Option<(Vec3, f32)>| {
        if let Ok((mut transform, mut visibility)) = transforms.get_mut(entity) {
            if let Some((position, scale)) = position {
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
            Some((
                Vec3::new(
                    selection.point[0],
                    map.height_at(selection.point[0], selection.point[1]) + 0.7,
                    selection.point[1],
                ),
                1.0,
            ))
        })
    } else {
        None
    };
    set_handle(&mut transforms, visuals.terrain_handle, terrain_position);

    let mut move_pos = None;
    let mut squash_pos = None;
    let mut rotate_pos = None;
    if state.mode == BuildMode::Kind
        && let Some(plan) = state.selected_plan()
        && let Some(map) = world.0.heightmap()
    {
        for handle in plan.handles(map) {
            match handle.id {
                "move" => move_pos = Some((handle.position, handle.scale)),
                "squash" => squash_pos = Some((handle.position, handle.scale)),
                "rotate" => rotate_pos = Some((handle.position, handle.scale)),
                _ => {}
            }
        }
    }
    set_handle(&mut transforms, visuals.move_handle, move_pos);
    set_handle(&mut transforms, visuals.squash_handle, squash_pos);
    set_handle(&mut transforms, visuals.rotate_handle, rotate_pos);
}

fn sync_build_ui(
    state: Res<BuildState>,
    registry: Res<BuildRegistry>,
    mut prompt: Query<&mut Text, (With<BuildPromptText>, Without<BuildBannerText>)>,
    mut banner: Query<&mut Text, With<BuildBannerText>>,
) {
    let text = prompt_text(&state, &registry);
    for mut prompt in &mut prompt {
        **prompt = text.clone();
    }
    let banner_text = mode_banner(&state, &registry);
    for mut banner in &mut banner {
        **banner = banner_text.clone();
    }
}

pub(crate) fn radial_prompt(registry: &BuildRegistry) -> String {
    let list: Vec<String> = registry
        .ordered()
        .enumerate()
        .map(|(index, kind)| format!("{} {}", index + 1, kind.label()))
        .collect();
    format!(
        "Build: {}   (1-{} · Tab next mode · Esc default mode)",
        list.join("  "),
        registry.len()
    )
}

fn prompt_text(state: &BuildState, registry: &BuildRegistry) -> String {
    match state.mode {
        BuildMode::Idle => String::new(),
        BuildMode::Radial => radial_prompt(registry),
        BuildMode::Terrain => match state.terrain {
            None => "Terrain edit: click ground to pick a vertex  (Esc exit)".to_string(),
            Some(selection) => format!(
                "Terrain vertex {:.0},{:.0}  radius {:.1}  drag handle: left/right radius, up/down height  (Esc deselect)",
                selection.point[0], selection.point[1], selection.radius
            ),
        },
        BuildMode::Kind => {
            if let Some(plan) = state.selected_plan() {
                plan.prompt()
            } else {
                let label = state
                    .active_kind
                    .and_then(|id| registry.get(id))
                    .map(|kind| kind.label())
                    .unwrap_or("Build");
                format!("{label}: click ground to start  Esc exit")
            }
        }
    }
}

fn mode_banner(state: &BuildState, registry: &BuildRegistry) -> String {
    match state.mode {
        BuildMode::Idle => String::new(),
        BuildMode::Radial => "BUILD MODE · pick a category (Esc default mode)".to_string(),
        BuildMode::Terrain => "TERRAIN EDIT MODE — Ctrl-B/Esc exit".to_string(),
        BuildMode::Kind => {
            if let Some(plan) = state.selected_plan() {
                plan.banner()
            } else {
                let label = state
                    .active_kind
                    .and_then(|id| registry.get(id))
                    .map(|kind| kind.label())
                    .unwrap_or("BUILD");
                format!("BUILD MODE · {} — Esc/B exit", label.to_uppercase())
            }
        }
    }
}

pub(crate) fn build_cursor_cross(
    mesh: &mut LineSegments,
    cursor: Option<[f32; 2]>,
    map: &HeightMap,
    eye: Vec3,
    target_height: f32,
    fov_y: f32,
) {
    let Some(center) = cursor else {
        return;
    };
    // World-size the cross from the current camera so its screen size stays
    // constant: far cameras keep the cursor readable instead of shrinking it.
    let world = Vec3::new(
        center[0],
        map.height_at(center[0], center[1]),
        center[1],
    );
    let arm = crate::screen_lines::world_units_per_pixel(world, eye, target_height, fov_y)
        * BUILD_CURSOR_ARM_PIXELS;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_enclosure::{
        EnclosurePlan, EnclosureStage, Foundation, FoundationShape, foundations_adjacent,
        point_in_foundation,
    };
    use crate::build_kind::{
        BuildHandleSpec, BuildKind, BuiltObstacles, CHI_METERS, CUN_METERS, CUN_PER_CHI,
        DEFAULT_HEIGHT, DEFAULT_THICKNESS, DeleteOutcome, MIN_HEIGHT, MIN_THICKNESS, UNIT_STEP,
        dist2, format_length,
    };
    use crate::build_select::{GroundBox, SelectPlan, SelectStage};
    use crate::build_wall::{CurvePoint, WallPlan, WallStage, sample_curve};
    use std::any::Any;

    fn registry() -> BuildRegistry {
        let mut registry = BuildRegistry::default();
        register_builtin_kinds(&mut registry);
        registry
    }

    fn choose_state(kind: &str) -> BuildState {
        let registry = registry();
        let mut state = BuildState::default();
        state.open_radial();
        assert!(state.choose_kind(&registry, kind));
        state
    }

    fn wall_plan(state: &BuildState) -> &WallPlan {
        state
            .selected_plan()
            .unwrap()
            .as_any()
            .downcast_ref::<WallPlan>()
            .unwrap()
    }

    fn wall_plan_mut(state: &mut BuildState) -> &mut WallPlan {
        state
            .selected_plan_mut()
            .unwrap()
            .as_any_mut()
            .downcast_mut::<WallPlan>()
            .unwrap()
    }

    fn house_plan(state: &BuildState) -> &EnclosurePlan {
        state
            .selected_plan()
            .unwrap()
            .as_any()
            .downcast_ref::<EnclosurePlan>()
            .unwrap()
    }

    fn house_plan_mut(state: &mut BuildState) -> &mut EnclosurePlan {
        state
            .selected_plan_mut()
            .unwrap()
            .as_any_mut()
            .downcast_mut::<EnclosurePlan>()
            .unwrap()
    }

    fn route_points(points: &[[f32; 2]]) -> Vec<CurvePoint> {
        points
            .iter()
            .map(|point| CurvePoint {
                point: *point,
                handle: [0.0, 0.0],
            })
            .collect()
    }

    #[test]
    fn wall_stages_confirm_adjust_with_locked_units_and_delete_latest() {
        let mut state = choose_state("wall");
        wall_plan_mut(&mut state).stage = WallStage::Curve {
            route: route_points(&[[0.0, 0.0], [10.0, 0.0]]),
            closed: false,
            grab_offset: None,
        };
        assert_eq!(state.selected_stage(), Some(0));
        assert_eq!(wall_plan(&state).route().len(), 2);
        state.confirm_stage();
        assert_eq!(state.selected_stage(), Some(1));
        wall_plan_mut(&mut state).step_dimensions(3, 4);
        let (thickness, height) = wall_plan(&state).dimensions().unwrap();
        assert!((thickness - (DEFAULT_THICKNESS + 3.0 * UNIT_STEP)).abs() < 1e-5);
        assert!((height - (DEFAULT_HEIGHT + 4.0 * UNIT_STEP)).abs() < 1e-5);
        wall_plan_mut(&mut state).step_dimensions(-1000, -1000);
        let (thickness, height) = wall_plan(&state).dimensions().unwrap();
        assert!((thickness - MIN_THICKNESS).abs() < 1e-5);
        assert!((height - MIN_HEIGHT).abs() < 1e-5);
        state.confirm_stage();
        assert_eq!(state.selected_stage(), Some(2));
        state.confirm_stage();
        assert_eq!(state.selected_stage(), Some(3));

        state.cancel_or_exit();
        assert_eq!(state.mode, BuildMode::Kind);
        assert!(state.selected.is_none());
        let map = HeightMap::new_flat(64, 1.0, 0.0);
        assert!(state.plans[0].hit_test([5.0, 0.0], &map));
        state.delete_latest_stage();
        assert_eq!(state.selected_stage(), Some(2));
        state.delete_latest_stage();
        assert_eq!(state.selected_stage(), Some(1));
        let (thickness, _) = wall_plan(&state).dimensions().unwrap();
        assert!((thickness - DEFAULT_THICKNESS).abs() < 1e-5);
        state.delete_latest_stage();
        assert!(state.plans.is_empty());
    }

    #[test]
    fn curve_handles_bend_the_route_and_wall_volume_is_positive() {
        let mut state = choose_state("wall");
        let mut route = route_points(&[[0.0, 0.0], [10.0, 0.0]]);
        wall_plan_mut(&mut state).stage = WallStage::Curve {
            route: route.clone(),
            closed: false,
            grab_offset: None,
        };
        state.confirm_stage();
        let straight = wall_plan(&state).volume();
        assert!(straight > 0.0);
        route[1].handle = [0.0, 4.0];
        let mut wall = WallPlan::new();
        wall.stage = WallStage::Frame {
            route,
            closed: false,
            thickness: DEFAULT_THICKNESS,
            height: DEFAULT_HEIGHT,
        };
        let bend = sample_curve(wall.route(), false);
        let min_z = bend.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert!(min_z < -1.0, "bezier handle pulls the curve out ({min_z})");
        assert!(wall.volume() >= straight);
    }

    #[test]
    fn human_scale_units_are_duodecimal_and_wall_defaults_to_face_width() {
        assert_eq!(CUN_PER_CHI, 12);
        assert!((CHI_METERS - 0.30).abs() < 1e-6);
        assert!((CHI_METERS / CUN_METERS - 12.0).abs() < 1e-5);
        assert!((DEFAULT_THICKNESS - 0.15).abs() < 1e-6);
        assert!((DEFAULT_HEIGHT - 3.0).abs() < 1e-6);
        assert_eq!(format_length(0.15), "6寸 (0.15m)");
        assert_eq!(format_length(0.30), "1尺 (0.30m)");
        assert_eq!(format_length(3.0), "10尺 (3.00m)");
    }

    #[test]
    fn wall_route_can_be_closed_like_a_cyclic_curve() {
        let mut state = choose_state("wall");
        wall_plan_mut(&mut state).stage = WallStage::Curve {
            route: route_points(&[[0.0, 0.0], [6.0, 0.0], [6.0, 6.0]]),
            closed: false,
            grab_offset: None,
        };
        let open_length: f32 = sample_curve(wall_plan(&state).route(), false)
            .windows(2)
            .map(|pair| dist2(pair[0], pair[1]))
            .sum();
        assert!(state.key(BuildKey::ToggleClosed));
        assert!(wall_plan(&state).closed());
        let closed = sample_curve(wall_plan(&state).route(), true);
        assert_eq!(closed.first(), closed.last());
        let closed_length: f32 = closed.windows(2).map(|pair| dist2(pair[0], pair[1])).sum();
        assert!(closed_length > open_length + 5.0);
        assert!(state.key(BuildKey::ToggleClosed));
        assert!(!wall_plan(&state).closed());
    }

    #[test]
    fn exit_mode_leaves_build_completely_and_select_mode_clears_a_ground_box() {
        let mut state = choose_state("wall");
        wall_plan_mut(&mut state).stage = WallStage::Curve {
            route: route_points(&[[0.0, 0.0], [4.0, 0.0]]),
            closed: false,
            grab_offset: None,
        };
        assert_eq!(state.mode, BuildMode::Kind);
        state.exit_mode();
        assert_eq!(state.mode, BuildMode::Idle);
        assert!(state.selected.is_none());
        assert_eq!(state.plans.len(), 1, "plan geometry is kept for re-entry");

        let registry = registry();
        state.open_radial();
        assert!(state.choose_kind(&registry, "select"));
        assert_eq!(state.mode, BuildMode::Kind);
        assert!(!state.active_ground_pointer);
        let select = state
            .selected_plan_mut()
            .unwrap()
            .as_any_mut()
            .downcast_mut::<SelectPlan>()
            .unwrap();
        select.stage = SelectStage::Box(GroundBox {
            start: [1.0, 2.0],
            end: [5.0, 6.0],
            ground_y: 0.0,
        });
        state.cancel_or_exit();
        assert_eq!(state.mode, BuildMode::Kind, "first cancel clears the box");
        assert_eq!(
            state
                .selected_plan()
                .unwrap()
                .as_any()
                .downcast_ref::<SelectPlan>()
                .unwrap()
                .stage,
            SelectStage::Empty
        );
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
        let mut state = choose_state("enclosure");
        {
            let house = house_plan_mut(&mut state);
            assert_eq!(house.add_foundation([0.0, 0.0]), Some(0));
            assert_eq!(house.add_foundation([3.9, 0.0]), Some(1));
            let foundations = &house.foundations_mut().unwrap().0;
            assert!(foundations_adjacent(&foundations[0], &foundations[1]));
            assert!(point_in_foundation(&foundations[0], [1.0, 0.5]));
        }
        let map = HeightMap::new_flat(64, 1.0, 0.0);
        assert!(house_plan(&state).hit_test([3.9, 0.0], &map));
        let house = house_plan_mut(&mut state);
        *house.foundations_mut().unwrap().1 = Some(0);
        assert!(house.delete_partition());
        let foundations = &house.foundations_mut().unwrap().0;
        assert!(!foundations[0].partition);
        assert!(foundations[1].partition);
    }

    #[test]
    fn interior_subdivision_splits_a_foundation_into_two_adjacent_rooms() {
        let mut state = choose_state("enclosure");
        let house = house_plan_mut(&mut state);
        house.add_foundation([0.0, 0.0]);
        assert!(house.subdivide_foundation());
        let foundations = &house.foundations_mut().unwrap().0;
        assert_eq!(foundations.len(), 2);
        assert_eq!(foundations[0].half[0], 1.0);
        assert_eq!(foundations[1].half[0], 1.0);
        assert!(foundations_adjacent(&foundations[0], &foundations[1]));
        assert!(foundations[0].partition && foundations[1].partition);
    }

    #[test]
    fn wall_frame_stage_renders_only_its_own_wire() {
        let map = HeightMap::dev(3);
        let route = route_points(&[[40.0, 40.0], [44.0, 41.0]]);
        let frame = WallPlan {
            stage: WallStage::Frame {
                route: route.clone(),
                closed: false,
                thickness: DEFAULT_THICKNESS,
                height: DEFAULT_HEIGHT,
            },
            variant: crate::build_wall::WallVariant::Wall,
        };
        let volume = WallPlan {
            stage: WallStage::Volume {
                route: route.clone(),
                closed: false,
                thickness: DEFAULT_THICKNESS,
                height: DEFAULT_HEIGHT,
            },
            variant: crate::build_wall::WallVariant::Wall,
        };
        let curve = WallPlan {
            stage: WallStage::Curve {
                route,
                closed: false,
                grab_offset: None,
            },
            variant: crate::build_wall::WallVariant::Wall,
        };
        let filled = WallPlan {
            stage: WallStage::Filled {
                route: route_points(&[[40.0, 40.0], [44.0, 41.0]]),
                closed: false,
                thickness: DEFAULT_THICKNESS,
                height: DEFAULT_HEIGHT,
            },
            variant: crate::build_wall::WallVariant::Wall,
        };
        let mut frame_stage = LineSegments::default();
        frame.wire(&mut frame_stage, &map);
        let mut volume_stage = LineSegments::default();
        volume.wire(&mut volume_stage, &map);
        assert_eq!(frame_stage.segments, volume_stage.segments);
        let mut curve_stage = LineSegments::default();
        curve.wire(&mut curve_stage, &map);
        assert!(!curve_stage.segments.is_empty());
        assert_ne!(curve_stage.segments, frame_stage.segments);
        let mut filled_stage = LineSegments::default();
        filled.wire(&mut filled_stage, &map);
        assert!(filled_stage.segments.is_empty());
        let mut solid = FlatMesh::default();
        filled.fill(&mut solid, &map);
        assert!(!solid.is_empty());
        let mut empty_solid = FlatMesh::default();
        frame.fill(&mut empty_solid, &map);
        assert!(empty_solid.is_empty());
    }

    #[test]
    fn house_stages_confirm_and_height_steps_by_unit() {
        let mut house = EnclosurePlan::new();
        let index = house.add_foundation([0.0, 0.0]).unwrap();
        assert_eq!(index, 0);
        assert!(house.confirm());
        assert_eq!(house.stage(), 1);
        assert!(house.step_height(2));
        let EnclosureStage::Frame { height, .. } = &house.stage else {
            panic!("expected frame stage");
        };
        assert!((*height - (DEFAULT_HEIGHT + 2.0 * UNIT_STEP)).abs() < 1e-5);
        assert!(house.step_height(-1000));
        let EnclosureStage::Frame { height, .. } = &house.stage else {
            panic!("expected frame stage");
        };
        assert!((*height - MIN_HEIGHT).abs() < 1e-5);
        assert!(house.confirm());
        assert_eq!(house.stage(), 2);
        assert!(house.confirm());
        assert_eq!(house.stage(), 3);
        assert_eq!(house.delete_latest(), DeleteOutcome::Changed);
        assert_eq!(house.stage(), 2);
        assert_eq!(house.delete_latest(), DeleteOutcome::Changed);
        assert_eq!(house.stage(), 1);
        let EnclosureStage::Frame { height, .. } = &house.stage else {
            panic!("expected frame stage");
        };
        assert!((*height - DEFAULT_HEIGHT).abs() < 1e-5);
        assert_eq!(house.delete_latest(), DeleteOutcome::Changed);
        assert_eq!(house.stage(), 0);
        assert!(house.foundations().is_empty());
    }

    fn foundation_sample() -> Foundation {
        Foundation {
            shape: FoundationShape::Square,
            center: [0.0, 0.0],
            half: [2.0, 2.0],
            rotation: 0.0,
            partition: true,
        }
    }

    #[test]
    fn foundation_helpers_keep_their_geometry_contract() {
        let a = foundation_sample();
        let mut b = foundation_sample();
        b.center = [3.9, 0.0];
        assert!(foundations_adjacent(&a, &b));
        assert!(point_in_foundation(&a, [1.0, 0.5]));
        assert!(!point_in_foundation(&a, [5.0, 5.0]));
    }

    struct PingPlan {
        stage: u8,
        touched_wire: bool,
    }

    impl BuildPlan for PingPlan {
        fn kind_id(&self) -> &'static str {
            "ping"
        }
        fn stage(&self) -> u8 {
            self.stage
        }
        fn confirm(&mut self) -> bool {
            self.stage += 1;
            true
        }
        fn wire(&self, out: &mut LineSegments, _map: &HeightMap) {
            if self.touched_wire {
                out.push(Vec3::ZERO, Vec3::X);
            }
        }
        fn hints(&self) -> Vec<(&'static str, String)> {
            vec![("Enter", format!("Ping stage {}", self.stage))]
        }
        fn prompt(&self) -> String {
            format!("ping {}", self.stage)
        }
        fn banner(&self) -> String {
            "PING".to_string()
        }
        fn handles(&self, _map: &HeightMap) -> Vec<BuildHandleSpec> {
            Vec::new()
        }
        fn obstacles(&self, _out: &mut BuiltObstacles, _map: &HeightMap) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    struct PingKind;

    impl BuildKind for PingKind {
        fn id(&self) -> &'static str {
            "ping"
        }
        fn label(&self) -> &'static str {
            "Ping"
        }
        fn ground_pointer(&self) -> bool {
            false
        }
        fn create_plan(&self) -> Box<dyn BuildPlan> {
            Box::new(PingPlan {
                stage: 0,
                touched_wire: true,
            })
        }
    }

    #[test]
    fn registry_supports_dynamic_kinds_without_changing_core() {
        let mut registry = registry();
        assert_eq!(registry.len(), 5);
        assert_eq!(registry.id_at(1), Some("wall"));
        assert_eq!(registry.id_at(2), Some("enclosure"));
        assert_eq!(registry.id_at(3), Some("select"));
        assert_eq!(registry.id_at(4), Some("fence"));
        assert_eq!(registry.id_at(5), Some("roof"));
        assert_eq!(registry.id_at(6), None);
        registry.register(Box::new(PingKind)).unwrap();
        assert!(registry.register(Box::new(PingKind)).is_err());
        assert_eq!(registry.len(), 6);
        assert_eq!(registry.id_at(6), Some("ping"));
        assert!(registry.get("ping").is_some());
        assert!(radial_prompt(&registry).contains("1 Wall"));
        assert!(radial_prompt(&registry).contains("4 Fence"));
        assert!(radial_prompt(&registry).contains("5 Roof"));
        assert!(radial_prompt(&registry).contains("6 Ping"));

        let mut state = BuildState::default();
        state.open_radial();
        assert!(state.choose_kind_index(&registry, 6));
        assert_eq!(state.mode, BuildMode::Kind);
        assert_eq!(state.active_kind, Some("ping"));
        assert!(!state.active_ground_pointer);
        let before = state.revision;
        state.confirm_stage();
        assert_eq!(state.selected_stage(), Some(1));
        assert!(state.revision > before);
        assert_eq!(
            state.selected_hints(),
            vec![("Enter", "Ping stage 1".to_string())]
        );
        let map = HeightMap::new_flat(32, 1.0, 0.0);
        let mut segments = LineSegments::default();
        for plan in &state.plans {
            plan.wire(&mut segments, &map);
        }
        assert_eq!(segments.segments.len(), 1);
        assert!(prompt_text(&state, &registry).contains("ping 1"));
        assert_eq!(mode_banner(&state, &registry), "PING");
    }
    #[test]
    fn staged_plans_roundtrip_wall_and_house() {
        let registry = registry();
        let mut state = BuildState::default();
        state.open_radial();
        assert!(state.choose_kind(&registry, "wall"));
        wall_plan_mut(&mut state).stage = WallStage::Frame {
            route: vec![
                CurvePoint {
                    point: [1.0, 2.0],
                    handle: [0.5, 0.25],
                },
                CurvePoint {
                    point: [4.0, 2.0],
                    handle: [0.0, 1.0],
                },
            ],
            closed: false,
            thickness: 0.45,
            height: 3.2,
        };
        let wall_data = state.staged_plans();
        assert_eq!(wall_data.len(), 1);
        assert_eq!(wall_data[0].kind, "wall");
        assert_eq!(wall_data[0].stage, 1);
        assert_eq!(wall_data[0].curve.len(), 2);
        assert_eq!(wall_data[0].curve[0].handle, [0.5, 0.25]);
        assert_eq!(wall_data[0].thickness, 0.45);
        assert_eq!(wall_data[0].height, 3.2);
        assert!(wall_data[0].decorations.is_empty());
        assert_eq!(wall_data[0].fill_progress, 0.0);
        wall_plan_mut(&mut state).stage = WallStage::Filled {
            route: match &wall_plan(&state).stage {
                WallStage::Frame { route, .. } => route.clone(),
                _ => unreachable!(),
            },
            closed: false,
            thickness: 0.45,
            height: 3.2,
        };
        let filled = state.staged_plans();
        assert_eq!(filled[0].stage, 3);
        assert_eq!(filled[0].fill_progress, 1.0);

        let mut restored = BuildState::default();
        restored.restore_staged_plans(&registry, &wall_data);
        assert_eq!(restored.plans.len(), 1);
        assert_eq!(restored.staged_plans(), wall_data);

        let mut house = BuildState::default();
        house.open_radial();
        assert!(house.choose_kind(&registry, "enclosure"));
        house_plan_mut(&mut house).stage = EnclosureStage::Hollowed {
            foundations: vec![Foundation {
                shape: FoundationShape::Polygon,
                center: [6.0, 7.0],
                half: [2.0, 1.5],
                rotation: 0.3,
                partition: true,
            }],
            selected_foundation: None,
            height: 5.0,
        };
        let house_data = house.staged_plans();
        assert_eq!(house_data.len(), 1);
        assert_eq!(house_data[0].kind, "enclosure");
        assert_eq!(house_data[0].stage, 3);
        assert_eq!(house_data[0].foundations.len(), 1);
        assert_eq!(house_data[0].foundations[0].shape, "polygon");
        assert_eq!(house_data[0].fill_progress, 1.0);
        let mut restored_house = BuildState::default();
        restored_house.restore_staged_plans(&registry, &house_data);
        assert_eq!(restored_house.plans.len(), 1);
        assert_eq!(restored_house.staged_plans(), house_data);
    }

    #[test]
    fn build_cursor_cross_keeps_constant_screen_size() {
        let map = HeightMap::new_flat(64, 1.0, 0.0);
        let center = [32.0, 32.0];
        for eye in [Vec3::new(32.0, 20.0, 52.0), Vec3::new(32.0, 40.0, 102.0)] {
            let mut mesh = LineSegments::default();
            build_cursor_cross(&mut mesh, Some(center), &map, eye, 900.0, 0.785);
            let reach = mesh
                .segments
                .iter()
                .flat_map(|(a, b)| [*a, *b])
                .map(|point| {
                    (point.x - center[0])
                        .abs()
                        .max((point.z - center[1]).abs())
                })
                .fold(0.0f32, f32::max);
            let pixels = reach
                / crate::screen_lines::world_units_per_pixel(
                    Vec3::new(center[0], 0.0, center[1]),
                    eye,
                    900.0,
                    0.785,
                );
            assert!(
                (pixels - BUILD_CURSOR_ARM_PIXELS).abs() < 0.2,
                "build cursor arm should stay a constant pixel size, got {pixels}"
            );
        }
    }

}
