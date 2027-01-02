//! The ludifex window application: a roaming camera over the default showcase
//! heightfield valley (mountains, carved rivers, rule-based vegetation), with
//! sculpt brushes for terrain, protagonist characters, the `?` help overlay and
//! the `:` command console.
//!
//! Run with `cargo run -p ludifex-app -- [seed]`.

mod animals;
mod asset_mode;
mod build;
mod build_enclosure;
mod build_kind;
mod build_roof;
mod build_select;
mod build_wall;
mod canopy;
mod creature;
mod cursor;
mod teleport_skill;
mod mode_control;
mod grass;
mod hud_keys;
mod humanoid;
mod lowpoly;
mod mannequin;
mod nameplate;
mod occlusion;
mod screen_lines;
mod selection;
mod tree_lifecycle;
mod ui;
mod viewport_frame;
mod wooden;

use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::gltf::GltfAssetLabel;
use bevy::image::Image;
use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh as BevyMesh;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::Msaa;
use bevy::window::WindowPlugin;
use build_kind::{CurvePointInput, StagedBuildingInputs};
use ludifex_bevy::stream::{CommandInputQueue, LudifexStream};
use ludifex_bevy::vocabulary::Command as StreamCommand;
use ludifex_bevy::{
    ActionState, CameraRig, CanopyPlatform, CharacterInfo, ChunkVisibility, CollisionBox,
    CollisionCylinder, CollisionRing, LudifexAction, LudifexCharacters, LudifexConsole,
    LudifexModes, LudifexObstacles, LudifexPlayer, LudifexPlugin, LudifexWorld, MainMode,
    MoveAction, PLAYER_RADIUS, PlayerLocomotion, StreamedTerrainChunk, StreamingFocus,
    TerrainStreaming,
};
use ludifex_kernel::MeshBackend;
use ludifex_logic::{ChildSpec, ProcessLogicHost};
use ludifex_world::{
    DEFAULT_DIRECTIONAL_TREE_SHARE, HeightMap, TreeDefense, VegetationInstance, VegetationKind,
    chunk_coords, chunk_from_coords,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ui::LudifexUiPlugin;

const DEFAULT_SEED: u64 = 2026;

#[derive(Resource, Clone, Copy)]
struct DevSeed(u64);

/// Marker for the camera entity driven by the logical player focus.
#[derive(Component)]
pub(crate) struct FollowCamera;

/// One rendered character; id 0 is the protagonist.
#[derive(Component)]
pub(crate) struct CharacterActor {
    pub id: u32,
}

/// Selection disk parented under a character.
#[derive(Component)]
struct SelectionRing {
    id: u32,
}

/// Last world position of the protagonist when the viewport was locked.
#[derive(Resource)]
pub(crate) struct ProtagonistAnchor(pub(crate) Vec3);

/// Single mesh entity carrying the selected-character ground rings.
#[derive(Resource)]
struct CharacterRingVisual {
    entity: Entity,
    handle: Option<Handle<BevyMesh>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum CharacterModel {
    /// Algorithm-generated symmetric ordinary human.
    Humanoid,
    /// Algorithm-generated symmetric wooden artist's mannequin (comparison).
    WoodenMannequin,
    /// Algorithm-generated quadruped deer (same spec generator as the models).
    Deer,
    /// Grab3D Red Deer Stag rigged GLB, decimated high tier (27k tris).
    Stag,
    /// Grab3D Red Deer Stag rigged GLB, decimated daily tier (2.7k tris).
    StagLight,
    /// Grab3D CC0 Low Poly animal showcase GLB (static, ~2-6k tris).
    LowPolyAnimal,
    /// Humanoid with a flared skirt (female stand-in until gender exists).
    Skirted,
    /// Hero GLB decimated another 10x (2,674 triangles), daily-use tier.
    HeroLightMannequin,
    /// Hero GLB decimated to ~1,000 triangles (1,002 tris), comparison tier.
    Hero1kMannequin,
}

impl CharacterModel {
    fn nameplate_height(&self) -> f32 {
        match self {
            Self::Deer => 1.35,
            Self::Stag | Self::StagLight => 2.6,
            Self::LowPolyAnimal => 2.0,
            _ => 2.05,
        }
    }
}

#[derive(Clone)]
pub(crate) struct CharacterSpawn {
    pub id: u32,
    pub name: String,
    pub protagonist: bool,
    pub model: CharacterModel,
    pub position: [f32; 3],
    pub yaw: f32,
    pub can_fly: bool,
    pub scale: f32,
    pub scene: Option<Handle<WorldAsset>>,
    pub asset_path: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SceneId {
    World,
    Arena,
}

impl SceneId {
    fn file_name(self) -> &'static str {
        match self {
            SceneId::World => "world",
            SceneId::Arena => "arena",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct MapMarker {
    id: u32,
    name: String,
    position: [f32; 3],
}

const MAX_TELEPORT_HISTORY: usize = 20;

#[derive(Resource, Default)]
pub(crate) struct MarkerRegistry {
    markers: Vec<MapMarker>,
    next_id: u32,
    teleport_history: Vec<[f32; 3]>,
    pending_mark: Option<String>,
    pending_teleport: Option<String>,
    pending_airdrop: Option<[f32; 2]>,
}

fn letter_name(mut index: usize) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(b'a' + (index % 26) as u8);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_else(|_| "a".to_string())
}

impl MarkerRegistry {
    fn from_snapshot(snapshot: Option<&SceneSnapshot>) -> Self {
        let markers = snapshot
            .map(|snapshot| snapshot.markers.clone())
            .unwrap_or_default();
        let teleport_history = snapshot
            .map(|snapshot| snapshot.teleport_history.clone())
            .unwrap_or_default();
        let next_id = markers.iter().map(|m| m.id + 1).max().unwrap_or(1);
        Self {
            markers,
            next_id,
            teleport_history,
            pending_mark: None,
            pending_teleport: None,
            pending_airdrop: None,
        }
    }

    /// Next unused marker letter (a, b, ..., z, aa, ...).
    fn next_letter_name(&self) -> String {
        let mut index = 0usize;
        loop {
            let name = letter_name(index);
            if !self
                .markers
                .iter()
                .any(|marker| marker.name.eq_ignore_ascii_case(&name))
            {
                return name;
            }
            index += 1;
        }
    }

    /// Inserts or overwrites a marker by name; returns (id, updated).
    fn upsert_marker(&mut self, name: String, position: [f32; 3]) -> (u32, bool) {
        if let Some(marker) = self
            .markers
            .iter_mut()
            .find(|marker| marker.name.eq_ignore_ascii_case(&name))
        {
            marker.name = name;
            marker.position = position;
            return (marker.id, true);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.markers.push(MapMarker { id, name, position });
        (id, false)
    }

    /// The camp always offers a default teleport target named `home`.
    fn ensure_home(&mut self, position: [f32; 3]) {
        if !self
            .markers
            .iter()
            .any(|marker| marker.name.eq_ignore_ascii_case("home"))
        {
            self.upsert_marker("home".to_string(), position);
        }
    }

    /// Records a teleport destination; #1 is always the most recent target.
    fn record_teleport(&mut self, position: [f32; 3]) {
        self.teleport_history.retain(|point| {
            let dx = point[0] - position[0];
            let dy = point[1] - position[1];
            let dz = point[2] - position[2];
            dx * dx + dy * dy + dz * dz > 1e-4
        });
        self.teleport_history.insert(0, position);
        self.teleport_history.truncate(MAX_TELEPORT_HISTORY);
    }
}

/// A persisted, streamed building. Only placement and dimensions are stored;
/// walls/roof geometry and collision boxes are generated when its chunk loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct BuildingPlacement {
    id: u32,
    #[serde(default)]
    name: String,
    position: [f32; 3],
    yaw: f32,
    width: f32,
    depth: f32,
    height: f32,
    #[serde(default)]
    stages: StagedBuildingInputs,
}

#[derive(Resource, Default)]
pub(crate) struct BuildingRegistry {
    buildings: Vec<BuildingPlacement>,
    next_id: u32,
    pending_add: Option<[f32; 3]>,
    pending_array: Option<String>,
    revision: u64,
}

impl BuildingRegistry {
    fn from_world_snapshot(snapshot: Option<&SceneSnapshot>, _map: &HeightMap) -> Self {
        // Buildings are user data: only records saved by user actions are
        // restored; the world never seeds procedural buildings.
        let buildings = snapshot
            .map(|snapshot| snapshot.buildings.clone())
            .unwrap_or_default();
        let next_id = buildings.iter().map(|b| b.id + 1).max().unwrap_or(1);
        Self {
            buildings,
            next_id,
            pending_add: None,
            pending_array: None,
            revision: 0,
        }
    }
}

#[derive(Resource)]
struct BuildingAssets {
    cube: Handle<BevyMesh>,
    wall: Handle<StandardMaterial>,
    roof: Handle<StandardMaterial>,
    foundation: Handle<StandardMaterial>,
}

#[derive(Clone, Copy)]
enum BuildingPartKind {
    Foundation,
    Wall,
    Roof,
}

#[derive(Clone, Copy)]
struct BuildingPartSpec {
    offset: [f32; 3],
    size: [f32; 3],
    kind: BuildingPartKind,
}

/// Rebuilds the part list from saved user input parameters; parts are sorted
/// bottom-up (foundation → walls → roof) for progressive rendering.
fn building_parts(building: &BuildingPlacement) -> Vec<BuildingPartSpec> {
    if building.stages.kind == "teleport_array" {
        let mut parts = vec![BuildingPartSpec {
            offset: [0.0, 0.1, 0.0],
            size: [building.width, 0.2, building.depth],
            kind: BuildingPartKind::Foundation,
        }];
        let half_w = building.width * 0.5 - 0.2;
        let half_d = building.depth * 0.5 - 0.2;
        for (x, z) in [
            (-half_w, -half_d),
            (half_w, -half_d),
            (half_w, half_d),
            (-half_w, half_d),
        ] {
            parts.push(BuildingPartSpec {
                offset: [x, 0.2 + 0.45, z],
                size: [0.18, 0.9, 0.18],
                kind: BuildingPartKind::Wall,
            });
        }
        return parts;
    }
    let thickness = 0.35;
    let door = 1.6f32.min(building.width * 0.45);
    let wall_height = building.height;
    let wall_y = 0.25 + wall_height * 0.5;
    let half_w = building.width * 0.5;
    let half_d = building.depth * 0.5;
    let mut parts = vec![BuildingPartSpec {
        offset: [0.0, 0.125, 0.0],
        size: [building.width + 0.4, 0.25, building.depth + 0.4],
        kind: BuildingPartKind::Foundation,
    }];
    parts.push(BuildingPartSpec {
        offset: [-half_w + thickness * 0.5, wall_y, 0.0],
        size: [thickness, wall_height, building.depth],
        kind: BuildingPartKind::Wall,
    });
    parts.push(BuildingPartSpec {
        offset: [half_w - thickness * 0.5, wall_y, 0.0],
        size: [thickness, wall_height, building.depth],
        kind: BuildingPartKind::Wall,
    });
    parts.push(BuildingPartSpec {
        offset: [0.0, wall_y, -half_d + thickness * 0.5],
        size: [building.width, wall_height, thickness],
        kind: BuildingPartKind::Wall,
    });
    let segment_width = (building.width - door).max(0.0) * 0.5;
    if segment_width > 0.1 {
        let offset = door * 0.5 + segment_width * 0.5;
        parts.push(BuildingPartSpec {
            offset: [-offset, wall_y, half_d - thickness * 0.5],
            size: [segment_width, wall_height, thickness],
            kind: BuildingPartKind::Wall,
        });
        parts.push(BuildingPartSpec {
            offset: [offset, wall_y, half_d - thickness * 0.5],
            size: [segment_width, wall_height, thickness],
            kind: BuildingPartKind::Wall,
        });
    }
    parts.push(BuildingPartSpec {
        offset: [0.0, 0.25 + wall_height + 0.15, 0.0],
        size: [building.width + 0.6, 0.3, building.depth + 0.6],
        kind: BuildingPartKind::Roof,
    });
    parts.sort_by(|a, b| {
        let bottom_a = a.offset[1] - a.size[1] * 0.5;
        let bottom_b = b.offset[1] - b.size[1] * 0.5;
        bottom_a.total_cmp(&bottom_b)
    });
    parts
}

#[derive(Clone)]
struct PendingBuildingPart {
    chunk: StreamChunk,
    building: BuildingPlacement,
    part: BuildingPartSpec,
}

fn building_wall_boxes(building: &BuildingPlacement) -> Vec<CollisionBox> {
    if building.stages.kind == "teleport_array" {
        return Vec::new();
    }
    let thickness = 0.35;
    let door = 1.6f32.min(building.width * 0.45);
    let (sin, cos) = building.yaw.sin_cos();
    let base_y = building.position[1] + 0.25;
    let top_y = base_y + building.height;
    let mut boxes = Vec::new();
    let mut push = |lx: f32, lz: f32, half_x: f32, half_z: f32| {
        let cx = building.position[0] + lx * cos - lz * sin;
        let cz = building.position[2] + lx * sin + lz * cos;
        boxes.push(CollisionBox {
            center: [cx, cz],
            half: [half_x, half_z],
            rotation: building.yaw,
            bottom: base_y,
            top: top_y,
        });
    };
    let half_w = building.width * 0.5;
    let half_d = building.depth * 0.5;
    push(-half_w + thickness * 0.5, 0.0, thickness * 0.5, half_d);
    push(half_w - thickness * 0.5, 0.0, thickness * 0.5, half_d);
    push(0.0, -half_d + thickness * 0.5, half_w, thickness * 0.5);
    let segment_half = (building.width - door).max(0.0) * 0.25;
    if segment_half > 0.05 {
        let offset = door * 0.5 + segment_half;
        push(
            -offset,
            half_d - thickness * 0.5,
            segment_half,
            thickness * 0.5,
        );
        push(
            offset,
            half_d - thickness * 0.5,
            segment_half,
            thickness * 0.5,
        );
    }
    boxes
}

/// Serializable per-scene snapshot. Scenes are stored in separate files under
/// the scene store root so the main world and subspaces never share storage.
#[derive(Clone, Serialize, Deserialize)]
struct SceneSnapshot {
    version: u32,
    world_seed: u64,
    heightmap: Option<HeightMap>,
    player_position: [f32; 3],
    player_yaw: f32,
    player_pitch: f32,
    player_speed: f32,
    anchor: [f32; 3],
    #[serde(default)]
    buildings: Vec<BuildingPlacement>,
    #[serde(default)]
    markers: Vec<MapMarker>,
    #[serde(default)]
    staged_plans: Vec<StagedBuildingInputs>,
    /// Auto-recorded teleport destinations; #1 is the most recent target.
    #[serde(default)]
    teleport_history: Vec<[f32; 3]>,
}

#[derive(Deserialize)]
struct LegacyStagedBuildingInputs {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    stage: u8,
    #[serde(default)]
    curve: Vec<crate::build_kind::CurvePointInput>,
    #[serde(default)]
    closed: bool,
    #[serde(default)]
    thickness: f32,
    #[serde(default)]
    height: f32,
    #[serde(default)]
    foundations: Vec<crate::build_kind::FoundationInput>,
    #[serde(default)]
    decorations: Vec<crate::build_kind::DecorationInput>,
    #[serde(default)]
    fill_progress: f32,
}

impl From<LegacyStagedBuildingInputs> for StagedBuildingInputs {
    fn from(legacy: LegacyStagedBuildingInputs) -> Self {
        Self {
            kind: legacy.kind,
            stage: legacy.stage,
            curve: legacy.curve,
            closed: legacy.closed,
            thickness: legacy.thickness,
            height: legacy.height,
            foundations: legacy.foundations,
            decorations: legacy.decorations,
            fill_progress: legacy.fill_progress,
            ridge_length: 0.0,
        }
    }
}

#[derive(Deserialize)]
struct LegacyBuildingPlacement {
    id: u32,
    #[serde(default)]
    name: String,
    position: [f32; 3],
    yaw: f32,
    width: f32,
    depth: f32,
    height: f32,
    stages: LegacyStagedBuildingInputs,
}

impl From<LegacyBuildingPlacement> for BuildingPlacement {
    fn from(legacy: LegacyBuildingPlacement) -> Self {
        Self {
            id: legacy.id,
            name: legacy.name,
            position: legacy.position,
            yaw: legacy.yaw,
            width: legacy.width,
            depth: legacy.depth,
            height: legacy.height,
            stages: legacy.stages.into(),
        }
    }
}

/// Pre-history snapshot layout kept for loading existing scene files: postcard
/// has no trailing-field default, so the new layout is tried first and this
/// legacy layout is the fallback.
#[derive(Deserialize)]
struct LegacySceneSnapshot {
    version: u32,
    world_seed: u64,
    heightmap: Option<HeightMap>,
    player_position: [f32; 3],
    player_yaw: f32,
    player_pitch: f32,
    player_speed: f32,
    anchor: [f32; 3],
    #[serde(default)]
    buildings: Vec<LegacyBuildingPlacement>,
    #[serde(default)]
    markers: Vec<MapMarker>,
    #[serde(default)]
    staged_plans: Vec<LegacyStagedBuildingInputs>,
}

impl From<LegacySceneSnapshot> for SceneSnapshot {
    fn from(legacy: LegacySceneSnapshot) -> Self {
        Self {
            version: legacy.version,
            world_seed: legacy.world_seed,
            heightmap: legacy.heightmap,
            player_position: legacy.player_position,
            player_yaw: legacy.player_yaw,
            player_pitch: legacy.player_pitch,
            player_speed: legacy.player_speed,
            anchor: legacy.anchor,
            buildings: legacy.buildings.into_iter().map(Into::into).collect(),
            markers: legacy.markers,
            staged_plans: legacy.staged_plans.into_iter().map(Into::into).collect(),
            teleport_history: Vec::new(),
        }
    }
}

fn decode_scene_snapshot(bytes: &[u8]) -> Result<SceneSnapshot, String> {
    match postcard::from_bytes::<SceneSnapshot>(bytes) {
        Ok(snapshot) => Ok(snapshot),
        Err(error) => postcard::from_bytes::<LegacySceneSnapshot>(bytes)
            .map(SceneSnapshot::from)
            .map_err(|_| error.to_string()),
    }
}

#[derive(Resource, Clone)]
struct SceneStorage {
    root: PathBuf,
}

impl SceneStorage {
    fn from_env() -> Self {
        let root = std::env::var_os("LUDIFEX_SCENE_STORE")
            .map(PathBuf::from)
            .or_else(|| {
                let base = std::env::var_os("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("HOME")
                            .map(|home| PathBuf::from(home).join(".local").join("share"))
                    })?;
                Some(base.join("ludifex").join("scenes"))
            })
            .unwrap_or_else(|| PathBuf::from("ludifex-scenes"));
        Self { root }
    }

    fn path(&self, scene: SceneId) -> PathBuf {
        self.root.join(format!("{}.scene", scene.file_name()))
    }

    fn save(&self, scene: SceneId, snapshot: &SceneSnapshot) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        let bytes = postcard::to_stdvec(snapshot).map_err(|e| e.to_string())?;
        let path = self.path(scene);
        let tmp = path.with_extension("scene.tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }

    fn load(&self, scene: SceneId) -> Result<Option<SceneSnapshot>, String> {
        let path = self.path(scene);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let snapshot = decode_scene_snapshot(&bytes)?;
        Ok(Some(snapshot))
    }
}

#[allow(clippy::too_many_arguments)]
fn capture_scene_snapshot(
    world: &ludifex_world::World,
    player_transform: Transform,
    player: &LudifexPlayer,
    anchor: Vec3,
    world_seed: u64,
    buildings: &[BuildingPlacement],
    markers: &[MapMarker],
    teleport_history: &[[f32; 3]],
    staged_plans: &[StagedBuildingInputs],
) -> SceneSnapshot {
    SceneSnapshot {
        version: 1,
        world_seed,
        heightmap: world.heightmap().filter(|map| map.sculpted).cloned(),
        player_position: player_transform.translation.to_array(),
        player_yaw: player.yaw,
        player_pitch: player.pitch,
        player_speed: player.speed,
        anchor: anchor.to_array(),
        buildings: buildings.to_vec(),
        markers: markers.to_vec(),
        staged_plans: staged_plans.to_vec(),
        teleport_history: teleport_history.to_vec(),
    }
}

fn main() {
    let seed = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SEED);

    let asset_root = format!("{}/../../assets", env!("CARGO_MANIFEST_DIR"));
    App::new()
        .insert_resource(DevSeed(seed))
        .insert_resource(SceneStorage::from_env())
        .insert_resource(FogState::new())
        .insert_resource(TeleportState::default())
        .init_resource::<AppliedSeasonGround>()
        .init_resource::<SubspaceState>()
        .init_resource::<WorldStreaming>()
        .init_resource::<WorldStreamState>()
        .add_plugins(
            DefaultPlugins
                // Keep the window title, but don't print Bevy's "Creating new
                // window ..." banner line on every launch.
                .set(bevy::log::LogPlugin {
                    filter: format!("{},bevy_winit::system=warn", bevy::log::DEFAULT_FILTER),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        // Keep the operational help in the ? overlay and console;
                        // the window title only names the run.
                        title: format!("ludifex — seed {seed}"),
                        resolution: (1280, 720).into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: asset_root,
                    ..default()
                }),
        )
        .add_plugins((
            LudifexPlugin::new(MeshBackend::new())
                .with_gpu_occlusion_culling(false)
                .with_process_logic(build_process_logic()),
            LudifexUiPlugin,
            build::LudifexBuildPlugin,
            selection::LudifexSelectionPlugin,
            hud_keys::LudifexKeyHintPlugin,
            asset_mode::LudifexAssetModePlugin,
            canopy::LudifexCanopyPlugin,
            tree_lifecycle::LudifexTreeLifecyclePlugin,
            viewport_frame::LudifexViewportFramePlugin,
            cursor::LudifexCursorPlugin,
            teleport_skill::LudifexTeleportSkillPlugin,
            mode_control::LudifexModeControlPlugin,
            nameplate::LudifexNameplatePlugin,
            occlusion::LudifexOcclusionPlugin,
        ))
        .add_systems(
            Startup,
            (setup_shared_shell, setup_scene, restore_staged_build_plans).chain(),
        )
        .add_systems(
            Update,
            (
                apply_season_ground,
                seed_topdown_focus,
                drive_subspace,
                drive_buildings,
                drive_fog,
                drive_teleport,
                stream_world_content,
                sync_fog_tiles,
                autosave_scene,
                save_scene_on_exit,
            )
                .chain(),
        )
        .add_systems(
            PostUpdate,
            (
                sync_character_rig,
                drive_training_target,
                sync_character_rings,
                sync_teleport_lines,
                mannequin::start_mannequin_animations,
                mannequin::drive_mannequin_animations,
            )
                .chain()
                .before(TransformSystems::Propagate),
        )
        .run();
}

/// Restores build-editor plans saved as per-stage user inputs in the scene
/// snapshot; the build systems rebuild meshes/colliders from those plans.
fn restore_staged_build_plans(
    storage: Res<SceneStorage>,
    registry: Res<build_kind::BuildRegistry>,
    mut state: ResMut<build::BuildState>,
) {
    let scene = if std::env::var("LUDIFEX_SCENE").ok().as_deref() == Some("arena") {
        SceneId::Arena
    } else {
        SceneId::World
    };
    let Ok(Some(snapshot)) = storage.load(scene) else {
        return;
    };
    if !snapshot.staged_plans.is_empty() {
        state.restore_staged_plans(&registry, &snapshot.staged_plans);
    }
}

/// `LUDIFEX_CHILD_EXT=/path/to/guest` installs one induction-style resident
/// stdio logic extension; `LUDIFEX_CHILD_NAME` names it (default `child`).
fn build_process_logic() -> ProcessLogicHost {
    let mut host = ProcessLogicHost::new();
    if let Ok(path) = std::env::var("LUDIFEX_CHILD_EXT") {
        let name = std::env::var("LUDIFEX_CHILD_NAME").unwrap_or_else(|_| "child".to_string());
        if let Err(error) = host.add(&ChildSpec::executable(name, path)) {
            eprintln!("ludifex child extension refused: {error}");
        }
    }
    host
}

#[allow(clippy::too_many_arguments)]
fn setup_scene(
    seed: Res<DevSeed>,
    mut commands: Commands,
    mut world: ResMut<LudifexWorld>,
    mut characters_resource: ResMut<LudifexCharacters>,
    mut console: ResMut<LudifexConsole>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut depth_materials: ResMut<Assets<canopy::WinterDepthMaterial>>,
    mut visibility: ResMut<ChunkVisibility>,
    asset_server: Res<AssetServer>,
    mut animation_graphs: ResMut<Assets<AnimationGraph>>,
    mut modes: ResMut<LudifexModes>,
    storage: Res<SceneStorage>,
) {
    if let Ok(name) = std::env::var("LUDIFEX_START_MODE")
        && let Some(mode) = MainMode::parse(&name)
    {
        if mode == MainMode::Assets {
            let _ = modes.set_main(MainMode::God);
        }
        let _ = modes.set_main(mode);
    }
    if std::env::var("LUDIFEX_SCENE").ok().as_deref() == Some("arena") {
        setup_arena_scene(
            &mut commands,
            &mut world,
            &mut characters_resource,
            &mut console,
            &mut meshes,
            &mut materials,
            &mut depth_materials,
            &asset_server,
            &mut animation_graphs,
            &mut visibility,
            &storage,
        );
        commands.insert_resource(BuildingRegistry::default());
        commands.insert_resource(MarkerRegistry::default());
        return;
    }
    // Heightfield showcase map is 8x8 chunks; cover the whole map so far
    // mountains are never distance-culled into transparent sky.
    visibility.radius_chunks = 16;
    visibility.max_distance = 2048.0;
    let saved_snapshot = storage.load(SceneId::World).ok().flatten();
    let map = saved_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.heightmap.clone())
        .unwrap_or_else(|| HeightMap::large(seed.0));
    let center_x = map.extent() * 0.5;
    let center_z = map.extent() * 0.5;
    let building_registry = BuildingRegistry::from_world_snapshot(saved_snapshot.as_ref(), &map);
    commands.insert_resource(building_registry);
    let clearing_radius = 18.0f32;
    let fence_radius = 10.0f32;
    let mut map = map;
    flatten_clearing(&mut map, [center_x, center_z], clearing_radius);
    let fence_handle = meshes.add(build_fence_ring(
        &map,
        [center_x, center_z],
        fence_radius,
        36,
    ));
    let spawn_x = center_x;
    let spawn_z = center_z;
    let spawn_y = map.height_at(spawn_x, spawn_z) + 1.7;
    let mut marker_registry = MarkerRegistry::from_snapshot(saved_snapshot.as_ref());
    marker_registry.ensure_home([spawn_x, map.height_at(spawn_x, spawn_z), spawn_z]);
    commands.insert_resource(marker_registry);
    let directional_share = std::env::var("LUDIFEX_DIRECTIONAL_TREE_RATIO")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
        .unwrap_or(DEFAULT_DIRECTIONAL_TREE_SHARE);
    // Only the static clearing extras live here; the rest of the super-large
    // map scatters deterministically chunk-by-chunk when its terrain loads.
    let mut vegetation: Vec<VegetationInstance> = Vec::new();
    // One showcase canopy tree inside the clearing so the interactive planks
    // are reachable from the starting spot.
    let showcase_tree = (center_x + 6.0, center_z - 4.5);
    vegetation.push(VegetationInstance {
        kind: VegetationKind::Broadleaf,
        defense: TreeDefense::Omni,
        position: [
            showcase_tree.0,
            map.height_at(showcase_tree.0, showcase_tree.1),
            showcase_tree.1,
        ],
        scale: 1.0,
        rotation: 0.35,
    });
    // Pair the showcase omni tree with one directional defensive tree so the
    // two modes can be compared side by side at spawn (ADR-0031).
    let showcase_directional = (center_x - 6.0, center_z - 4.5);
    vegetation.push(VegetationInstance {
        kind: VegetationKind::Broadleaf,
        defense: TreeDefense::Directional,
        position: [
            showcase_directional.0,
            map.height_at(showcase_directional.0, showcase_directional.1),
            showcase_directional.1,
        ],
        scale: 1.0,
        rotation: -0.35,
    });
    // A few grass clumps around the protagonist / spawn point.
    for index in 0..12u64 {
        let angle = std::f32::consts::TAU * index as f32 / 12.0
            + (lowpoly::rand_unit(seed.0, index, 11) - 0.5) * 0.45;
        let radius = 1.4 + 2.4 * lowpoly::rand_unit(seed.0, index, 12);
        let x = spawn_x + angle.cos() * radius;
        let z = spawn_z + angle.sin() * radius;
        vegetation.push(VegetationInstance {
            kind: VegetationKind::GrassTuft,
            defense: TreeDefense::Omni,
            position: [x, map.height_at(x, z), z],
            scale: 0.85 + 0.35 * lowpoly::rand_unit(seed.0, index, 13),
            rotation: lowpoly::rand_unit(seed.0, index, 14) * std::f32::consts::TAU,
        });
    }
    // Tall concealment grass near the clearing: dense clumps taller than a
    // standing person so someone can step inside and hide.
    for index in 0..5u64 {
        let angle = std::f32::consts::TAU * (index as f32 + 0.28) / 5.0
            + (lowpoly::rand_unit(seed.0, index, 21) - 0.5) * 0.5;
        let radius = 4.6 + 3.2 * lowpoly::rand_unit(seed.0, index, 22);
        let x = spawn_x + angle.cos() * radius;
        let z = spawn_z + angle.sin() * radius;
        vegetation.push(VegetationInstance {
            kind: VegetationKind::TallGrass,
            defense: TreeDefense::Omni,
            position: [x, map.height_at(x, z), z],
            scale: 0.95 + 0.18 * lowpoly::rand_unit(seed.0, index, 23),
            rotation: lowpoly::rand_unit(seed.0, index, 24) * std::f32::consts::TAU,
        });
    }
    let face_center = |x: f32, z: f32| -> f32 {
        let dx = center_x - x;
        let dz = center_z - z;
        (-dx).atan2(-dz)
    };
    let doe_pos = (center_x - 2.6, center_z + 2.2);
    let buck_pos = (center_x + 2.0, center_z + 3.2);
    let hero_1k_pos = (center_x + 4.5, center_z - 1.5);
    let mut spawn_list = vec![
        CharacterSpawn {
            id: 0,
            name: "Hero 2.7k".to_string(),
            protagonist: true,
            model: CharacterModel::HeroLightMannequin,
            position: [spawn_x, map.height_at(spawn_x, spawn_z), spawn_z],
            yaw: 0.0,
            can_fly: true,
            scale: 1.0,
            scene: None,
            asset_path: None,
        },
        CharacterSpawn {
            id: 9,
            name: "Hero 1k".to_string(),
            protagonist: false,
            model: CharacterModel::Hero1kMannequin,
            position: [
                hero_1k_pos.0,
                map.height_at(hero_1k_pos.0, hero_1k_pos.1),
                hero_1k_pos.1,
            ],
            yaw: face_center(hero_1k_pos.0, hero_1k_pos.1),
            can_fly: false,
            scale: 1.0,
            scene: None,
            asset_path: None,
        },
        CharacterSpawn {
            id: 2,
            name: "Stag 27k".to_string(),
            protagonist: false,
            model: CharacterModel::Stag,
            position: [
                buck_pos.0,
                map.height_at(buck_pos.0, buck_pos.1),
                buck_pos.1,
            ],
            yaw: 2.1,
            can_fly: false,
            scale: 1.0,
            scene: None,
            asset_path: Some("red-deer-stag/red-deer-stag-high.glb".to_string()),
        },
        CharacterSpawn {
            id: 3,
            name: "Stag 2.7k".to_string(),
            protagonist: false,
            model: CharacterModel::StagLight,
            position: [doe_pos.0, map.height_at(doe_pos.0, doe_pos.1), doe_pos.1],
            yaw: 0.6,
            can_fly: false,
            scale: 1.0,
            scene: None,
            asset_path: Some("red-deer-stag/red-deer-stag-light.glb".to_string()),
        },
    ];
    // Grab3D Low Poly animals around the outside of the fence, uniformly scaled.
    let animal_count = animals::LOW_POLY_ANIMALS.len();
    for (index, spec) in animals::LOW_POLY_ANIMALS.iter().enumerate() {
        let angle = std::f32::consts::TAU * index as f32 / animal_count as f32;
        let radius = 13.5f32;
        let x = center_x + angle.cos() * radius;
        let z = center_z + angle.sin() * radius;
        spawn_list.push(CharacterSpawn {
            id: 10 + index as u32,
            name: format!("{} {}", spec.name, spec.tris),
            protagonist: false,
            model: CharacterModel::LowPolyAnimal,
            position: [x, map.height_at(x, z), z],
            yaw: face_center(x, z),
            can_fly: false,
            scale: spec.scale,
            scene: None,
            asset_path: Some(format!("low-poly-animals/low-poly-{}.glb", spec.slug)),
        });
    }
    let flat_y = map.height_at(center_x, center_z);
    let mut obstacles = LudifexObstacles::default();
    // Fence ring blocks crossing outside/inside while below its top.
    obstacles.rings.push(CollisionRing {
        center: [center_x, center_z],
        radius: fence_radius,
        half_thickness: 0.14,
        bottom: flat_y,
        top: flat_y + 1.35,
        gap_center: Some(GATE_ANGLE),
        gap_half: GATE_HALF_ANGLE,
    });
    // Gate posts at the opening edges also block walking through the wood.
    for side in [-1.0f32, 1.0] {
        let angle = GATE_ANGLE + side * GATE_HALF_ANGLE;
        let gx = center_x + angle.cos() * fence_radius;
        let gz = center_z + angle.sin() * fence_radius;
        let gy = map.height_at(gx, gz);
        obstacles.cylinders.push(CollisionCylinder {
            center: [gx, gz],
            radius: 0.16,
            bottom: gy,
            top: gy + 1.75,
        });
    }
    let base_cylinders = obstacles.cylinders.clone();
    let base_canopy_boards = obstacles.canopy_boards.clone();
    let tree_collisions = tree_lifecycle::TreeCollisions::default();
    tree_collisions.apply(&mut obstacles);
    commands.insert_resource(tree_collisions);
    commands.insert_resource(obstacles);

    world.0.set_heightmap(map);

    characters_resource.characters = spawn_list
        .iter()
        .map(|spawn| CharacterInfo {
            id: spawn.id,
            name: spawn.name.to_string(),
            protagonist: spawn.protagonist,
            can_fly: spawn.can_fly,
        })
        .collect();
    console.selected_characters = vec![0];

    commands.insert_resource(TerrainStreaming {
        load_radius: 90.0,
        keep_radius: 120.0,
    });
    let saved_pose = saved_snapshot.as_ref().map(|snapshot| {
        (
            Vec3::from_array(snapshot.player_position),
            snapshot.player_yaw,
            snapshot.player_pitch,
            snapshot.player_speed,
            Vec3::from_array(snapshot.anchor),
        )
    });
    let initial_anchor = saved_pose
        .map(|(_, _, _, _, anchor)| anchor)
        .unwrap_or_else(|| spawn_list[0].position.into());
    commands.insert_resource(ProtagonistAnchor(initial_anchor));
    let (player_pos, player_yaw, player_pitch, player_speed) = saved_pose
        .map(|(pos, yaw, pitch, speed, _)| (pos, yaw, pitch, speed))
        .unwrap_or_else(|| (Vec3::new(spawn_x, spawn_y, spawn_z), 0.0, -0.12, 3.2));
    commands.spawn((
        Transform::from_translation(player_pos),
        LudifexPlayer {
            yaw: player_yaw,
            pitch: player_pitch,
            speed: player_speed,
        },
    ));

    // Procedural low-poly vegetation: parameterized trunk + crown variants per
    // kind (no regular primitive shapes). Materials stay per-kind; bark/stem
    // share trunk materials.
    let mat = |materials: &mut Assets<StandardMaterial>, r: f32, g: f32, b: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })
    };
    let fence_mat = mat(&mut materials, 0.36, 0.25, 0.15);
    commands.spawn((
        WorldSceneObject {
            layer: SceneLayer::Terrain,
        },
        Mesh3d(fence_handle),
        MeshMaterial3d(fence_mat),
    ));
    let bark_mat = mat(&mut materials, 0.33, 0.23, 0.14);
    let faded_bark = materials.add(StandardMaterial {
        base_color: Color::srgba(0.33, 0.23, 0.14, 0.28),
        alpha_mode: bevy::material::AlphaMode::Blend,
        metallic: 0.0,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    // Directional (occluding) defensive trees use alternating dark/light
    // 1-foot trunk bands so they read apart from default omni trees.
    let bark_light_mat = mat(&mut materials, 0.52, 0.38, 0.24);
    let faded_bark_light = materials.add(StandardMaterial {
        base_color: Color::srgba(0.52, 0.38, 0.24, 0.28),
        alpha_mode: bevy::material::AlphaMode::Blend,
        metallic: 0.0,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    let canopy_materials = canopy::make_canopy_materials(&mut materials, &mut depth_materials);
    commands.insert_resource(canopy_materials.clone());
    let unit_trunk_mesh = meshes.add(canopy::octagonal_trunk_mesh(1.0, 1.0));
    let unit_cube_mesh = meshes.add(canopy::unit_cube_mesh());
    commands.insert_resource(tree_lifecycle::TreeLiveAssets {
        cube_mesh: unit_cube_mesh,
        bark: bark_mat.clone(),
    });
    let mannequin_assets = mannequin::MannequinAssets::load(&asset_server, &mut animation_graphs);
    commands.insert_resource(mannequin_assets.clone());
    let face_budget = std::env::var("LUDIFEX_FACE_BUDGET")
        .ok()
        .and_then(|value| value.parse::<usize>().ok());
    let hero_light_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::LIGHT_ASSET_PATH));
    let hero_1k_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::ONEK_ASSET_PATH));
    let hero_spawn = spawn_list[0].clone();
    let _ = spawn_characters(
        &mut commands,
        &mut meshes,
        &mut materials,
        hero_light_scene.clone(),
        hero_1k_scene.clone(),
        std::slice::from_ref(&hero_spawn),
        face_budget,
    );
    let low_grove_center = [center_x, center_z - (clearing_radius + LOW_GROVE_DISTANCE)];
    commands.insert_resource(WorldStreamSpec {
        vegetation,
        characters: spawn_list.iter().skip(1).cloned().collect(),
        center_x,
        center_z,
        seed: seed.0,
        directional_share,
        clearing_radius,
        clearing_center: [center_x, center_z],
        low_grove_center,
        hero_light_scene,
        hero_1k_scene,
        face_budget,
        base_cylinders,
        base_canopy_boards,
        bark_mat,
        faded_bark,
        bark_light_mat,
        faded_bark_light,
        unit_trunk_mesh,
    });
    commands.insert_resource(WorldStreamState::default());
    commands.insert_resource(WorldStreaming::default());
}

/// Registers generated part meshes and materials for a non-GLB character.
fn register_parts(
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    parts: Vec<(BevyMesh, Color, f32)>,
) -> Vec<(Handle<BevyMesh>, Handle<StandardMaterial>)> {
    parts
        .into_iter()
        .map(|(mesh, color, roughness)| {
            let mesh = meshes.add(mesh);
            let material = materials.add(StandardMaterial {
                base_color: color,
                perceptual_roughness: roughness,
                reflectance: 0.04,
                ..default()
            });
            (mesh, material)
        })
        .collect()
}

/// Selection rings drawn as final-resolution 2D gizmo lines (1 screen pixel),
/// ground-projected around each selected character.
/// Selected-character rings: ground-conforming 3D segments expanded to a
/// constant 1-screen-pixel wide mesh, depth tested with the scene.
#[allow(clippy::too_many_arguments)]
fn sync_character_rings(
    console: Res<LudifexConsole>,
    world: Res<LudifexWorld>,
    camera_cfg: Res<ludifex_bevy::LudifexCamera>,
    cameras: Query<(&GlobalTransform, &Projection, &RenderTarget), With<FollowCamera>>,
    images: Res<Assets<Image>>,
    time: Option<Res<Time>>,
    actors: Query<(&CharacterActor, &Transform, Option<&Visibility>)>,
    mut visual: ResMut<CharacterRingVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut commands: Commands,
) {
    let mut segments = Vec::new();
    let hide = camera_cfg.rig == CameraRig::FirstPerson || console.selected_characters.is_empty();
    if !hide
        && let Some(map) = world.0.heightmap()
        && let Some((transform, projection, target)) = cameras.iter().next()
    {
        let segments_per_ring = 40;
        let radius = CHARACTER_RING_RADIUS;
        for (actor, actor_transform, actor_visibility) in &actors {
            if !console.selected_characters.contains(&actor.id)
                || actor_visibility.is_some_and(|visibility| *visibility == Visibility::Hidden)
            {
                continue;
            }
            let center = actor_transform.translation;
            let surface = ring_surface(center, map);
            let mut previous: Option<Vec3> = None;
            for index in 0..=segments_per_ring {
                let angle = index as f32 / segments_per_ring as f32 * std::f32::consts::TAU;
                let x = center.x + angle.cos() * radius;
                let z = center.z + angle.sin() * radius;
                let point = Vec3::new(x, surface.y_at(x, z), z);
                if let Some(last) = previous {
                    segments.push((last, point));
                }
                previous = Some(point);
            }
            if camera_cfg.rig == CameraRig::TopDown {
                // Observer ring: a small ground-projected triangle on the ring
                // edge points along the character's facing direction.
                let forward = actor_transform.rotation * Vec3::NEG_Z;
                let mut facing = Vec2::new(forward.x, forward.z);
                facing = if facing.length_squared() > 1e-4 {
                    facing.normalize()
                } else {
                    Vec2::new(0.0, -1.0)
                };
                let rotate = |vector: Vec2, angle: f32| {
                    Vec2::new(
                        vector.x * angle.cos() - vector.y * angle.sin(),
                        vector.x * angle.sin() + vector.y * angle.cos(),
                    )
                };
                let center_xz = Vec2::new(center.x, center.z);
                let tip_xz = center_xz + facing * (radius + 0.22);
                let base_left_xz = center_xz + rotate(facing, 0.20) * (radius - 0.04);
                let base_right_xz = center_xz + rotate(facing, -0.20) * (radius - 0.04);
                let ground_point = |point: Vec2| Vec3::new(point.x, surface.y_at(point.x, point.y), point.y);
                let tip = ground_point(tip_xz);
                let base_left = ground_point(base_left_xz);
                let base_right = ground_point(base_right_xz);
                segments.push((base_left, tip));
                segments.push((tip, base_right));
                segments.push((base_right, base_left));
            }
        }
        if !segments.is_empty() {
            let (eye, target_height, fov_y) =
                screen_lines::view_line_metrics(transform, projection, target, &images);
            let elapsed = time.map(|time| time.elapsed_secs()).unwrap_or(0.0);
            let mesh = screen_lines::screen_line_mesh(
                &segments,
                eye,
                target_height,
                fov_y,
                1.0,
                Color::srgb(
                    CHARACTER_RING_RGB[0],
                    CHARACTER_RING_RGB[1],
                    CHARACTER_RING_RGB[2],
                ),
                elapsed,
            );
            let needs_new = visual
                .handle
                .as_ref()
                .is_none_or(|handle| !meshes.contains(handle));
            if needs_new {
                let handle = meshes.add(mesh);
                visual.handle = Some(handle.clone());
                commands
                    .entity(visual.entity)
                    .insert((Mesh3d(handle), Visibility::Inherited));
            } else if let Some(handle) = visual.handle.clone() {
                if let Some(mut existing) = meshes.get_mut(&handle) {
                    *existing = mesh;
                }
                commands
                    .entity(visual.entity)
                    .insert((Mesh3d(handle), Visibility::Inherited));
            }
            return;
        }
    }
    commands.entity(visual.entity).insert(Visibility::Hidden);
}

/// Teleport VFX drawn with the same 1-screen-pixel line mesh as the
/// character's own ring: the base/rising rings are 1 px thick, and the curtain
/// side is a translucent surface at the same radius — no thick wall, vertical
/// ribs or extra outer layer.
#[allow(clippy::too_many_arguments)]
fn sync_teleport_lines(
    teleport: Res<TeleportState>,
    world: Res<LudifexWorld>,
    time: Option<Res<Time>>,
    cameras: Query<(&GlobalTransform, &Projection, &RenderTarget), With<FollowCamera>>,
    images: Res<Assets<Image>>,
    mut visual: ResMut<TeleportLineVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let Some(entity) = visual.entity else {
        return;
    };
    let surface_entity = visual.surface_entity;
    let glow_entity = visual.glow_entity;
    let hide = |commands: &mut Commands| {
        commands.entity(entity).insert(Visibility::Hidden);
        if let Some(surface) = surface_entity {
            commands.entity(surface).insert(Visibility::Hidden);
        }
        if let Some(glow) = glow_entity {
            commands.entity(glow).insert(Visibility::Hidden);
        }
    };
    let Some(phase) = teleport.phase else {
        hide(&mut commands);
        return;
    };
    if teleport.airdrop {
        hide(&mut commands);
        return;
    }
    let Some(map) = world.0.heightmap() else {
        hide(&mut commands);
        return;
    };
    let Some((transform, projection, target)) = cameras.iter().next() else {
        hide(&mut commands);
        return;
    };
    let feet = match phase {
        TeleportPhase::Arrive => teleport.target.unwrap_or(teleport.source_feet),
        _ => teleport.source_feet,
    };
    let elapsed = teleport.elapsed;
    let floor = feet.y + 0.06;
    let full_top = floor + TELEPORT_CURTAIN_HEIGHT;
    let mid = floor + TELEPORT_CURTAIN_HEIGHT * 0.5;
    let point_half = 0.015;
    let (radius_factor, bottom_y, top_y, show_base, show_rise, brightness, show_surface, glow) =
        match phase {
            TeleportPhase::Exit => {
                let u = (elapsed / TELEPORT_RISE_TIME).clamp(0.0, 1.0);
                (
                    1.0,
                    None,
                    floor + u * TELEPORT_CURTAIN_HEIGHT,
                    true,
                    u > 0.01,
                    1.0,
                    true,
                    0.0,
                )
            }
            TeleportPhase::Loading => {
                let breath =
                    0.5 + 0.5 * (std::f32::consts::TAU * elapsed / TELEPORT_BREATH_SECS).sin();
                (
                    1.0,
                    None,
                    full_top,
                    true,
                    true,
                    0.55 + 0.85 * breath,
                    true,
                    0.0,
                )
            }
            TeleportPhase::Collapse => {
                let line_end = TELEPORT_COLLAPSE_LINE_TIME;
                let line_hold_end = line_end + TELEPORT_STAGE_HOLD;
                let point_end = line_hold_end + TELEPORT_COLLAPSE_POINT_TIME;
                if elapsed < line_end {
                    let u = (elapsed / line_end).clamp(0.0, 1.0);
                    (
                        1.0 + (0.015 - 1.0) * u,
                        None,
                        full_top,
                        false,
                        false,
                        1.0,
                        true,
                        u,
                    )
                } else if elapsed < line_hold_end {
                    (0.015, Some(floor), full_top, false, false, 1.0, false, 1.0)
                } else if elapsed < point_end {
                    let u =
                        ((elapsed - line_hold_end) / TELEPORT_COLLAPSE_POINT_TIME).clamp(0.0, 1.0);
                    let half = (TELEPORT_CURTAIN_HEIGHT * 0.5 * (1.0 - u)).max(point_half);
                    (
                        0.015,
                        Some(mid - half),
                        mid + half,
                        false,
                        false,
                        1.0,
                        false,
                        1.0 + u,
                    )
                } else {
                    (
                        0.015,
                        Some(mid - point_half),
                        mid + point_half,
                        false,
                        false,
                        1.0,
                        false,
                        2.0,
                    )
                }
            }
            TeleportPhase::Arrive => {
                let point_end = TELEPORT_ARRIVE_POINT;
                let point_hold_end = point_end + TELEPORT_STAGE_HOLD;
                let expand_end = point_hold_end + TELEPORT_ARRIVE_EXPAND;
                let expand_hold_end = expand_end + TELEPORT_STAGE_HOLD;
                let descend_end = expand_hold_end + TELEPORT_ARRIVE_DESCEND;
                let descend_hold_end = descend_end + TELEPORT_STAGE_HOLD;
                let total = descend_hold_end + TELEPORT_ARRIVE_FADE;
                if elapsed < point_end {
                    let u = (elapsed / TELEPORT_ARRIVE_POINT).clamp(0.0, 1.0);
                    let half = (TELEPORT_CURTAIN_HEIGHT * 0.5 * u).max(point_half);
                    (
                        0.015,
                        Some(mid - half),
                        mid + half,
                        false,
                        false,
                        1.0,
                        false,
                        2.0 - u,
                    )
                } else if elapsed < point_hold_end {
                    (0.015, Some(floor), full_top, false, false, 1.0, false, 1.0)
                } else if elapsed < expand_end {
                    let u = ((elapsed - point_hold_end) / TELEPORT_ARRIVE_EXPAND).clamp(0.0, 1.0);
                    (
                        0.015 + (1.0 - 0.015) * u,
                        None,
                        full_top,
                        false,
                        false,
                        1.0,
                        true,
                        1.0 - u,
                    )
                } else if elapsed < expand_hold_end {
                    (1.0, None, full_top, false, false, 1.0, true, 0.0)
                } else if elapsed < descend_end {
                    let u = ((elapsed - expand_hold_end) / TELEPORT_ARRIVE_DESCEND).clamp(0.0, 1.0);
                    let base = elapsed >= descend_end - 0.05;
                    (
                        1.0,
                        None,
                        floor + TELEPORT_CURTAIN_HEIGHT * (1.0 - u),
                        base,
                        true,
                        1.0,
                        true,
                        0.0,
                    )
                } else if elapsed < descend_hold_end {
                    (1.0, None, floor, true, false, 1.0, false, 0.0)
                } else if elapsed < total {
                    let u = ((elapsed - descend_hold_end) / TELEPORT_ARRIVE_FADE).clamp(0.0, 1.0);
                    (1.0, None, floor, true, false, 1.0 - u, false, 0.0)
                } else {
                    hide(&mut commands);
                    return;
                }
            }
        };
    let segments_per_ring = 40usize;
    let radius = CHARACTER_RING_RADIUS * radius_factor;
    let surface = ring_surface(feet, map);
    let mut segments: Vec<(Vec3, Vec3)> = Vec::new();
    let ring_point = |angle: f32, y: Option<f32>| -> Vec3 {
        let x = feet.x + angle.cos() * radius;
        let z = feet.z + angle.sin() * radius;
        let y = y.unwrap_or_else(|| surface.y_at(x, z));
        Vec3::new(x, y, z)
    };
    // Base ring sits on the standing surface (terrain on the ground, a flat
    // ring at the feet when standing on a platform or built top).
    if show_base {
        let mut previous: Option<Vec3> = None;
        for index in 0..=segments_per_ring {
            let angle = index as f32 / segments_per_ring as f32 * std::f32::consts::TAU;
            let point = ring_point(angle, None);
            if let Some(last) = previous {
                segments.push((last, point));
            }
            previous = Some(point);
        }
    }
    let curtain_height = match bottom_y {
        Some(bottom) => top_y - bottom,
        None => top_y - floor,
    };
    if show_rise && curtain_height > 0.005 {
        let mut previous: Option<Vec3> = None;
        for index in 0..=segments_per_ring {
            let angle = index as f32 / segments_per_ring as f32 * std::f32::consts::TAU;
            let point = ring_point(angle, Some(top_y));
            if let Some(last) = previous {
                segments.push((last, point));
            }
            previous = Some(point);
        }
    }
    if !show_surface && curtain_height > 0.005 {
        let bottom = bottom_y.unwrap_or_else(|| surface.y_at(feet.x, feet.z));
        segments.push((
            Vec3::new(feet.x, bottom, feet.z),
            Vec3::new(feet.x, top_y, feet.z),
        ));
    }
    let (eye, target_height, fov_y) =
        screen_lines::view_line_metrics(transform, projection, target, &images);
    let clock = time.map(|time| time.elapsed_secs()).unwrap_or(0.0);
    let [r, g, b] = CHARACTER_RING_RGB;
    if segments.is_empty() {
        // Collapse and arrival-expand draw only the filled surface, so the
        // rings have no segments here; keep the surface path running.
        commands.entity(entity).insert(Visibility::Hidden);
    } else {
        let color = Color::srgb(r * brightness, g * brightness, b * brightness);
        let mesh =
            screen_lines::screen_line_mesh(&segments, eye, target_height, fov_y, 1.0, color, clock);
        let needs_new = visual
            .handle
            .as_ref()
            .is_none_or(|handle| !meshes.contains(handle));
        if needs_new {
            let handle = meshes.add(mesh);
            visual.handle = Some(handle.clone());
            commands
                .entity(entity)
                .insert((Mesh3d(handle), Visibility::Inherited));
        } else if let Some(handle) = visual.handle.clone() {
            if let Some(mut existing) = meshes.get_mut(&handle) {
                *existing = mesh;
            }
            commands
                .entity(entity)
                .insert((Mesh3d(handle), Visibility::Inherited));
        }
    }
    if curtain_height > 0.005 && show_surface {
        if let (Some(surface_entity), Some(material_handle)) =
            (surface_entity, visual.surface_material.clone())
        {
            if let Some(mut material) = materials.get_mut(&material_handle) {
                material.base_color = Color::srgba(
                    r * brightness,
                    g * brightness,
                    b * brightness,
                    (TELEPORT_CURTAIN_ALPHA * brightness).clamp(0.0, 0.6),
                );
            }
            let surface_mesh = teleport_curtain_surface_mesh(
                map,
                feet,
                radius,
                bottom_y,
                top_y,
                segments_per_ring,
            );
            let needs_new = visual
                .surface_handle
                .as_ref()
                .is_none_or(|handle| !meshes.contains(handle));
            if needs_new {
                let handle = meshes.add(surface_mesh);
                visual.surface_handle = Some(handle.clone());
                commands
                    .entity(surface_entity)
                    .insert((Mesh3d(handle), Visibility::Inherited));
            } else if let Some(handle) = visual.surface_handle.clone() {
                if let Some(mut existing) = meshes.get_mut(&handle) {
                    *existing = surface_mesh;
                }
                commands
                    .entity(surface_entity)
                    .insert((Mesh3d(handle), Visibility::Inherited));
            }
        }
    } else if let Some(surface_entity) = surface_entity {
        commands.entity(surface_entity).insert(Visibility::Hidden);
    }
    let glow_mesh = if glow > 0.001 {
        if show_surface && curtain_height > 0.005 {
            Some(teleport_curtain_surface_mesh(
                map,
                feet,
                radius * 1.08,
                bottom_y,
                top_y,
                segments_per_ring,
            ))
        } else if !segments.is_empty() {
            Some(screen_lines::screen_glow_line_mesh(
                &segments,
                eye,
                target_height,
                fov_y,
                &[(2.0, 0.65), (5.0, 0.36), (11.0, 0.16)],
                Color::srgb(r, g, b),
                clock,
            ))
        } else {
            None
        }
    } else {
        None
    };
    if let (Some(glow_entity), Some(material_handle)) = (glow_entity, visual.glow_material.clone())
    {
        if let Some(glow_mesh) = glow_mesh {
            if let Some(mut material) = materials.get_mut(&material_handle) {
                material.base_color = Color::srgba(r, g, b, (0.75 * glow).clamp(0.0, 1.0));
            }
            let needs_new = visual
                .glow_handle
                .as_ref()
                .is_none_or(|handle| !meshes.contains(handle));
            if needs_new {
                let handle = meshes.add(glow_mesh);
                visual.glow_handle = Some(handle.clone());
                commands
                    .entity(glow_entity)
                    .insert((Mesh3d(handle), Visibility::Inherited));
            } else if let Some(handle) = visual.glow_handle.clone() {
                if let Some(mut existing) = meshes.get_mut(&handle) {
                    *existing = glow_mesh;
                }
                commands
                    .entity(glow_entity)
                    .insert((Mesh3d(handle), Visibility::Inherited));
            }
        } else {
            commands.entity(glow_entity).insert(Visibility::Hidden);
        }
    }
}

/// Open-top, open-bottom translucent skin between the two rings. With
/// `bottom_y = None` the bottom edge sits on the standing surface like the
/// base ring; `Some(y)` raises it so the curtain can shrink from both ends.
fn teleport_curtain_surface_mesh(
    map: &HeightMap,
    feet: Vec3,
    radius: f32,
    bottom_y: Option<f32>,
    top_y: f32,
    segments: usize,
) -> BevyMesh {
    let surface = ring_surface(feet, map);
    let point = |angle: f32, y: Option<f32>| -> [f32; 3] {
        let x = feet.x + angle.cos() * radius;
        let z = feet.z + angle.sin() * radius;
        let y = y.unwrap_or_else(|| surface.y_at(x, z));
        [x, y, z]
    };
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    for index in 0..segments {
        let a0 = index as f32 / segments as f32 * std::f32::consts::TAU;
        let a1 = (index + 1) as f32 / segments as f32 * std::f32::consts::TAU;
        let b0 = point(a0, bottom_y);
        let b1 = point(a1, bottom_y);
        let t0 = point(a0, Some(top_y));
        let t1 = point(a1, Some(top_y));
        let mid = (a0 + a1) * 0.5;
        let normal = [mid.cos(), 0.0, mid.sin()];
        positions.extend([b0, b1, t1, b0, t1, t0]);
        normals.extend([normal; 6]);
    }
    let mut mesh = BevyMesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        BevyMesh::ATTRIBUTE_POSITION,
        bevy::mesh::VertexAttributeValues::Float32x3(positions),
    );
    mesh.insert_attribute(
        BevyMesh::ATTRIBUTE_NORMAL,
        bevy::mesh::VertexAttributeValues::Float32x3(normals),
    );
    mesh
}

/// Flattens a clearing around `center`: fully level inside `radius - 3`, then
/// smoothly blends back into the surrounding hills up to `radius`. River
/// water that fell inside the clearing is moved out onto a ring just past the
/// clearing edge, so the water runs around the camp instead of being cut off
/// at the boundary or floating over the levelled ground.
fn flatten_clearing(map: &mut HeightMap, center: [f32; 2], radius: f32) {
    let nodes = map.cells + 1;
    let flat = map.height_at(center[0], center[1]);
    let inner = (radius - 3.0).max(0.0);
    for j in 0..nodes {
        for i in 0..nodes {
            let x = i as f32 * map.cell_size;
            let z = j as f32 * map.cell_size;
            let dx = x - center[0];
            let dz = z - center[1];
            let dist = (dx * dx + dz * dz).sqrt();
            if dist >= radius {
                continue;
            }
            let blend = if dist <= inner {
                0.0
            } else {
                let u = (dist - inner) / (radius - inner).max(1e-3);
                u * u * (3.0 - 2.0 * u)
            };
            let index = j * nodes + i;
            map.heights[index] = flat + (map.heights[index] - flat) * blend;
        }
    }
    // The chunk mesh emits a flat water quad per river cell at the carved
    // surface level; levelling the ground leaves those levels detached from
    // the terrain, and the river would simply stop at the clearing edge.
    // Clear the water inside the clearing and reroute its angular span onto a
    // ring just outside the clearing boundary.
    let cells = map.cells;
    let cell_size = map.cell_size;
    let mut river_angles = Vec::new();
    for j in 0..cells {
        for i in 0..cells {
            let dx = (i as f32 + 0.5) * cell_size - center[0];
            let dz = (j as f32 + 0.5) * cell_size - center[1];
            let dist = (dx * dx + dz * dz).sqrt();
            if dist > radius + cell_size {
                continue;
            }
            let index = j * cells + i;
            if map.river[index].is_finite() && dist <= radius {
                river_angles.push(dz.atan2(dx).rem_euclid(std::f32::consts::TAU));
            }
            map.river[index] = f32::NAN;
        }
    }
    if !river_angles.is_empty() {
        reroute_river_ring(map, center, radius + cell_size, river_angles);
    }
    map.version += 1;
}

/// Carves a one-cell-wide channel on a ring around `center` over the angular
/// span covered by the removed river and sets a water surface following the
/// carved bed, the same way river carving does.
fn reroute_river_ring(
    map: &mut HeightMap,
    center: [f32; 2],
    ring_radius: f32,
    mut angles: Vec<f32>,
) {
    use std::f32::consts::TAU;
    angles.sort_by(|a, b| a.total_cmp(b));
    let last = angles[angles.len() - 1];
    // Cut the circle at the widest gap; the remaining span is the arc the
    // river covered, so the ring stays a contiguous stretch of water.
    let mut start_index = 0usize;
    let mut widest_gap = angles[0] + TAU - last;
    for k in 1..angles.len() {
        let gap = angles[k] - angles[k - 1];
        if gap > widest_gap {
            widest_gap = gap;
            start_index = k;
        }
    }
    let start = angles[start_index];
    let mut end = if start_index == 0 {
        last
    } else {
        angles[start_index - 1] + TAU
    };
    if end < start {
        end += TAU;
    }
    let cells = map.cells;
    let cell_size = map.cell_size;
    let nodes = cells + 1;
    let mut ring_cells = Vec::new();
    for j in 0..cells {
        for i in 0..cells {
            let dx = (i as f32 + 0.5) * cell_size - center[0];
            let dz = (j as f32 + 0.5) * cell_size - center[1];
            let dist = (dx * dx + dz * dz).sqrt();
            if (dist - ring_radius).abs() > cell_size * 0.5 {
                continue;
            }
            let angle = dz.atan2(dx).rem_euclid(TAU);
            let angle = if angle < start { angle + TAU } else { angle };
            if (start..=end).contains(&angle) {
                ring_cells.push((i, j));
            }
        }
    }
    const DEPTH: f32 = 1.2;
    for &(i, j) in &ring_cells {
        for (di, dj) in [(0usize, 0usize), (1, 0), (0, 1), (1, 1)] {
            let h = &mut map.heights[(j + dj) * nodes + (i + di)];
            *h = (*h - DEPTH * 0.55).max(0.5);
        }
    }
    for &(i, j) in &ring_cells {
        let bed = (map.heights[j * nodes + i]
            + map.heights[j * nodes + i + 1]
            + map.heights[(j + 1) * nodes + i]
            + map.heights[(j + 1) * nodes + i + 1])
            * 0.25;
        map.river[j * cells + i] = bed + 0.35;
    }
}

fn push_box(mesh: &mut lowpoly::FlatMesh, center: Vec3, half: Vec3, yaw: f32) {
    let (sin, cos) = yaw.sin_cos();
    let rot = |p: Vec3| Vec3::new(p.x * cos + p.z * sin, p.y, -p.x * sin + p.z * cos);
    let local = [
        Vec3::new(-half.x, -half.y, -half.z),
        Vec3::new(half.x, -half.y, -half.z),
        Vec3::new(half.x, -half.y, half.z),
        Vec3::new(-half.x, -half.y, half.z),
        Vec3::new(-half.x, half.y, -half.z),
        Vec3::new(half.x, half.y, -half.z),
        Vec3::new(half.x, half.y, half.z),
        Vec3::new(-half.x, half.y, half.z),
    ];
    let p: Vec<Vec3> = local.iter().map(|corner| center + rot(*corner)).collect();
    let faces: [([usize; 4], Vec3); 6] = [
        ([0, 1, 5, 4], Vec3::new(0.0, 0.0, -1.0)),
        ([2, 3, 7, 6], Vec3::new(0.0, 0.0, 1.0)),
        ([3, 0, 4, 7], Vec3::new(-1.0, 0.0, 0.0)),
        ([1, 2, 6, 5], Vec3::new(1.0, 0.0, 0.0)),
        ([4, 5, 6, 7], Vec3::new(0.0, 1.0, 0.0)),
        ([0, 3, 2, 1], Vec3::new(0.0, -1.0, 0.0)),
    ];
    for (quad, normal) in faces {
        let hint = rot(normal);
        let a = p[quad[0]];
        let b = p[quad[1]];
        let c = p[quad[2]];
        let d = p[quad[3]];
        mesh.triangle(a, b, c, hint);
        mesh.triangle(a, c, d, hint);
    }
}

/// Low-poly wooden fence ring: posts plus two rails, follow the terrain.
/// Leaves a gap at `GATE_ANGLE`, adds heavier gate posts and one door leaf
/// swung open outward.
fn build_fence_ring(map: &HeightMap, center: [f32; 2], radius: f32, posts: usize) -> BevyMesh {
    let mut mesh = lowpoly::FlatMesh::default();
    let point = |angle: f32| -> (f32, f32) {
        (
            center[0] + angle.cos() * radius,
            center[1] + angle.sin() * radius,
        )
    };
    let angle_delta = |a: f32, b: f32| -> f32 {
        let mut delta = a - b;
        while delta > std::f32::consts::PI {
            delta -= std::f32::consts::TAU;
        }
        while delta < -std::f32::consts::PI {
            delta += std::f32::consts::TAU;
        }
        delta
    };
    let in_gate = |angle: f32| angle_delta(angle, GATE_ANGLE).abs() < GATE_HALF_ANGLE;
    let post_height = 1.3f32;
    for index in 0..posts {
        let angle = index as f32 / posts as f32 * std::f32::consts::TAU;
        let next_angle = (index + 1) as f32 / posts as f32 * std::f32::consts::TAU;
        if !in_gate(angle) {
            let (x, z) = point(angle);
            let ground = map.height_at(x, z);
            push_box(
                &mut mesh,
                Vec3::new(x, ground + post_height * 0.5, z),
                Vec3::new(0.09, post_height * 0.5, 0.09),
                angle,
            );
        }
        let mid_normalized = angle_delta(angle + (next_angle - angle) * 0.5, GATE_ANGLE).abs();
        if mid_normalized < GATE_HALF_ANGLE {
            continue;
        }
        let (x, z) = point(angle);
        let (nx, nz) = point(next_angle);
        let dx = nx - x;
        let dz = nz - z;
        let length = (dx * dx + dz * dz).sqrt();
        let rail_yaw = (-dz).atan2(dx);
        for rail_height in [0.42f32, 0.82] {
            let mid_ground = map.height_at((x + nx) * 0.5, (z + nz) * 0.5);
            push_box(
                &mut mesh,
                Vec3::new((x + nx) * 0.5, mid_ground + rail_height, (z + nz) * 0.5),
                Vec3::new(length * 0.5, 0.06, 0.035),
                rail_yaw,
            );
        }
    }
    // Heavier gate posts framing the opening.
    let gate_post_height = 1.75f32;
    let left_angle = GATE_ANGLE - GATE_HALF_ANGLE;
    let right_angle = GATE_ANGLE + GATE_HALF_ANGLE;
    for angle in [left_angle, right_angle] {
        let (x, z) = point(angle);
        let ground = map.height_at(x, z);
        push_box(
            &mut mesh,
            Vec3::new(x, ground + gate_post_height * 0.5, z),
            Vec3::new(0.13, gate_post_height * 0.5, 0.13),
            angle,
        );
    }
    // One open wooden door leaf hinged on the left gate post, swung outward.
    let (hx, hz) = point(left_angle);
    let ground = map.height_at(hx, hz);
    let tangent = [-left_angle.sin(), left_angle.cos()];
    let outward = [left_angle.cos(), left_angle.sin()];
    let open = 1.95f32;
    let dir = [
        tangent[0] * open.cos() + outward[0] * open.sin(),
        tangent[1] * open.cos() + outward[1] * open.sin(),
    ];
    let door_width = 2.0 * radius * GATE_HALF_ANGLE.sin() - 0.12;
    let door_height = 1.12f32;
    let door_center = Vec3::new(
        hx + dir[0] * door_width * 0.5,
        ground + door_height * 0.5 + 0.06,
        hz + dir[1] * door_width * 0.5,
    );
    let yaw = -dir[1].atan2(dir[0]);
    push_box(
        &mut mesh,
        door_center,
        Vec3::new(door_width * 0.5, door_height * 0.5, 0.045),
        yaw,
    );
    for brace_y in [0.28f32, 0.84] {
        push_box(
            &mut mesh,
            door_center + Vec3::new(0.0, brace_y - door_height * 0.5, 0.0),
            Vec3::new(door_width * 0.46, 0.045, 0.065),
            yaw,
        );
    }
    mesh.into_bevy()
}

const DETAILED_CANOPY_RADIUS: f32 = 48.0;
const DISTANT_CANOPY_RADIUS: f32 = 90.0;

/// Canopy LOD tier with hysteresis: 0 detailed, 1 simple, 2 distant. Passing
/// the current tier widens the switch thresholds so a tree does not thrash
/// when the player stands on a boundary.
fn canopy_lod_tier(distance_sq: f32, current: Option<u8>) -> u8 {
    let detailed = DETAILED_CANOPY_RADIUS * DETAILED_CANOPY_RADIUS;
    let distant = DISTANT_CANOPY_RADIUS * DISTANT_CANOPY_RADIUS;
    match current {
        Some(0) => {
            if distance_sq > detailed * 1.15_f32.powi(2) {
                if distance_sq > distant * 1.15_f32.powi(2) {
                    2
                } else {
                    1
                }
            } else {
                0
            }
        }
        Some(1) => {
            if distance_sq < detailed * 0.85_f32.powi(2) {
                0
            } else if distance_sq > distant * 1.15_f32.powi(2) {
                2
            } else {
                1
            }
        }
        Some(2) => {
            if distance_sq < detailed * 0.85_f32.powi(2) {
                0
            } else if distance_sq < distant * 0.85_f32.powi(2) {
                1
            } else {
                2
            }
        }
        _ => {
            if distance_sq <= detailed {
                0
            } else if distance_sq <= distant {
                1
            } else {
                2
            }
        }
    }
}
/// Camp gate on the north side (negative Z); the low-canopy grove sits just
/// outside this gate, adjacent to the clearing.
const GATE_ANGLE: f32 = -std::f32::consts::FRAC_PI_2;
const GATE_HALF_ANGLE: f32 = 0.10;
const LOW_GROVE_RADIUS: f32 = 12.0;
const LOW_GROVE_DISTANCE: f32 = 9.0;

#[derive(Resource, Default)]
struct AppliedSeasonGround(Option<canopy::CanopySeason>);

fn season_ground_palette(season: canopy::CanopySeason) -> [f32; 3] {
    match season {
        canopy::CanopySeason::Spring => [0.90, 0.98, 0.86],
        canopy::CanopySeason::Summer => [1.0, 1.0, 1.0],
        canopy::CanopySeason::Autumn => [0.94, 0.82, 0.62],
        canopy::CanopySeason::Winter => [0.88, 0.93, 1.0],
    }
}

fn apply_season_ground(
    season: Res<canopy::CanopySeason>,
    mut applied: ResMut<AppliedSeasonGround>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    terrain: Query<&MeshMaterial3d<StandardMaterial>, With<StreamedTerrainChunk>>,
) {
    let has_terrain = terrain.iter().next().is_some();
    let season_changed = applied.0 != Some(*season);
    if !season_changed && has_terrain {
        return;
    }
    let ground_tint = season_ground_palette(*season);
    for material in &terrain {
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color = Color::srgb(ground_tint[0], ground_tint[1], ground_tint[2]);
        }
    }
    if has_terrain {
        applied.0 = Some(*season);
    }
}

/// The protagonist loads the rigged CC0 glTF mannequin; companions use the
/// algorithm-generated humanoid; the comparison character "Ash" uses the
/// algorithm-generated wooden mannequin. Every character gets a selection disk.
#[allow(clippy::too_many_arguments)]
fn spawn_characters(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    hero_light_scene: Handle<WorldAsset>,
    hero_1k_scene: Handle<WorldAsset>,
    spawns: &[CharacterSpawn],
    face_budget: Option<usize>,
) -> Vec<Entity> {
    let mut spawned_entities = Vec::with_capacity(spawns.len());
    for spawn in spawns {
        let generated_parts = match spawn.model {
            CharacterModel::Humanoid => register_parts(
                meshes,
                materials,
                humanoid::generate_humanoid(spawn.id as u64, face_budget)
                    .parts
                    .into_iter()
                    .map(|part| (part.mesh, part.color, part.roughness))
                    .collect(),
            ),
            CharacterModel::WoodenMannequin => register_parts(
                meshes,
                materials,
                wooden::generate_wooden_mannequin()
                    .parts
                    .into_iter()
                    .map(|part| (part.mesh, part.color, part.roughness))
                    .collect(),
            ),
            CharacterModel::Deer => register_parts(
                meshes,
                materials,
                wooden::generate_deer()
                    .parts
                    .into_iter()
                    .map(|part| (part.mesh, part.color, part.roughness))
                    .collect(),
            ),
            CharacterModel::Skirted => register_parts(
                meshes,
                materials,
                humanoid::generate_skirted(spawn.id as u64, face_budget)
                    .parts
                    .into_iter()
                    .map(|part| (part.mesh, part.color, part.roughness))
                    .collect(),
            ),
            CharacterModel::HeroLightMannequin
            | CharacterModel::Hero1kMannequin
            | CharacterModel::Stag
            | CharacterModel::StagLight
            | CharacterModel::LowPolyAnimal => Vec::new(),
        };
        let mut actor_command = commands.spawn((
            CharacterActor { id: spawn.id },
            nameplate::Nameplate {
                height: spawn.model.nameplate_height(),
            },
            Transform::from_xyz(spawn.position[0], spawn.position[1], spawn.position[2])
                .with_rotation(Quat::from_rotation_y(spawn.yaw)),
            Visibility::Inherited,
            mannequin::MannequinMotion::default(),
        ));
        let actor_entity = actor_command.id();
        if !spawn.protagonist {
            let s = spawn.scale.max(0.2);
            actor_command.insert(occlusion::FadeGroup {
                center: Vec3::new(0.0, 0.85 * s, 0.0),
                half: Vec3::new(0.85 * s, 0.95 * s, 0.85 * s),
                faded: false,
                originals: Vec::new(),
            });
        }
        actor_command.with_children(|parent| match spawn.model {
            CharacterModel::HeroLightMannequin => {
                mannequin::spawn_static_scene(parent, hero_light_scene.clone(), 1.0, 0.0);
            }
            CharacterModel::Hero1kMannequin => {
                mannequin::spawn_static_scene(parent, hero_1k_scene.clone(), 1.0, 0.0);
            }
            CharacterModel::Stag | CharacterModel::StagLight | CharacterModel::LowPolyAnimal => {
                if let Some(scene) = spawn.scene.clone() {
                    mannequin::spawn_static_scene(parent, scene, spawn.scale, 0.0);
                }
            }
            _ => {
                for (mesh, material) in generated_parts {
                    parent.spawn((Mesh3d(mesh), MeshMaterial3d(material)));
                }
            }
        });
        nameplate::spawn_nameplate(commands, actor_entity, &spawn.name);
        spawned_entities.push(actor_entity);
    }
    spawned_entities
}

/// Drives the follow camera from the logical player focus, anchors the
/// protagonist when `viewport_lock` is on, and shows selection disks.
#[allow(clippy::type_complexity)]
#[derive(SystemParam)]
struct CharacterRig<'w, 's> {
    camera_cfg: Res<'w, ludifex_bevy::LudifexCamera>,
    console: Res<'w, LudifexConsole>,
    locomotion: Option<Res<'w, PlayerLocomotion>>,
    action: Option<Res<'w, LudifexAction>>,
    teleport: Option<Res<'w, TeleportState>>,
    world: Res<'w, LudifexWorld>,
    anchor: ResMut<'w, ProtagonistAnchor>,
    players: Query<
        'w,
        's,
        (&'static Transform, &'static LudifexPlayer),
        (Without<FollowCamera>, Without<CharacterActor>),
    >,
    cameras: Query<'w, 's, &'static mut Transform, (With<FollowCamera>, Without<CharacterActor>)>,
    actors: Query<
        'w,
        's,
        (
            &'static CharacterActor,
            &'static mut Transform,
            &'static mut Visibility,
        ),
        (Without<FollowCamera>, Without<SelectionRing>),
    >,
    rings: Query<
        'w,
        's,
        (&'static SelectionRing, &'static mut Visibility),
        (Without<CharacterActor>, Without<FollowCamera>),
    >,
}

/// When the Observer viewport lock is released (Command), start the pan focus
/// at the protagonist's current position. A main-mode round trip (Tab twice)
/// keeps the saved pan focus instead of reseeding it.
fn seed_topdown_focus(
    modes: Res<LudifexModes>,
    mut camera: ResMut<ludifex_bevy::LudifexCamera>,
    players: Query<&Transform, With<LudifexPlayer>>,
    mut previous_lock: Local<Option<bool>>,
) {
    let lock = modes.observer_lock;
    let just_unlocked = previous_lock.is_some_and(|previous| previous && !lock);
    *previous_lock = Some(lock);
    if !just_unlocked || modes.main != MainMode::Observer {
        return;
    }
    if let Some(transform) = players.iter().next() {
        camera.topdown_focus = [transform.translation.x, transform.translation.z];
    }
}

fn sync_character_rig(rig: CharacterRig) {
    const RPG_CAMERA_RISE: f32 = 0.55;
    const CAMERA_GROUND_CLEARANCE: f32 = 0.35;
    let CharacterRig {
        camera_cfg,
        console,
        locomotion,
        action,
        teleport,
        world,
        mut anchor,
        players,
        mut cameras,
        mut actors,
        mut rings,
    } = rig;
    let Some((player_transform, player)) = players.iter().next() else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let head = player_transform.translation;
    let forward = player_transform.rotation * Vec3::NEG_Z;
    let x = head.x;
    let z = head.z;
    let feet_y = locomotion
        .as_ref()
        .map(|locomotion| locomotion.feet_y)
        .unwrap_or_else(|| map.height_at(x, z));
    anchor.0 = Vec3::new(x, feet_y, z);
    for mut camera_transform in &mut cameras {
        match camera_cfg.rig {
            CameraRig::FirstPerson => {
                // Camera fixed at the protagonist's head.
                camera_transform.translation = head;
                camera_transform.rotation = player_transform.rotation;
            }
            CameraRig::ThirdPerson => {
                // Behind and above the head, following the protagonist's view.
                // Looking up swings the camera down; like a Zelda-style third
                // person camera, when the desired position would sink into the
                // terrain the camera is pulled in along the ray from the head
                // until it clears the ground, never underground.
                let desired = head - forward * camera_cfg.view_distance + Vec3::Y * RPG_CAMERA_RISE;
                let clear = |point: Vec3| {
                    point.y >= map.height_at(point.x, point.z) + CAMERA_GROUND_CLEARANCE
                };
                let position = if clear(desired) {
                    desired
                } else {
                    let mut lo = 0.0f32;
                    let mut hi = 1.0f32;
                    for _ in 0..12 {
                        let mid = 0.5 * (lo + hi);
                        if clear(head.lerp(desired, mid)) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    head.lerp(desired, lo)
                };
                camera_transform.translation = position;
                camera_transform.rotation = player_transform.rotation;
            }
            CameraRig::TopDown => {
                let (focus_x, focus_z) = if camera_cfg.topdown_follow {
                    (x, z)
                } else {
                    (camera_cfg.topdown_focus[0], camera_cfg.topdown_focus[1])
                };
                let ground = if camera_cfg.topdown_follow {
                    feet_y
                } else {
                    map.height_at(focus_x, focus_z)
                };
                let distance = camera_cfg.topdown_distance;
                let pitch = camera_cfg.topdown_pitch;
                let yaw = camera_cfg.topdown_yaw;
                let height = distance * pitch.sin();
                let back = distance * pitch.cos();
                camera_transform.translation = Vec3::new(
                    focus_x + yaw.sin() * back,
                    ground + height,
                    focus_z + yaw.cos() * back,
                );
                camera_transform.rotation = Quat::from_euler(EulerRot::YXZ, yaw, -pitch, 0.0);
            }
            CameraRig::Free => {
                camera_transform.translation = head - forward * camera_cfg.view_distance;
                camera_transform.rotation = player_transform.rotation;
            }
        }
    }
    let first_person = camera_cfg.rig == CameraRig::FirstPerson;
    let teleport_hidden = teleport
        .as_ref()
        .is_some_and(|state| state.hides_protagonist());
    let body_scale = locomotion
        .as_ref()
        .map(|locomotion| match locomotion.action {
            MoveAction::Crouch => 0.72,
            MoveAction::Slide => 0.55,
            MoveAction::Crawl => 0.45,
            _ => 1.0,
        })
        .unwrap_or(1.0);
    let action_spin = action.map(|action| action.spin_angle).unwrap_or(0.0);
    for (actor, mut transform, mut visibility) in &mut actors {
        if actor.id == 0 {
            transform.translation = anchor.0;
            transform.rotation = Quat::from_rotation_y(player.yaw + action_spin);
            transform.scale = Vec3::new(1.0, body_scale, 1.0);
            *visibility = if first_person || teleport_hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }
    for (ring, mut visibility) in &mut rings {
        let selected = console.selected_characters.contains(&ring.id);
        *visibility = if selected && !first_person {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Marker for the wooden mannequin used as a hit-response target in the arena.
#[derive(Component)]
pub(crate) struct TrainingTarget {
    pub home: Vec3,
    pub yaw: f32,
    pub hitstun: f32,
    pub hit_dir: Vec3,
    pub hit_this_action: bool,
}

const TRAINING_TARGET_HIT_RANGE: f32 = 2.6;
const TRAINING_TARGET_HITSTUN: f32 = 0.45;

/// Builds the minimal sparring arena: flat wooden floor, one protagonist and
/// one wooden-mannequin target. Skips the whole dev camp/world generation so
/// action debugging starts fast.
#[allow(clippy::too_many_arguments)]
fn setup_arena_scene(
    commands: &mut Commands,
    world: &mut LudifexWorld,
    characters_resource: &mut LudifexCharacters,
    console: &mut LudifexConsole,
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    depth_materials: &mut Assets<canopy::WinterDepthMaterial>,
    asset_server: &AssetServer,
    animation_graphs: &mut Assets<AnimationGraph>,
    visibility: &mut ChunkVisibility,
    storage: &SceneStorage,
) {
    visibility.radius_chunks = 16;
    visibility.max_distance = 1024.0;
    let center = Vec3::new(32.0, 0.0, 32.0);
    let saved_snapshot = storage.load(SceneId::Arena).ok().flatten();
    // Flat map is tiny (64 m) and cheap; the wooden floor sits just above it.
    let map = saved_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.heightmap.clone())
        .unwrap_or_else(|| HeightMap::new_flat(64, 1.0, 0.0));
    world.0.set_heightmap(map);
    let mut floor = lowpoly::FlatMesh::default();
    for plank in 0..14 {
        let x = center.x - 6.5 + plank as f32;
        push_box(
            &mut floor,
            Vec3::new(x, center.y - 0.04, center.z),
            Vec3::new(0.48, 0.06, 7.0),
            0.0,
        );
    }
    let floor_handle = meshes.add(floor.into_bevy());
    let wood = materials.add(StandardMaterial {
        base_color: Color::srgb(0.46, 0.31, 0.18),
        metallic: 0.0,
        perceptual_roughness: 0.9,
        reflectance: 0.02,
        ..default()
    });
    commands.spawn((Mesh3d(floor_handle), MeshMaterial3d(wood)));

    let target_pos = Vec3::new(center.x, 0.0, center.z - 3.2);
    let mut obstacles = LudifexObstacles::default();
    obstacles.cylinders.push(CollisionCylinder {
        center: [target_pos.x, target_pos.z],
        radius: 0.34,
        bottom: target_pos.y,
        top: target_pos.y + 1.75,
    });
    commands.insert_resource(obstacles);

    let canopy_materials = canopy::make_canopy_materials(materials, depth_materials);
    commands.insert_resource(canopy_materials);
    let mannequin_assets = mannequin::MannequinAssets::load(asset_server, animation_graphs);
    commands.insert_resource(mannequin_assets.clone());
    let hero_light_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::LIGHT_ASSET_PATH));
    let hero_1k_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::ONEK_ASSET_PATH));
    let face_budget = std::env::var("LUDIFEX_FACE_BUDGET")
        .ok()
        .and_then(|value| value.parse::<usize>().ok());
    let spawn_list = vec![
        CharacterSpawn {
            id: 0,
            name: "Hero 2.7k".to_string(),
            protagonist: true,
            model: CharacterModel::HeroLightMannequin,
            position: [center.x, center.y, center.z],
            yaw: 0.0,
            can_fly: true,
            scale: 1.0,
            scene: None,
            asset_path: None,
        },
        CharacterSpawn {
            id: 1,
            name: "Target".to_string(),
            protagonist: false,
            model: CharacterModel::WoodenMannequin,
            position: [target_pos.x, target_pos.y, target_pos.z],
            yaw: std::f32::consts::PI,
            can_fly: false,
            scale: 1.0,
            scene: None,
            asset_path: None,
        },
    ];
    let spawned = spawn_characters(
        commands,
        meshes,
        materials,
        hero_light_scene,
        hero_1k_scene,
        &spawn_list,
        face_budget,
    );
    if let Some(&target_entity) = spawned.get(1) {
        commands.entity(target_entity).insert(TrainingTarget {
            home: target_pos,
            yaw: std::f32::consts::PI,
            hitstun: 0.0,
            hit_dir: Vec3::NEG_Z,
            hit_this_action: false,
        });
    }
    characters_resource.characters = spawn_list
        .iter()
        .map(|spawn| CharacterInfo {
            id: spawn.id,
            name: spawn.name.to_string(),
            protagonist: spawn.protagonist,
            can_fly: spawn.can_fly,
        })
        .collect();
    console.selected_characters = vec![0];
    commands.insert_resource(TerrainStreaming {
        load_radius: 64.0,
        keep_radius: 80.0,
    });
    let saved_pose = saved_snapshot.as_ref().map(|snapshot| {
        (
            Vec3::from_array(snapshot.player_position),
            snapshot.player_yaw,
            snapshot.player_pitch,
            snapshot.player_speed,
            Vec3::from_array(snapshot.anchor),
        )
    });
    let initial_anchor = saved_pose.map(|(_, _, _, _, a)| a).unwrap_or(center);
    commands.insert_resource(ProtagonistAnchor(initial_anchor));
    let (player_pos, player_yaw, player_pitch, player_speed) = saved_pose
        .map(|(pos, yaw, pitch, speed, _)| (pos, yaw, pitch, speed))
        .unwrap_or_else(|| {
            (
                Vec3::new(center.x, center.y + 1.7, center.z),
                0.0,
                -0.12,
                3.2,
            )
        });
    commands.spawn((
        Transform::from_translation(player_pos),
        LudifexPlayer {
            yaw: player_yaw,
            pitch: player_pitch,
            speed: player_speed,
        },
    ));
}

/// Drives the arena target: kicking close to it starts a short hitstun
/// feedback (knockback, backward lean, shake) and restores the rest pose.
fn drive_training_target(
    time: Res<Time>,
    action: Res<LudifexAction>,
    players: Query<&Transform, (With<LudifexPlayer>, Without<TrainingTarget>)>,
    mut targets: Query<(&mut TrainingTarget, &mut Transform), Without<LudifexPlayer>>,
) {
    let dt = time.delta_secs();
    let player_pos = players.iter().next().map(|t| t.translation);
    for (mut target, mut transform) in &mut targets {
        if action.state == ActionState::Idle {
            target.hit_this_action = false;
        } else if !target.hit_this_action
            && let Some(player_pos) = player_pos
        {
            let away = target.home - player_pos;
            let flat = Vec3::new(away.x, 0.0, away.z);
            if flat.length() <= TRAINING_TARGET_HIT_RANGE {
                target.hitstun = TRAINING_TARGET_HITSTUN;
                target.hit_dir = flat.normalize_or_zero();
                target.hit_this_action = true;
            }
        }
        if target.hitstun > 0.0 {
            target.hitstun = (target.hitstun - dt).max(0.0);
            let t = (target.hitstun / TRAINING_TARGET_HITSTUN).clamp(0.0, 1.0);
            let impulse = t * t;
            let shake = (t * 60.0).sin() * 0.025 * impulse;
            let right = Vec3::new(-target.hit_dir.z, 0.0, target.hit_dir.x);
            transform.translation = target.home + target.hit_dir * (0.32 * impulse) + right * shake;
            transform.rotation =
                Quat::from_rotation_y(target.yaw) * Quat::from_rotation_x(-0.42 * impulse);
            transform.scale = Vec3::new(1.0, 1.0 - 0.08 * impulse, 1.0);
        } else {
            transform.translation = target.home;
            transform.rotation = Quat::from_rotation_y(target.yaw);
            transform.scale = Vec3::ONE;
        }
    }
}

const TELEPORT_RISE_TIME: f32 = 0.3;
const TELEPORT_STAGE_HOLD: f32 = 0.1;
const TELEPORT_COLLAPSE_LINE_TIME: f32 = 0.1;
const TELEPORT_COLLAPSE_POINT_TIME: f32 = 0.1;
const TELEPORT_COLLAPSE_TIME: f32 = TELEPORT_COLLAPSE_LINE_TIME
    + TELEPORT_STAGE_HOLD
    + TELEPORT_COLLAPSE_POINT_TIME
    + TELEPORT_STAGE_HOLD;
const TELEPORT_ARRIVE_POINT: f32 = 0.1;
const TELEPORT_ARRIVE_EXPAND: f32 = 0.1;
const TELEPORT_ARRIVE_DESCEND: f32 = 0.3;
const TELEPORT_ARRIVE_FADE: f32 = 0.1;
const TELEPORT_ARRIVE_TIME: f32 = TELEPORT_ARRIVE_POINT
    + TELEPORT_STAGE_HOLD
    + TELEPORT_ARRIVE_EXPAND
    + TELEPORT_STAGE_HOLD
    + TELEPORT_ARRIVE_DESCEND
    + TELEPORT_STAGE_HOLD
    + TELEPORT_ARRIVE_FADE;
const TELEPORT_BREATH_SECS: f32 = 1.4;
const TELEPORT_CURTAIN_HEIGHT: f32 = 1.85;
const TELEPORT_CURTAIN_ALPHA: f32 = 0.28;
/// How long Loading waits for an elevated target's standing support (tree
/// canopy platforms, built tops) to stream in before falling back to the
/// actual surface below the target.
const TELEPORT_LOAD_TIMEOUT: f32 = 3.0;
const CHARACTER_RING_RADIUS: f32 = 0.62;
const CHARACTER_RING_RGB: [f32; 3] = [1.0, 0.95, 0.1];
/// Height above the terrain below which the foot ring lies on the terrain;
/// higher than this the character stands on a platform/structure and the
/// ring becomes a flat ring at the standing surface.
const RING_STANDING_EPSILON: f32 = 0.15;
const GOD_AIRDROP_HEIGHT: f32 = 18.0;

/// Standing surface under a character for the foot ring and teleport VFX:
/// on the ground the ring follows the terrain per point; on a platform or
/// built top it is a flat ring at the feet height (never drops back to the
/// terrain below the platform).
fn ring_surface(feet: Vec3, map: &HeightMap) -> RingSurface<'_> {
    let terrain = map.height_at(feet.x, feet.z);
    RingSurface {
        feet_y: feet.y,
        elevated: feet.y - terrain > RING_STANDING_EPSILON,
        map,
    }
}

struct RingSurface<'a> {
    feet_y: f32,
    elevated: bool,
    map: &'a HeightMap,
}

impl RingSurface<'_> {
    fn y_at(&self, x: f32, z: f32) -> f32 {
        if self.elevated {
            self.feet_y + 0.06
        } else {
            self.map.height_at(x, z) + 0.06
        }
    }
}

#[derive(Resource, Default)]
struct TeleportLineVisual {
    entity: Option<Entity>,
    handle: Option<Handle<BevyMesh>>,
    surface_entity: Option<Entity>,
    surface_material: Option<Handle<StandardMaterial>>,
    surface_handle: Option<Handle<BevyMesh>>,
    glow_entity: Option<Entity>,
    glow_material: Option<Handle<StandardMaterial>>,
    glow_handle: Option<Handle<BevyMesh>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TeleportPhase {
    Exit,
    Loading,
    Collapse,
    Arrive,
}

#[derive(Resource, Default)]
pub(crate) struct TeleportState {
    phase: Option<TeleportPhase>,
    source_feet: Vec3,
    target: Option<Vec3>,
    focus_chunks: Vec<StreamChunk>,
    elapsed: f32,
    loading_hold: f32,
    loading_elapsed: f32,
    airdrop: bool,
}

impl TeleportState {
    pub(crate) fn active(&self) -> bool {
        self.phase.is_some()
    }

    fn hides_protagonist(&self) -> bool {
        !self.airdrop
            && matches!(
                self.phase,
                Some(TeleportPhase::Loading | TeleportPhase::Collapse)
            )
    }

    /// While the light curtain is active, horizontal/side attacks are blocked;
    /// attacks coming from above the open top can still hit the character.
    #[allow(dead_code)]
    pub(crate) fn attack_blocked_from(&self, defender_feet: Vec3, attacker: Vec3) -> bool {
        if self.airdrop || !self.curtain_active() {
            return false;
        }
        let top = defender_feet.y + TELEPORT_CURTAIN_HEIGHT;
        attacker.y < top
    }

    fn curtain_active(&self) -> bool {
        matches!(
            self.phase,
            Some(
                TeleportPhase::Exit
                    | TeleportPhase::Loading
                    | TeleportPhase::Collapse
                    | TeleportPhase::Arrive
            )
        )
    }
}

pub(crate) fn handle_marker_command(
    line: &str,
    registry: &mut MarkerRegistry,
    buildings: &mut BuildingRegistry,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let command = parts.first().copied().unwrap_or("");
    if !matches!(
        command,
        "mark" | "marker" | "markers" | "tp" | "teleport" | "array" | "arrays" | "airdrop"
    ) {
        return false;
    }
    let reply = if command == "airdrop" {
        if parts.len() < 3 {
            "usage: airdrop <x> <z> (god mode)".to_string()
        } else if let (Ok(x), Ok(z)) = (parts[1].parse::<f32>(), parts[2].parse::<f32>()) {
            registry.pending_airdrop = Some([x, z]);
            format!("airdrop queued: ({x:.1}, {z:.1})")
        } else {
            "usage: airdrop <x> <z> (god mode)".to_string()
        }
    } else if matches!(command, "array" | "arrays") {
        let arrays = |buildings: &BuildingRegistry| -> Vec<BuildingPlacement> {
            buildings
                .buildings
                .iter()
                .filter(|b| b.stages.kind == "teleport_array")
                .cloned()
                .collect()
        };
        match parts.get(1).copied() {
            Some("add") => {
                if buildings.pending_array.is_some() {
                    "array add already pending".to_string()
                } else {
                    let name = if parts.len() > 2 {
                        parts[2..].join(" ")
                    } else {
                        format!("array-{}", buildings.next_id)
                    };
                    buildings.pending_array = Some(name.clone());
                    format!("array add queued: {name}")
                }
            }
            Some("list") => {
                let list = arrays(buildings);
                if list.is_empty() {
                    "no teleport arrays".to_string()
                } else {
                    list.iter()
                        .map(|array| {
                            format!(
                                "#{} {} @({:.1},{:.1},{:.1})",
                                array.id,
                                array.name,
                                array.position[0],
                                array.position[1],
                                array.position[2]
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" | ")
                }
            }
            Some("remove") => {
                if let Some(id) = parts.get(2).and_then(|v| v.parse::<u32>().ok()) {
                    let before = buildings.buildings.len();
                    buildings
                        .buildings
                        .retain(|b| !(b.id == id && b.stages.kind == "teleport_array"));
                    if buildings.buildings.len() != before {
                        buildings.revision = buildings.revision.wrapping_add(1);
                        format!("removed teleport array #{id}")
                    } else {
                        format!("teleport array #{id} not found")
                    }
                } else {
                    "usage: array remove <id>".to_string()
                }
            }
            Some("teleport" | "tp") => {
                if parts.len() < 3 {
                    "usage: array teleport <id|name>".to_string()
                } else {
                    let query = parts[2..].join(" ");
                    registry.pending_teleport = Some(format!("array:{query}"));
                    format!("teleport queued: array {query}")
                }
            }
            _ => "usage: array add [name] | array list | array remove <id> | array teleport <id|name>"
                .to_string(),
        }
    } else if matches!(command, "tp" | "teleport") {
        if parts.get(1).copied() == Some("array") {
            if parts.len() < 3 {
                "usage: teleport array <id|name>".to_string()
            } else {
                let query = parts[2..].join(" ");
                registry.pending_teleport = Some(format!("array:{query}"));
                format!("teleport queued: array {query}")
            }
        } else if matches!(parts.get(1).copied(), Some("history" | "list")) {
            if registry.teleport_history.is_empty() {
                "no teleport history".to_string()
            } else {
                registry
                    .teleport_history
                    .iter()
                    .enumerate()
                    .map(|(index, point)| {
                        format!(
                            "#{} @({:.1},{:.1},{:.1})",
                            index + 1,
                            point[0],
                            point[1],
                            point[2]
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            }
        } else if parts.len() < 2 {
            "usage: teleport <name|history-index|array <id|name>> (tp history lists)".to_string()
        } else {
            let query = parts[1..].join(" ");
            registry.pending_teleport = Some(query.clone());
            format!("teleport queued: {query}")
        }
    } else {
        match parts.get(1).copied() {
            Some("list") => {
                if registry.markers.is_empty() {
                    "no markers".to_string()
                } else {
                    registry
                        .markers
                        .iter()
                        .map(|m| {
                            format!(
                                "{} @({:.1},{:.1},{:.1})",
                                m.name, m.position[0], m.position[1], m.position[2]
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" | ")
                }
            }
            Some("remove") => {
                if parts.len() < 3 {
                    "usage: mark remove <name>".to_string()
                } else {
                    let name = parts[2..].join(" ");
                    if name.eq_ignore_ascii_case("home") {
                        "home is the camp default marker; cannot remove".to_string()
                    } else {
                        let before = registry.markers.len();
                        registry
                            .markers
                            .retain(|m| !m.name.eq_ignore_ascii_case(&name));
                        if registry.markers.len() != before {
                            format!("removed marker {name}")
                        } else {
                            format!("marker {name} not found")
                        }
                    }
                }
            }
            _ => {
                let name = if parts.len() > 1 {
                    parts[1..].join(" ")
                } else {
                    registry.next_letter_name()
                };
                registry.pending_mark = Some(name.clone());
                format!("mark queued: {name}")
            }
        }
    };
    push_console_line(console, line, &reply);
    true
}

#[derive(SystemParam)]
struct TeleportResources<'w> {
    markers: ResMut<'w, MarkerRegistry>,
    state: ResMut<'w, TeleportState>,
    focus: ResMut<'w, StreamingFocus>,
    buildings: Res<'w, BuildingRegistry>,
    modes: Res<'w, LudifexModes>,
}

#[allow(clippy::too_many_arguments)]
fn begin_teleport(
    state: &mut TeleportState,
    source: Vec3,
    target: Vec3,
    airdrop: bool,
    map: Option<&HeightMap>,
) {
    state.source_feet = source;
    state.target = Some(target);
    state.elapsed = 0.0;
    state.loading_hold = 0.0;
    state.loading_elapsed = 0.0;
    state.airdrop = airdrop;
    state.phase = Some(if airdrop {
        TeleportPhase::Loading
    } else {
        TeleportPhase::Exit
    });
    let chunk = chunk_key(target.x, target.z, FOG_CELL);
    state.focus_chunks.clear();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let key = (chunk.0 + dx, chunk.1 + dz);
            if let Some(map) = map
                && map.contains_chunk(chunk_from_coords(key.0, key.1))
            {
                state.focus_chunks.push(key);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn drive_teleport(
    time: Res<Time>,
    resources: TeleportResources,
    mut anchor: ResMut<ProtagonistAnchor>,
    mut locomotion: ResMut<PlayerLocomotion>,
    mut console: ResMut<LudifexConsole>,
    world: Res<LudifexWorld>,
    obstacles: Option<Res<LudifexObstacles>>,
    subspace: Res<SubspaceState>,
    mut players: Query<(&mut Transform, &LudifexPlayer)>,
    terrain: Query<&StreamedTerrainChunk>,
    mut injected: ResMut<CommandInputQueue>,
) {
    let TeleportResources {
        mut markers,
        mut state,
        mut focus,
        buildings,
        modes,
    } = resources;
    if subspace.inside || subspace.loading.is_some() {
        return;
    }
    let god = modes.main == MainMode::God;
    if let Some(name) = markers.pending_mark.take()
        && let Some((transform, _)) = players.iter().next()
    {
        let x = transform.translation.x;
        let z = transform.translation.z;
        if world.0.heightmap().is_some() {
            let y = anchor.0.y;
            let (_id, updated) = markers.upsert_marker(name.clone(), [x, y, z]);
            push_console_line(
                &mut console,
                "mark",
                &format!(
                    "{} marker {name} at ({x:.1}, {y:.1}, {z:.1})",
                    if updated { "updated" } else { "created" }
                ),
            );
        }
    }
    if state.phase.is_none()
        && let Some([x, z]) = markers.pending_airdrop.take()
    {
        if !god {
            push_console_line(&mut console, "airdrop", "airdrop is god mode only");
        } else if let Some(map) = world.0.heightmap() {
            if map.contains_point(x, z) {
                let target = Vec3::new(x, map.height_at(x, z), z);
                let source = players
                    .iter()
                    .next()
                    .map(|(transform, _)| {
                        Vec3::new(
                            transform.translation.x,
                            transform.translation.y - locomotion.eye_height.max(1.7),
                            transform.translation.z,
                        )
                    })
                    .unwrap_or(target);
                begin_teleport(&mut state, source, target, true, world.0.heightmap());
                push_console_line(
                    &mut console,
                    "airdrop",
                    &format!("airdrop queued: ({x:.1}, {z:.1})"),
                );
            } else {
                push_console_line(
                    &mut console,
                    "airdrop",
                    "refused: outside the map footprint",
                );
            }
        }
    }
    if state.phase.is_none()
        && let Some(query) = markers.pending_teleport.take()
    {
        let (found, label) = if let Some(array_query) = query.strip_prefix("array:") {
            let array = buildings
                .buildings
                .iter()
                .find(|building| {
                    building.stages.kind == "teleport_array"
                        && (building.id.to_string() == array_query
                            || building.name.eq_ignore_ascii_case(array_query))
                })
                .map(|building| {
                    (
                        Vec3::from_array(building.position),
                        format!("#{} {}", building.id, building.name),
                    )
                });
            (array, "array")
        } else if !query.is_empty() && query.chars().all(|character| character.is_ascii_digit()) {
            let index = query.parse::<usize>().ok().filter(|index| *index >= 1);
            let entry = index.and_then(|index| {
                markers
                    .teleport_history
                    .get(index - 1)
                    .map(|point| (Vec3::from_array(*point), format!("#{index}")))
            });
            (entry, "history")
        } else {
            let marker = markers
                .markers
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(&query))
                .map(|m| (Vec3::from_array(m.position), m.name.clone()));
            (marker, "marker")
        };
        if let Some((target, target_label)) = found {
            markers.record_teleport(target.to_array());
            let source = players
                .iter()
                .next()
                .map(|(transform, _)| {
                    Vec3::new(
                        transform.translation.x,
                        transform.translation.y - locomotion.eye_height.max(1.7),
                        transform.translation.z,
                    )
                })
                .unwrap_or(target);
            begin_teleport(&mut state, source, target, god, world.0.heightmap());
            push_console_line(
                &mut console,
                "teleport",
                &format!(
                    "teleporting to {label} {target_label} @({:.1},{:.1},{:.1})",
                    target.x, target.y, target.z
                ),
            );
        } else {
            push_console_line(
                &mut console,
                "teleport",
                &format!("{label} not found: {query}"),
            );
        }
    }
    let Some(phase) = state.phase else {
        return;
    };
    let target = state.target.unwrap_or(state.source_feet);
    let source = state.source_feet;
    let eye_height = locomotion.eye_height.max(1.7);
    // The teleported character stays still for the whole teleport channel;
    // input capture also suppresses movement/action input.
    let lock_feet = match phase {
        TeleportPhase::Arrive => target,
        _ => source,
    };
    locomotion.horizontal_velocity = Vec2::ZERO;
    locomotion.vertical_velocity = 0.0;
    locomotion.grounded = true;
    locomotion.action = MoveAction::Walk;
    locomotion.jumps_used = 0;
    if let Some((mut transform, _)) = players.iter_mut().next() {
        transform.translation = Vec3::new(lock_feet.x, lock_feet.y + eye_height, lock_feet.z);
    }
    anchor.0 = lock_feet;
    let dt = time.delta_secs();
    match phase {
        TeleportPhase::Exit => {
            state.elapsed += dt;
            if state.elapsed >= TELEPORT_RISE_TIME + TELEPORT_STAGE_HOLD {
                state.phase = Some(TeleportPhase::Loading);
                state.elapsed = 0.0;
                state.loading_hold = 0.0;
            }
        }
        TeleportPhase::Loading => {
            state.elapsed += dt;
            state.loading_elapsed += dt;
            for key in &state.focus_chunks {
                focus.chunks.insert(chunk_from_coords(key.0, key.1));
            }
            let target_chunk = chunk_key(target.x, target.z, FOG_CELL);
            let loaded = terrain
                .iter()
                .any(|streamed| chunk_coords(streamed.chunk) == target_chunk);
            // An elevated target (tree canopy, built top) also needs its
            // standing support streamed in before the character arrives;
            // otherwise the first grounded tick has nothing to stand on and
            // the player falls back to the ground.
            let support_fallback = world.0.heightmap().and_then(|map| {
                let terrain_y = map.height_at(target.x, target.z);
                if target.y <= terrain_y + 0.2 {
                    return None;
                }
                let support = obstacles.as_deref().map_or(terrain_y, |obstacles| {
                    obstacles.support_height(
                        target.x,
                        target.z,
                        PLAYER_RADIUS,
                        target.y + 0.05,
                        terrain_y,
                    )
                });
                (support < target.y - 0.05).then_some(support)
            });
            let support_ready = support_fallback.is_none();
            let timed_out = state.loading_elapsed >= TELEPORT_LOAD_TIMEOUT;
            if loaded {
                state.loading_hold += dt;
            } else {
                state.loading_hold = 0.0;
            }
            if loaded
                && (state.airdrop
                    || (state.loading_hold >= TELEPORT_STAGE_HOLD
                        && (support_ready || timed_out)))
            {
                if state.airdrop {
                    if let Some((mut transform, _)) = players.iter_mut().next() {
                        transform.translation = Vec3::new(
                            target.x,
                            target.y + GOD_AIRDROP_HEIGHT + eye_height,
                            target.z,
                        );
                    }
                    anchor.0 = Vec3::new(target.x, target.y + GOD_AIRDROP_HEIGHT, target.z);
                    locomotion.feet_y = target.y + GOD_AIRDROP_HEIGHT;
                    locomotion.vertical_velocity = 0.0;
                    locomotion.horizontal_velocity = Vec2::ZERO;
                    locomotion.grounded = false;
                    locomotion.action = MoveAction::Walk;
                    locomotion.jumps_used = 0;
                    injected.0.push_back(StreamCommand::Teleport {
                        feet: [target.x, target.y + GOD_AIRDROP_HEIGHT, target.z],
                        grounded: false,
                    });
                    state.phase = None;
                    state.target = None;
                    state.elapsed = 0.0;
                    state.airdrop = false;
                    state.focus_chunks.clear();
                    push_console_line(
                        &mut console,
                        "airdrop",
                        &format!(
                            "airdrop at ({:.1}, {:.1}) from +{GOD_AIRDROP_HEIGHT:.0}m",
                            target.x, target.z
                        ),
                    );
                } else {
                    if let Some(fallback) = support_fallback {
                        // Support never streamed in (e.g. the tree was
                        // chopped): land on the actual surface below instead
                        // of hanging at the old canopy height.
                        state.target = Some(Vec3::new(target.x, fallback, target.z));
                        push_console_line(
                            &mut console,
                            "teleport",
                            &format!(
                                "target support missing; landing at height {fallback:.1}"
                            ),
                        );
                    }
                    state.elapsed = 0.0;
                    state.phase = Some(TeleportPhase::Collapse);
                }
            }
        }
        TeleportPhase::Collapse => {
            state.elapsed += dt;
            if state.elapsed >= TELEPORT_COLLAPSE_TIME {
                if let Some((mut transform, _)) = players.iter_mut().next() {
                    transform.translation = Vec3::new(target.x, target.y + eye_height, target.z);
                }
                anchor.0 = target;
                locomotion.feet_y = target.y;
                // The locomotion stream operator owns position/feet_y: send
                // the teleport through the stream so the next fixed tick's
                // mirror carries the target instead of the pre-teleport pose.
                injected.0.push_back(StreamCommand::Teleport {
                    feet: target.to_array(),
                    grounded: true,
                });
                state.elapsed = 0.0;
                state.phase = Some(TeleportPhase::Arrive);
            }
        }
        TeleportPhase::Arrive => {
            state.elapsed += dt;
            if state.elapsed >= TELEPORT_ARRIVE_TIME {
                state.phase = None;
                state.target = None;
                state.elapsed = 0.0;
                state.focus_chunks.clear();
            }
        }
    }
}

const FOG_CELL: f32 = 16.0;
const FOG_RADIUS_CHUNKS: i32 = 10;
const SNIPER_MAX_CHARGES: u8 = 2;
const SNIPER_RECHARGE_SECS: f32 = 12.0;
const SNIPER_RANGE: f32 = 180.0;
const SNIPER_HALF_ANGLE_DEG: f32 = 15.0;
const SNIPER_REVEAL_TTL: f32 = 20.0;

/// Fog-of-war state: unrevealed unloaded chunks are covered by fog tiles.
/// The sniper skill reveals a directional cone (limited by range, cone angle,
/// 2 charges with recharge, and a 20 s reveal lifetime), forcing those chunks
/// to stream in until the reveal expires.
#[derive(Resource)]
pub(crate) struct FogState {
    pending: Option<f32>,
    charges: u8,
    recharge: f32,
    revealed: std::collections::BTreeMap<StreamChunk, f32>,
    fog_tiles: std::collections::BTreeSet<StreamChunk>,
}

impl FogState {
    fn new() -> Self {
        Self {
            pending: None,
            charges: SNIPER_MAX_CHARGES,
            recharge: 0.0,
            revealed: std::collections::BTreeMap::new(),
            fog_tiles: std::collections::BTreeSet::new(),
        }
    }
}

#[derive(Resource)]
struct FogAssets {
    mesh: Handle<BevyMesh>,
    material: Handle<StandardMaterial>,
}

#[derive(Component)]
struct FogTile {
    chunk: StreamChunk,
}

pub(crate) fn handle_building_command(
    line: &str,
    registry: &mut BuildingRegistry,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if !matches!(parts.first().copied(), Some("building" | "buildings")) {
        return false;
    }
    let reply = match parts.get(1).copied() {
        Some("add") => {
            let width = parts
                .get(2)
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(8.0)
                .clamp(2.0, 40.0);
            let depth = parts
                .get(3)
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(6.0)
                .clamp(2.0, 40.0);
            let height = parts
                .get(4)
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(4.2)
                .clamp(2.0, 20.0);
            if registry.pending_add.is_some() {
                "building add already pending".to_string()
            } else {
                registry.pending_add = Some([width, depth, height]);
                format!("building add queued: {width:.1} x {depth:.1} x {height:.1}")
            }
        }
        Some("list") => {
            let list: Vec<String> = registry
                .buildings
                .iter()
                .map(|b| {
                    format!(
                        "#{} @({:.1},{:.1}) {:.1}x{:.1}x{:.1}",
                        b.id, b.position[0], b.position[2], b.width, b.depth, b.height
                    )
                })
                .collect();
            if list.is_empty() {
                "no buildings".to_string()
            } else {
                list.join(" | ")
            }
        }
        Some("remove") => {
            if let Some(id) = parts.get(2).and_then(|v| v.parse::<u32>().ok()) {
                let before = registry.buildings.len();
                registry.buildings.retain(|b| b.id != id);
                if registry.buildings.len() != before {
                    registry.revision = registry.revision.wrapping_add(1);
                    format!("removed building #{id}")
                } else {
                    format!("building #{id} not found")
                }
            } else {
                "usage: building remove <id>".to_string()
            }
        }
        _ => "usage: building add [width depth height] | building list | building remove <id>"
            .to_string(),
    };
    push_console_line(console, line, &reply);
    true
}

fn drive_buildings(
    mut registry: ResMut<BuildingRegistry>,
    world: Res<LudifexWorld>,
    players: Query<(&Transform, &LudifexPlayer)>,
    mut console: ResMut<LudifexConsole>,
) {
    let pending_array = registry.pending_array.take();
    let Some([width, depth, height]) = registry.pending_add.take() else {
        if let Some(name) = pending_array {
            place_teleport_array(&mut registry, &world, &players, &mut console, name);
        }
        return;
    };
    let Some((transform, player)) = players.iter().next() else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let dir = Vec2::new(-player.yaw.sin(), -player.yaw.cos());
    let x = transform.translation.x + dir.x * 8.0;
    let z = transform.translation.z + dir.y * 8.0;
    if !map.contains_point(x, z) {
        push_console_line(
            &mut console,
            "building add",
            "refused: position outside the map footprint",
        );
        return;
    }
    let id = registry.next_id;
    registry.next_id += 1;
    let y = map.height_at(x, z);
    let half_w = width * 0.5;
    let half_d = depth * 0.5;
    let stages = StagedBuildingInputs {
        kind: "cabin".to_string(),
        stage: 3,
        foundations: Vec::new(),
        curve: vec![
            CurvePointInput {
                point: [-half_w, -half_d],
                handle: [0.0, 0.0],
            },
            CurvePointInput {
                point: [half_w, -half_d],
                handle: [0.0, 0.0],
            },
            CurvePointInput {
                point: [half_w, half_d],
                handle: [0.0, 0.0],
            },
            CurvePointInput {
                point: [-half_w, half_d],
                handle: [0.0, 0.0],
            },
        ],
        closed: true,
        thickness: 0.35,
        height,
        decorations: Vec::new(),
        fill_progress: 1.0,
        ridge_length: 0.0,
    };
    registry.buildings.push(BuildingPlacement {
        id,
        name: String::new(),
        position: [x, y, z],
        yaw: player.yaw,
        width,
        depth,
        height,
        stages,
    });
    registry.revision = registry.revision.wrapping_add(1);
    push_console_line(
        &mut console,
        "building add",
        &format!("placed building #{id} at ({x:.1}, {y:.1}, {z:.1})"),
    );
}

fn place_teleport_array(
    registry: &mut BuildingRegistry,
    world: &LudifexWorld,
    players: &Query<(&Transform, &LudifexPlayer)>,
    console: &mut LudifexConsole,
    name: String,
) {
    let Some((transform, player)) = players.iter().next() else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let dir = Vec2::new(-player.yaw.sin(), -player.yaw.cos());
    let x = transform.translation.x + dir.x * 4.0;
    let z = transform.translation.z + dir.y * 4.0;
    if !map.contains_point(x, z) {
        push_console_line(
            console,
            "array add",
            "refused: position outside the map footprint",
        );
        return;
    }
    let id = registry.next_id;
    registry.next_id += 1;
    let y = map.height_at(x, z);
    let width = 3.0f32;
    let depth = 3.0f32;
    let height = 0.2f32;
    registry.buildings.push(BuildingPlacement {
        id,
        name: name.clone(),
        position: [x, y, z],
        yaw: player.yaw,
        width,
        depth,
        height,
        stages: StagedBuildingInputs {
            kind: "teleport_array".to_string(),
            stage: 3,
            curve: Vec::new(),
            closed: true,
            thickness: 0.2,
            height,
            foundations: Vec::new(),
            decorations: Vec::new(),
            fill_progress: 1.0,
            ridge_length: 0.0,
        },
    });
    registry.revision = registry.revision.wrapping_add(1);
    push_console_line(
        console,
        "array add",
        &format!("placed teleport array #{id} {name} at ({x:.1}, {y:.1}, {z:.1})"),
    );
}

fn push_console_line(console: &mut LudifexConsole, line: &str, reply: &str) {
    console.output.push(format!("> {}", line.trim()));
    console.output.push(reply.to_string());
    if console.output.len() > 120 {
        let drop = console.output.len() - 120;
        console.output.drain(0..drop);
    }
    console.revision = console.revision.wrapping_add(1);
}

pub(crate) fn handle_fog_command(
    line: &str,
    state: &mut FogState,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if !matches!(parts.first().copied(), Some("sniper" | "fog")) {
        return false;
    }
    let reply = match parts.get(1).copied() {
        Some("reveal" | "clear") => {
            if state.pending.is_some() {
                "fog reveal already pending".to_string()
            } else if state.charges == 0 {
                format!("no charges; next charge in {:.1}s", state.recharge.max(0.0))
            } else {
                let offset = parts
                    .get(2)
                    .and_then(|value| value.parse::<f32>().ok())
                    .unwrap_or(0.0);
                state.pending = Some(offset);
                format!(
                    "sniper reveal queued: cone {} deg, range {:.0}m, charges {}/{}",
                    SNIPER_HALF_ANGLE_DEG * 2.0,
                    SNIPER_RANGE,
                    state.charges - 1,
                    SNIPER_MAX_CHARGES
                )
            }
        }
        _ => "usage: sniper reveal [offset_deg] | fog reveal [offset_deg]".to_string(),
    };
    push_console_line(console, line, &reply);
    true
}

#[allow(clippy::too_many_arguments)]
fn drive_fog(
    time: Res<Time>,
    mut state: ResMut<FogState>,
    mut focus: ResMut<StreamingFocus>,
    mut console: ResMut<LudifexConsole>,
    subspace: Res<SubspaceState>,
    world: Res<LudifexWorld>,
    players: Query<(&Transform, &LudifexPlayer)>,
) {
    if subspace.inside || subspace.loading.is_some() {
        focus.chunks.clear();
        state.pending = None;
        return;
    }
    let dt = time.delta_secs();
    if state.charges < SNIPER_MAX_CHARGES {
        state.recharge -= dt;
        if state.recharge <= 0.0 {
            state.charges += 1;
            state.recharge = if state.charges < SNIPER_MAX_CHARGES {
                SNIPER_RECHARGE_SECS
            } else {
                0.0
            };
        }
    }
    let now = time.elapsed_secs();
    let before = state.revealed.len();
    state.revealed.retain(|_, expiry| *expiry > now);
    let Some(pending_offset) = state.pending.take() else {
        // keep focus in sync with expiring reveals
        if state.revealed.len() != before || !focus.chunks.is_empty() {
            focus.chunks.clear();
            for key in state.revealed.keys() {
                focus.chunks.insert(chunk_from_coords(key.0, key.1));
            }
        }
        return;
    };
    if state.charges == 0 {
        push_console_line(
            &mut console,
            "sniper reveal",
            &format!("no charges; next charge in {:.1}s", state.recharge.max(0.0)),
        );
        return;
    }
    let Some((transform, player)) = players.iter().next() else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let origin = Vec2::new(transform.translation.x, transform.translation.z);
    let angle = player.yaw + pending_offset.to_radians();
    let dir = Vec2::new(-angle.sin(), -angle.cos());
    let half_angle = SNIPER_HALF_ANGLE_DEG.to_radians();
    let cos_half = half_angle.cos();
    let reach = (SNIPER_RANGE / FOG_CELL).ceil() as i32;
    let pcx = (origin.x / FOG_CELL).floor() as i32;
    let pcz = (origin.y / FOG_CELL).floor() as i32;
    let mut revealed_count = 0usize;
    let expiry = now + SNIPER_REVEAL_TTL;
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let key = (pcx + dx, pcz + dz);
            let center = Vec2::new(
                (key.0 as f32 + 0.5) * FOG_CELL,
                (key.1 as f32 + 0.5) * FOG_CELL,
            );
            let rel = center - origin;
            let dist = rel.length();
            if dist > SNIPER_RANGE {
                continue;
            }
            if dist >= 12.0 && rel.dot(dir) / dist < cos_half {
                continue;
            }
            if !map.contains_point(center.x, center.y) {
                continue;
            }
            state
                .revealed
                .entry(key)
                .and_modify(|value| *value = expiry)
                .or_insert(expiry);
            revealed_count += 1;
        }
    }
    state.charges -= 1;
    if state.recharge <= 0.0 {
        state.recharge = SNIPER_RECHARGE_SECS;
    }
    focus.chunks.clear();
    for key in state.revealed.keys() {
        focus.chunks.insert(chunk_from_coords(key.0, key.1));
    }
    push_console_line(
        &mut console,
        "sniper reveal",
        &format!(
            "revealed {revealed_count} chunks for {:.0}s; charges {}/{}",
            SNIPER_REVEAL_TTL, state.charges, SNIPER_MAX_CHARGES
        ),
    );
}

#[allow(clippy::too_many_arguments)]
fn sync_fog_tiles(
    mut commands: Commands,
    mut state: ResMut<FogState>,
    subspace: Res<SubspaceState>,
    spec: Option<Res<WorldStreamSpec>>,
    world: Res<LudifexWorld>,
    terrain: Query<&StreamedTerrainChunk>,
    players: Query<&Transform, With<LudifexPlayer>>,
    assets: Option<Res<FogAssets>>,
    tiles: Query<(Entity, &FogTile)>,
) {
    if subspace.inside || subspace.loading.is_some() || spec.is_none() {
        for (entity, _) in &tiles {
            commands.entity(entity).despawn();
        }
        state.fog_tiles.clear();
        return;
    }
    let Some(assets) = assets else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    let Some(player) = players.iter().next() else {
        return;
    };
    let loaded: std::collections::BTreeSet<StreamChunk> = terrain
        .iter()
        .map(|streamed| chunk_coords(streamed.chunk))
        .collect();
    let pc = chunk_key(player.translation.x, player.translation.z, FOG_CELL);
    let radius_sq = (FOG_RADIUS_CHUNKS * FOG_RADIUS_CHUNKS) as f32;
    let mut desired = std::collections::BTreeSet::new();
    for dz in -FOG_RADIUS_CHUNKS..=FOG_RADIUS_CHUNKS {
        for dx in -FOG_RADIUS_CHUNKS..=FOG_RADIUS_CHUNKS {
            if (dx * dx + dz * dz) as f32 > radius_sq {
                continue;
            }
            let key = (pc.0 + dx, pc.1 + dz);
            if loaded.contains(&key) || state.revealed.contains_key(&key) {
                continue;
            }
            let center_x = (key.0 as f32 + 0.5) * FOG_CELL;
            let center_z = (key.1 as f32 + 0.5) * FOG_CELL;
            if !map.contains_point(center_x, center_z) {
                continue;
            }
            desired.insert(key);
        }
    }
    for (entity, tile) in &tiles {
        if !desired.contains(&tile.chunk) {
            commands.entity(entity).despawn();
        }
    }
    for key in desired.difference(&state.fog_tiles) {
        let x = (key.0 as f32 + 0.5) * FOG_CELL;
        let z = (key.1 as f32 + 0.5) * FOG_CELL;
        commands.spawn((
            FogTile { chunk: *key },
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            Transform::from_xyz(x, 20.0, z),
            NotShadowCaster,
        ));
    }
    state.fog_tiles = desired;
}

/// Shared presentation shell: one scene camera rendering to the offscreen
/// viewport image, the UI camera, lights, and the selection-ring mesh entity.
/// Scene loaders create world/arena content on top of this shell.
fn setup_shared_shell(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<BevyMesh>>,
) {
    let viewport_image = images.add(Image::new_target_texture(
        1280,
        720,
        TextureFormat::Bgra8UnormSrgb,
        None,
    ));
    let scene_camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: -1,
                ..default()
            },
            RenderTarget::Image(viewport_image.into()),
            Msaa::Sample4,
            FollowCamera,
            Transform::from_xyz(0.0, 1.7, 0.0),
            Tonemapping::KhronosPbrNeutral,
            DistanceFog {
                color: Color::srgb(0.62, 0.78, 0.92),
                falloff: FogFalloff::Linear {
                    start: 80.0,
                    end: 320.0,
                },
                ..default()
            },
        ))
        .id();
    commands.spawn((
        Camera2d,
        IsDefaultUiCamera,
        Camera {
            order: 1,
            clear_color: Color::srgb(0.04, 0.055, 0.08).into(),
            ..default()
        },
    ));
    viewport_frame::spawn_viewport_frame(&mut commands, scene_camera);
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.95, 0.84),
            illuminance: 2_600.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(canopy::default_sun_rotation()),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.72, 0.82, 1.0),
        brightness: 2_200.0,
        ..default()
    });
    commands.insert_resource(ClearColor(Color::srgb(0.50, 0.74, 0.94)));
    let ring_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        metallic: 0.0,
        perceptual_roughness: 0.8,
        reflectance: 0.0,
        ..default()
    });
    let ring_entity = commands
        .spawn((
            MeshMaterial3d(ring_material.clone()),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    commands.insert_resource(CharacterRingVisual {
        entity: ring_entity,
        handle: None,
    });
    let fog_mesh = meshes.add(Cuboid::new(16.0, 80.0, 16.0));
    let fog_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.045, 0.06, 0.085, 0.88),
        alpha_mode: bevy::material::AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(FogAssets {
        mesh: fog_mesh,
        material: fog_material,
    });
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let wall = materials.add(StandardMaterial {
        base_color: Color::srgb(0.56, 0.41, 0.27),
        metallic: 0.0,
        perceptual_roughness: 0.92,
        reflectance: 0.0,
        ..default()
    });
    let roof = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.19, 0.16),
        metallic: 0.0,
        perceptual_roughness: 0.95,
        reflectance: 0.0,
        ..default()
    });
    let foundation = materials.add(StandardMaterial {
        base_color: Color::srgb(0.38, 0.36, 0.33),
        metallic: 0.0,
        perceptual_roughness: 0.95,
        reflectance: 0.0,
        ..default()
    });
    commands.insert_resource(BuildingAssets {
        cube,
        wall,
        roof,
        foundation,
    });
    let teleport_line_entity = commands
        .spawn((
            MeshMaterial3d(ring_material.clone()),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    let teleport_surface_material = materials.add(StandardMaterial {
        base_color: Color::srgba(
            CHARACTER_RING_RGB[0],
            CHARACTER_RING_RGB[1],
            CHARACTER_RING_RGB[2],
            0.0,
        ),
        alpha_mode: bevy::material::AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let teleport_surface_entity = commands
        .spawn((
            MeshMaterial3d(teleport_surface_material.clone()),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    let teleport_glow_material = materials.add(StandardMaterial {
        base_color: Color::srgba(
            CHARACTER_RING_RGB[0],
            CHARACTER_RING_RGB[1],
            CHARACTER_RING_RGB[2],
            0.0,
        ),
        alpha_mode: bevy::material::AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let teleport_glow_entity = commands
        .spawn((
            MeshMaterial3d(teleport_glow_material.clone()),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    commands.insert_resource(TeleportLineVisual {
        entity: Some(teleport_line_entity),
        handle: None,
        surface_entity: Some(teleport_surface_entity),
        surface_material: Some(teleport_surface_material),
        surface_handle: None,
        glow_entity: Some(teleport_glow_entity),
        glow_material: Some(teleport_glow_material),
        glow_handle: None,
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SceneLayer {
    Terrain,
    Player,
    Buildings,
    Vegetation,
    Characters,
}

impl SceneLayer {
    const ALL: [SceneLayer; 5] = [
        SceneLayer::Terrain,
        SceneLayer::Player,
        SceneLayer::Buildings,
        SceneLayer::Vegetation,
        SceneLayer::Characters,
    ];
}

/// Marker for entities belonging to the main world scene, grouped by loading
/// layer so subspace enter/exit can hide/unhide them in load order.
#[derive(Component, Clone, Copy)]
pub(crate) struct WorldSceneObject {
    pub(crate) layer: SceneLayer,
}

/// Marker for entities created inside a subspace (arena floor, target).
#[derive(Component)]
pub(crate) struct SubspaceObject {
    pub(crate) layer: SceneLayer,
}

struct SubspaceBackup {
    world: ludifex_world::World,
    obstacles: LudifexObstacles,
    characters: LudifexCharacters,
    tree_collisions: tree_lifecycle::TreeCollisions,
    locomotion: PlayerLocomotion,
    action: LudifexAction,
    anchor: Vec3,
    player_transform: Transform,
    player: LudifexPlayer,
    selected_characters: Vec<u32>,
}

struct SubspaceLoad {
    entering: bool,
    stage: usize,
}

/// Runtime subspace controller. `request` is set by the console command
/// `subspace enter|arena|exit|world`; `drive_subspace` runs the four load
/// stages in order instead of rebuilding the main world.
#[derive(Resource, Default)]
pub(crate) struct SubspaceState {
    pub(crate) request: Option<bool>,
    loading: Option<SubspaceLoad>,
    backup: Option<SubspaceBackup>,
    inside: bool,
}

const ARENA_CENTER: Vec3 = Vec3::new(32.0, 0.0, 32.0);
const ARENA_TARGET_POS: Vec3 = Vec3::new(32.0, 0.0, 28.8);

pub(crate) fn handle_subspace_command(
    line: &str,
    state: &mut SubspaceState,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.first() != Some(&"subspace") {
        return false;
    }
    let reply = match parts.get(1).copied() {
        Some("enter" | "arena") => {
            if state.inside {
                "already inside subspace".to_string()
            } else if state.request.is_some() || state.loading.is_some() {
                "subspace transition already pending".to_string()
            } else {
                state.request = Some(true);
                "entering subspace...".to_string()
            }
        }
        Some("exit" | "world") => {
            if !state.inside {
                "not inside subspace".to_string()
            } else if state.request.is_some() || state.loading.is_some() {
                "subspace transition already pending".to_string()
            } else {
                state.request = Some(false);
                "leaving subspace...".to_string()
            }
        }
        _ => "usage: subspace enter|arena | subspace exit|world".to_string(),
    };
    console.output.push(format!("> {}", line.trim()));
    console.output.push(reply);
    if console.output.len() > 120 {
        let drop = console.output.len() - 120;
        console.output.drain(0..drop);
    }
    console.revision = console.revision.wrapping_add(1);
    true
}

/// Loading overlay UI (full-screen scrim, stage label, progress bar). It is
/// shown by `sync_subspace_loading_ui` while a subspace transition runs.
fn face_budget_from_env() -> Option<usize> {
    std::env::var("LUDIFEX_FACE_BUDGET")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
}

fn spawn_arena_floor(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    marker: Option<SceneLayer>,
) {
    let mut floor = lowpoly::FlatMesh::default();
    for plank in 0..14 {
        let x = ARENA_CENTER.x - 6.5 + plank as f32;
        push_box(
            &mut floor,
            Vec3::new(x, ARENA_CENTER.y - 0.04, ARENA_CENTER.z),
            Vec3::new(0.48, 0.06, 7.0),
            0.0,
        );
    }
    let floor_handle = meshes.add(floor.into_bevy());
    let wood = materials.add(StandardMaterial {
        base_color: Color::srgb(0.46, 0.31, 0.18),
        metallic: 0.0,
        perceptual_roughness: 0.9,
        reflectance: 0.02,
        ..default()
    });
    let mut floor_entity = commands.spawn((Mesh3d(floor_handle), MeshMaterial3d(wood)));
    if let Some(layer) = marker {
        floor_entity.insert(SubspaceObject { layer });
    }
}

fn spawn_arena_target(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    marker: Option<SceneLayer>,
) -> Option<Entity> {
    let spawn = CharacterSpawn {
        id: 1,
        name: "Target".to_string(),
        protagonist: false,
        model: CharacterModel::WoodenMannequin,
        position: [ARENA_TARGET_POS.x, ARENA_TARGET_POS.y, ARENA_TARGET_POS.z],
        yaw: std::f32::consts::PI,
        can_fly: false,
        scale: 1.0,
        scene: None,
        asset_path: None,
    };
    let spawned = spawn_characters(
        commands,
        meshes,
        materials,
        Handle::default(),
        Handle::default(),
        std::slice::from_ref(&spawn),
        face_budget_from_env(),
    );
    let entity = spawned.first().copied()?;
    commands.entity(entity).insert(TrainingTarget {
        home: ARENA_TARGET_POS,
        yaw: std::f32::consts::PI,
        hitstun: 0.0,
        hit_dir: Vec3::NEG_Z,
        hit_this_action: false,
    });
    if let Some(layer) = marker {
        commands.entity(entity).insert(SubspaceObject { layer });
    }
    Some(entity)
}

fn arena_obstacles() -> LudifexObstacles {
    let mut obstacles = LudifexObstacles::default();
    obstacles.cylinders.push(CollisionCylinder {
        center: [ARENA_TARGET_POS.x, ARENA_TARGET_POS.z],
        radius: 0.34,
        bottom: ARENA_TARGET_POS.y,
        top: ARENA_TARGET_POS.y + 1.75,
    });
    obstacles
}

#[derive(SystemParam)]
struct SubspaceResources<'w, 's> {
    state: ResMut<'w, SubspaceState>,
    world: ResMut<'w, LudifexWorld>,
    obstacles: ResMut<'w, LudifexObstacles>,
    characters: ResMut<'w, LudifexCharacters>,
    tree_collisions: ResMut<'w, tree_lifecycle::TreeCollisions>,
    locomotion: ResMut<'w, PlayerLocomotion>,
    anchor: ResMut<'w, ProtagonistAnchor>,
    console: ResMut<'w, LudifexConsole>,
    action: ResMut<'w, LudifexAction>,
    meshes: ResMut<'w, Assets<BevyMesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    terrain_streaming: ResMut<'w, TerrainStreaming>,
    storage: Res<'w, SceneStorage>,
    dev_seed: Res<'w, DevSeed>,
    buildings: Res<'w, BuildingRegistry>,
    markers: Res<'w, MarkerRegistry>,
    build_state: Res<'w, build::BuildState>,
    stream: ResMut<'w, LudifexStream>,
    _marker: std::marker::PhantomData<&'s ()>,
}

#[allow(clippy::too_many_arguments)]
fn drive_subspace(
    mut commands: Commands,
    ctx: SubspaceResources,
    mut players: Query<(&mut Transform, &mut LudifexPlayer)>,
    mut world_objects: Query<(&WorldSceneObject, &mut Visibility)>,
    subspace_objects: Query<(Entity, &SubspaceObject)>,
) {
    let SubspaceResources {
        mut state,
        mut world,
        mut obstacles,
        mut characters,
        mut tree_collisions,
        mut locomotion,
        mut anchor,
        mut console,
        mut action,
        mut meshes,
        mut materials,
        mut terrain_streaming,
        storage,
        dev_seed,
        buildings,
        markers,
        build_state,
        mut stream,
        _marker: _,
    } = ctx;
    if let Some(enter) = state.request.take() {
        if enter && !state.inside && state.loading.is_none() {
            let Some((player_transform, player)) = players.iter().next() else {
                return;
            };
            state.backup = Some(SubspaceBackup {
                world: world.0.clone(),
                obstacles: obstacles.clone(),
                characters: characters.clone(),
                tree_collisions: tree_collisions.clone(),
                locomotion: locomotion.clone(),
                action: action.clone(),
                anchor: anchor.0,
                player_transform: *player_transform,
                player: *player,
                selected_characters: console.selected_characters.clone(),
            });
            let snapshot = capture_scene_snapshot(
                &world.0,
                *player_transform,
                player,
                anchor.0,
                dev_seed.0,
                &buildings.buildings,
                &markers.markers,
                &markers.teleport_history,
                &build_state.staged_plans(),
            );
            if let Err(error) = storage.save(SceneId::World, &snapshot) {
                eprintln!("scene save failed: {error}");
            }
            state.loading = Some(SubspaceLoad {
                entering: true,
                stage: 0,
            });
        } else if !enter && state.inside && state.loading.is_none() {
            if let Some((player_transform, player)) = players.iter().next() {
                let snapshot = capture_scene_snapshot(
                    &world.0,
                    *player_transform,
                    player,
                    anchor.0,
                    dev_seed.0,
                    &[],
                    &[],
                    &[],
                    &[],
                );
                if let Err(error) = storage.save(SceneId::Arena, &snapshot) {
                    eprintln!("scene save failed: {error}");
                }
            }
            state.loading = Some(SubspaceLoad {
                entering: false,
                stage: 0,
            });
        }
    }
    // keep the loading overlay synced even when no transition is running
    // (the UI system shares SubspaceState).
    let Some(mut load) = state.loading.take() else {
        return;
    };
    let stage = load.stage;
    {
        if load.entering {
            match stage {
                0 => {
                    for (_, mut visibility) in &mut world_objects {
                        *visibility = Visibility::Hidden;
                    }
                    *terrain_streaming = TerrainStreaming {
                        load_radius: 64.0,
                        keep_radius: 80.0,
                    };
                    let next_version = world
                        .0
                        .heightmap()
                        .map(|map| map.version.wrapping_add(1))
                        .unwrap_or(1);
                    let mut map = HeightMap::new_flat(64, 1.0, 0.0);
                    map.version = next_version;
                    world.0.set_heightmap(map);
                    spawn_arena_floor(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        Some(SceneLayer::Terrain),
                    );
                    *obstacles = arena_obstacles();
                }
                1 => {
                    if let Some((mut transform, mut player)) = players.iter_mut().next() {
                        transform.translation =
                            Vec3::new(ARENA_CENTER.x, ARENA_CENTER.y + 1.7, ARENA_CENTER.z);
                        player.yaw = 0.0;
                        player.pitch = -0.12;
                        player.speed = 3.2;
                    }
                    anchor.0 = ARENA_CENTER;
                    *locomotion = PlayerLocomotion::default();
                    *action = LudifexAction::default();
                    stream.reset();
                    console.selected_characters = vec![0];
                }
                2 | 3 => {}
                4 => {
                    let _ = spawn_arena_target(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        Some(SceneLayer::Characters),
                    );
                    characters.characters = vec![
                        CharacterInfo {
                            id: 0,
                            name: "Hero".to_string(),
                            protagonist: true,
                            can_fly: true,
                        },
                        CharacterInfo {
                            id: 1,
                            name: "Target".to_string(),
                            protagonist: false,
                            can_fly: false,
                        },
                    ];
                }
                _ => {}
            }
        } else {
            match stage {
                0 => {
                    if let Some(backup) = state.backup.as_ref() {
                        world.0 = backup.world.clone();
                        if let Some(mut map) = world.0.heightmap().cloned() {
                            map.version = map.version.wrapping_add(1);
                            world.0.set_heightmap(map);
                        }
                        *obstacles = backup.obstacles.clone();
                        *tree_collisions = backup.tree_collisions.clone();
                        *terrain_streaming = TerrainStreaming {
                            load_radius: 90.0,
                            keep_radius: 120.0,
                        };
                    }
                    for (entity, object) in &subspace_objects {
                        if object.layer == SceneLayer::Terrain {
                            commands.entity(entity).despawn();
                        }
                    }
                    for (object, mut visibility) in &mut world_objects {
                        if object.layer == SceneLayer::Terrain {
                            *visibility = Visibility::Inherited;
                        }
                    }
                }
                1 => {
                    if let Some(backup) = state.backup.as_ref() {
                        if let Some((mut transform, mut player)) = players.iter_mut().next() {
                            *transform = backup.player_transform;
                            *player = backup.player;
                        }
                        anchor.0 = backup.anchor;
                        *locomotion = backup.locomotion.clone();
                        *action = backup.action.clone();
                        stream.reset();
                        console.selected_characters = backup.selected_characters.clone();
                    }
                }
                2 => {
                    for (object, mut visibility) in &mut world_objects {
                        if object.layer == SceneLayer::Buildings {
                            *visibility = Visibility::Inherited;
                        }
                    }
                }
                3 => {
                    for (object, mut visibility) in &mut world_objects {
                        if object.layer == SceneLayer::Vegetation {
                            *visibility = Visibility::Inherited;
                        }
                    }
                }
                4 => {
                    for (entity, object) in &subspace_objects {
                        if object.layer == SceneLayer::Characters {
                            commands.entity(entity).despawn();
                        }
                    }
                    if let Some(backup) = state.backup.as_ref() {
                        *characters = backup.characters.clone();
                    }
                    for (object, mut visibility) in &mut world_objects {
                        if object.layer == SceneLayer::Characters {
                            *visibility = Visibility::Inherited;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    load.stage += 1;
    if load.stage >= SceneLayer::ALL.len() {
        let entering = load.entering;
        state.inside = entering;
        if !entering {
            state.backup = None;
        }
    } else {
        state.loading = Some(load);
    }
}

#[allow(clippy::too_many_arguments)]
fn save_active_scene(
    state: &SubspaceState,
    storage: &SceneStorage,
    world: &LudifexWorld,
    seed: DevSeed,
    anchor: Vec3,
    player_transform: Transform,
    player: &LudifexPlayer,
    buildings: &BuildingRegistry,
    markers: &MarkerRegistry,
    build_state: &build::BuildState,
) -> Result<(), String> {
    let scene = if state.inside || state.loading.as_ref().is_some_and(|load| load.entering) {
        SceneId::Arena
    } else {
        SceneId::World
    };
    let building_list: &[BuildingPlacement] = if scene == SceneId::World {
        &buildings.buildings
    } else {
        &[]
    };
    let marker_list: &[MapMarker] = if scene == SceneId::World {
        &markers.markers
    } else {
        &[]
    };
    let history_list: &[[f32; 3]] = if scene == SceneId::World {
        &markers.teleport_history
    } else {
        &[]
    };
    let staged_plans: Vec<StagedBuildingInputs> = if scene == SceneId::World {
        build_state.staged_plans()
    } else {
        Vec::new()
    };
    let snapshot = capture_scene_snapshot(
        &world.0,
        player_transform,
        player,
        anchor,
        seed.0,
        building_list,
        marker_list,
        history_list,
        &staged_plans,
    );
    storage.save(scene, &snapshot).map(|_| ())
}

/// Saves the active scene snapshot when the app exits. The main world and the
/// arena live in separate files; a subspace exit also saves before restoring.
#[allow(clippy::too_many_arguments)]
fn save_scene_on_exit(
    mut exits: MessageReader<AppExit>,
    state: Res<SubspaceState>,
    storage: Res<SceneStorage>,
    world: Res<LudifexWorld>,
    seed: Res<DevSeed>,
    anchor: Res<ProtagonistAnchor>,
    buildings: Res<BuildingRegistry>,
    markers: Res<MarkerRegistry>,
    build_state: Res<build::BuildState>,
    players: Query<(&Transform, &LudifexPlayer)>,
) {
    if exits.read().next().is_none() {
        return;
    }
    let Some((player_transform, player)) = players.iter().next() else {
        return;
    };
    if let Err(error) = save_active_scene(
        &state,
        &storage,
        &world,
        *seed,
        anchor.0,
        *player_transform,
        player,
        &buildings,
        &markers,
        &build_state,
    ) {
        eprintln!("scene save failed: {error}");
    }
}

/// Periodically persists the active scene, so closing the window without a
/// graceful exit (or a crash) still leaves the scene available next launch.
#[allow(clippy::too_many_arguments)]
fn autosave_scene(
    time: Res<Time>,
    mut last_save: Local<f32>,
    state: Res<SubspaceState>,
    storage: Res<SceneStorage>,
    world: Res<LudifexWorld>,
    seed: Res<DevSeed>,
    anchor: Res<ProtagonistAnchor>,
    buildings: Res<BuildingRegistry>,
    markers: Res<MarkerRegistry>,
    build_state: Res<build::BuildState>,
    players: Query<(&Transform, &LudifexPlayer)>,
) {
    if time.elapsed_secs() - *last_save < 2.0 {
        return;
    }
    *last_save = time.elapsed_secs();
    let Some((player_transform, player)) = players.iter().next() else {
        return;
    };
    if let Err(error) = save_active_scene(
        &state,
        &storage,
        &world,
        *seed,
        anchor.0,
        *player_transform,
        player,
        &buildings,
        &markers,
        &build_state,
    ) {
        eprintln!("scene save failed: {error}");
    }
}

#[derive(Clone, Copy)]
struct StreamRadii {
    load: f32,
    keep: f32,
    cell: f32,
}

impl Default for StreamRadii {
    fn default() -> Self {
        Self {
            load: 64.0,
            keep: 80.0,
            cell: 16.0,
        }
    }
}

/// Per-layer streaming radii for the scene content streamer. This is the
/// generic loading pattern: every layer has a load/keep radius and a chunk
/// cell, and layers are processed in order without any loading animation.
#[derive(Resource, Clone, Copy, Default)]
struct WorldStreaming {
    buildings: StreamRadii,
    vegetation: StreamRadii,
    characters: StreamRadii,
}

type StreamChunk = (i32, i32);
const STATIC_VEGETATION_INDEX_BASE: usize = 4_000_000_000;

/// One vegetation chunk being generated progressively across frames; each
/// frame drains instances until the adaptive time budget is exhausted.
#[derive(Default)]
struct PendingVegetationChunk {
    instances: Vec<(usize, VegetationInstance)>,
    cursor: usize,
    tree_indices: Vec<usize>,
    boards: Vec<ludifex_bevy::CanopyBoard>,
    grass_platforms: Vec<CanopyPlatform>,
    lods: Vec<(usize, u8, [f32; 2])>,
}

/// Live chunks spawned by the content streamer. Trees keep their stable
/// vegetation index inside `TreeCollisions`; cut trees stay cut across
/// unload/reload.
#[derive(Resource, Default)]
struct WorldStreamState {
    building_chunks: std::collections::BTreeMap<StreamChunk, Vec<CollisionBox>>,
    building_revision: u64,
    pending_building_parts: std::collections::VecDeque<PendingBuildingPart>,
    vegetation_chunks: std::collections::BTreeMap<StreamChunk, Vec<usize>>,
    pending_vegetation: std::collections::BTreeMap<StreamChunk, PendingVegetationChunk>,
    vegetation_lods: std::collections::BTreeMap<StreamChunk, Vec<(usize, u8, [f32; 2])>>,
    character_chunks: std::collections::BTreeMap<StreamChunk, Vec<CollisionCylinder>>,
    canopy_boards: std::collections::BTreeMap<StreamChunk, Vec<ludifex_bevy::CanopyBoard>>,
    grass_platforms: std::collections::BTreeMap<StreamChunk, Vec<CanopyPlatform>>,
    cut_trees: std::collections::HashSet<usize>,
}

#[derive(Resource)]
struct WorldStreamSpec {
    vegetation: Vec<VegetationInstance>,
    characters: Vec<CharacterSpawn>,
    center_x: f32,
    center_z: f32,
    seed: u64,
    directional_share: f32,
    clearing_radius: f32,
    clearing_center: [f32; 2],
    low_grove_center: [f32; 2],
    hero_light_scene: Handle<WorldAsset>,
    hero_1k_scene: Handle<WorldAsset>,
    face_budget: Option<usize>,
    base_cylinders: Vec<CollisionCylinder>,
    base_canopy_boards: Vec<ludifex_bevy::CanopyBoard>,
    bark_mat: Handle<StandardMaterial>,
    faded_bark: Handle<StandardMaterial>,
    bark_light_mat: Handle<StandardMaterial>,
    faded_bark_light: Handle<StandardMaterial>,
    unit_trunk_mesh: Handle<BevyMesh>,
}

#[derive(Component, Clone, Copy)]
struct StreamedEntity {
    layer: SceneLayer,
    chunk: StreamChunk,
}

fn chunk_key(x: f32, z: f32, cell: f32) -> StreamChunk {
    ((x / cell).floor() as i32, (z / cell).floor() as i32)
}

fn chunk_distance_sq(chunk: StreamChunk, cell: f32, pos: Vec2) -> f32 {
    let cx = (chunk.0 as f32 + 0.5) * cell;
    let cz = (chunk.1 as f32 + 0.5) * cell;
    let dx = cx - pos.x;
    let dz = cz - pos.y;
    dx * dx + dz * dz
}

fn is_tree_kind(kind: VegetationKind) -> bool {
    matches!(
        kind,
        VegetationKind::Willow | VegetationKind::Broadleaf | VegetationKind::Conifer
    )
}

fn character_cylinder(spawn: &CharacterSpawn) -> CollisionCylinder {
    let (radius, height) = match spawn.model {
        CharacterModel::Deer => (0.55f32, 1.15f32),
        CharacterModel::Stag | CharacterModel::StagLight => (0.65, 2.0),
        CharacterModel::LowPolyAnimal => (0.45, 1.2),
        _ => (0.34, 1.75),
    };
    CollisionCylinder {
        center: [spawn.position[0], spawn.position[2]],
        radius,
        bottom: spawn.position[1],
        top: spawn.position[1] + height,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_streamed_vegetation(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    spec: &WorldStreamSpec,
    canopy_materials: &canopy::CanopyMaterials,
    season: canopy::CanopySeason,
    weather: canopy::Weather,
    instance: &VegetationInstance,
    layout: canopy::CanopyLayout,
    tree_index: Option<usize>,
    chunk: StreamChunk,
) {
    let origin = Vec3::new(
        instance.position[0],
        instance.position[1] + 0.02,
        instance.position[2],
    );
    let marker = (
        WorldSceneObject {
            layer: SceneLayer::Vegetation,
        },
        StreamedEntity {
            layer: SceneLayer::Vegetation,
            chunk,
        },
    );
    if let Some(tree_index) = tree_index {
        let base_radius = match instance.kind {
            VegetationKind::Willow => 0.115f32,
            VegetationKind::Broadleaf => 0.13,
            VegetationKind::Conifer => 0.10,
            _ => 0.12,
        };
        let trunk_width = (base_radius * 2.0 * instance.scale).max(0.16);
        let trunk_top = layout.trunk_top;
        let trunk_dx = origin.x - spec.center_x;
        let trunk_dz = origin.z - spec.center_z;
        let stripe_detailed = instance.defense == TreeDefense::Directional
            && trunk_dx * trunk_dx + trunk_dz * trunk_dz
                <= DETAILED_CANOPY_RADIUS * DETAILED_CANOPY_RADIUS;
        let trunk_transform = Transform::from_xyz(origin.x, origin.y, origin.z)
            .with_scale(Vec3::new(trunk_width, trunk_top, trunk_width));
        let outline_x = (trunk_width + 2.0 * canopy::OUTLINE_MARGIN) / trunk_width;
        let outline_y = (trunk_top + canopy::OUTLINE_MARGIN) / trunk_top;
        if stripe_detailed {
            let root = commands
                .spawn((
                    marker,
                    trunk_transform,
                    tree_lifecycle::TreeTrunkRoot { index: tree_index },
                ))
                .id();
            commands.entity(root).with_children(|parent| {
                parent.spawn((
                    Mesh3d(spec.unit_trunk_mesh.clone()),
                    MeshMaterial3d(canopy_materials.outline.clone()),
                    Transform::from_scale(Vec3::new(outline_x, outline_y, outline_x)),
                    occlusion::TrunkOccluder {
                        center: Vec3::new(0.0, 0.5, 0.0),
                        half: Vec3::splat(0.5),
                        normal: canopy_materials.outline.clone(),
                        faded: canopy_materials.faded_outline.clone(),
                    },
                ));
                let band_height = 0.30f32;
                let band_count = (trunk_top / band_height).ceil().max(1.0) as usize;
                for band in 0..band_count {
                    let y0 = band as f32 * band_height;
                    let height = (trunk_top - y0).min(band_height);
                    if height <= 0.0 {
                        continue;
                    }
                    let (normal, faded) = if band % 2 == 0 {
                        (spec.bark_mat.clone(), spec.faded_bark.clone())
                    } else {
                        (spec.bark_light_mat.clone(), spec.faded_bark_light.clone())
                    };
                    parent.spawn((
                        Mesh3d(spec.unit_trunk_mesh.clone()),
                        MeshMaterial3d(normal.clone()),
                        Transform::from_xyz(0.0, y0 / trunk_top, 0.0).with_scale(Vec3::new(
                            1.0,
                            height / trunk_top,
                            1.0,
                        )),
                        occlusion::TrunkOccluder {
                            center: Vec3::new(0.0, 0.5, 0.0),
                            half: Vec3::splat(0.5),
                            normal,
                            faded,
                        },
                    ));
                }
            });
        } else {
            let root = commands
                .spawn((
                    marker,
                    Mesh3d(spec.unit_trunk_mesh.clone()),
                    MeshMaterial3d(spec.bark_mat.clone()),
                    trunk_transform,
                    occlusion::TrunkOccluder {
                        center: Vec3::new(0.0, 0.5, 0.0),
                        half: Vec3::splat(0.5),
                        normal: spec.bark_mat.clone(),
                        faded: spec.faded_bark.clone(),
                    },
                    tree_lifecycle::TreeTrunkRoot { index: tree_index },
                ))
                .id();
            commands.entity(root).with_children(|parent| {
                parent.spawn((
                    Mesh3d(spec.unit_trunk_mesh.clone()),
                    MeshMaterial3d(canopy_materials.outline.clone()),
                    Transform::from_scale(Vec3::new(outline_x, outline_y, outline_x)),
                    occlusion::TrunkOccluder {
                        center: Vec3::new(0.0, 0.5, 0.0),
                        half: Vec3::splat(0.5),
                        normal: canopy_materials.outline.clone(),
                        faded: canopy_materials.faded_outline.clone(),
                    },
                ));
            });
        }
    }
    let canopy_root = canopy::spawn_canopy(
        commands,
        meshes,
        canopy_materials,
        layout,
        origin,
        season,
        weather,
    );
    commands.entity(canopy_root).insert(marker);
    if let Some(tree_index) = tree_index {
        commands
            .entity(canopy_root)
            .insert(tree_lifecycle::TreeCanopyRoot { index: tree_index });
    }
}

fn spawn_building_part_entity(
    commands: &mut Commands,
    assets: &BuildingAssets,
    placement: &BuildingPlacement,
    part: &BuildingPartSpec,
    layer: SceneLayer,
    chunk: StreamChunk,
) -> Entity {
    let local = Vec3::from_array(part.offset);
    let (sin, cos) = placement.yaw.sin_cos();
    let world_x = placement.position[0] + local.x * cos - local.z * sin;
    let world_z = placement.position[2] + local.x * sin + local.z * cos;
    let world_y = placement.position[1] + local.y;
    let material = match part.kind {
        BuildingPartKind::Foundation => assets.foundation.clone(),
        BuildingPartKind::Wall => assets.wall.clone(),
        BuildingPartKind::Roof => assets.roof.clone(),
    };
    commands
        .spawn((
            Transform::from_xyz(world_x, world_y, world_z)
                .with_rotation(Quat::from_rotation_y(placement.yaw))
                .with_scale(Vec3::from_array(part.size)),
            Visibility::Inherited,
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(material),
            WorldSceneObject { layer },
            StreamedEntity { layer, chunk },
        ))
        .id()
}

#[derive(SystemParam)]
struct WorldStreamResources<'w, 's> {
    spec: Option<Res<'w, WorldStreamSpec>>,
    world: Res<'w, LudifexWorld>,
    state: ResMut<'w, WorldStreamState>,
    streaming: Res<'w, WorldStreaming>,
    subspace: Res<'w, SubspaceState>,
    fog: Res<'w, FogState>,
    buildings: Res<'w, BuildingRegistry>,
    building_assets: Res<'w, BuildingAssets>,
    tree_collisions: ResMut<'w, tree_lifecycle::TreeCollisions>,
    obstacles: ResMut<'w, LudifexObstacles>,
    canopy_materials: Res<'w, canopy::CanopyMaterials>,
    season: Res<'w, canopy::CanopySeason>,
    weather: Res<'w, canopy::Weather>,
    asset_server: Res<'w, AssetServer>,
    meshes: ResMut<'w, Assets<BevyMesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    _marker: std::marker::PhantomData<&'s ()>,
}

/// Generic world content streaming: vegetation chunks load first, character
/// chunks load after them in the same pass; both unload past `keep_radius`.
/// No loading overlay or animation is involved.
#[allow(clippy::too_many_arguments)]
fn stream_world_content(
    mut commands: Commands,
    mut ctx: WorldStreamResources,
    time: Res<Time>,
    players: Query<&Transform, With<LudifexPlayer>>,
    entities: Query<(Entity, &StreamedEntity)>,
    terrain: Query<&StreamedTerrainChunk>,
    teleport: Option<Res<TeleportState>>,
) {
    let Some(spec) = ctx.spec.as_deref() else {
        return;
    };
    if ctx.subspace.inside || ctx.subspace.loading.is_some() {
        return;
    }
    let Some(player) = players.iter().next() else {
        return;
    };
    let pos = Vec2::new(player.translation.x, player.translation.z);
    // While a teleport loads/collapses, content layers stream around the
    // destination (the frozen protagonist transform is still at the source);
    // unloading keeps using the player position.
    let focus_pos = teleport
        .as_deref()
        .and_then(|teleport| match teleport.phase {
            Some(TeleportPhase::Loading | TeleportPhase::Collapse) => teleport.target,
            _ => None,
        })
        .map_or(pos, |target| Vec2::new(target.x, target.z));
    let frame_budget_ms = (time.delta_secs() * 1000.0 * 0.2).clamp(0.5, 4.0);
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs_f32(frame_budget_ms / 1000.0);
    let mut tree_changed = false;
    let mut cylinders_changed = false;
    let mut boards_changed = false;
    let mut grass_changed = false;
    let mut building_changed = false;

    // 0. Buildings: rebuild on registry change, unload past keep radius.
    if ctx.state.building_revision != ctx.buildings.revision {
        for (entity, streamed) in &entities {
            if streamed.layer == SceneLayer::Buildings {
                commands.entity(entity).despawn();
            }
        }
        ctx.state.building_chunks.clear();
        ctx.state.pending_building_parts.clear();
        ctx.state.building_revision = ctx.buildings.revision;
        building_changed = true;
    }
    let building_keys: Vec<StreamChunk> = ctx.state.building_chunks.keys().copied().collect();
    let bld = ctx.streaming.buildings;
    let bld_keep_sq = bld.keep * bld.keep;
    for key in building_keys {
        if chunk_distance_sq(key, bld.cell, pos) <= bld_keep_sq
            || ctx.fog.revealed.contains_key(&key)
        {
            continue;
        }
        for (entity, streamed) in &entities {
            if streamed.layer == SceneLayer::Buildings && streamed.chunk == key {
                commands.entity(entity).despawn();
            }
        }
        ctx.state
            .pending_building_parts
            .retain(|part| part.chunk != key);
        if ctx.state.building_chunks.remove(&key).is_some() {
            building_changed = true;
        }
    }

    // 1. Unload vegetation chunks outside the keep radius.
    let vegetation_keys: Vec<StreamChunk> = ctx.state.vegetation_chunks.keys().copied().collect();
    let veg_keep_sq = ctx.streaming.vegetation.keep * ctx.streaming.vegetation.keep;
    for key in vegetation_keys {
        if chunk_distance_sq(key, ctx.streaming.vegetation.cell, pos) <= veg_keep_sq
            || ctx.fog.revealed.contains_key(&key)
        {
            continue;
        }
        for (entity, streamed) in &entities {
            if streamed.layer == SceneLayer::Vegetation && streamed.chunk == key {
                commands.entity(entity).despawn();
            }
        }
        if let Some(tree_indices) = ctx.state.vegetation_chunks.remove(&key) {
            for tree_index in tree_indices {
                if let Some(entry) = ctx.tree_collisions.entries.get_mut(&tree_index) {
                    if entry.alive {
                        entry.alive = false;
                    } else {
                        ctx.state.cut_trees.insert(tree_index);
                    }
                    entry.boxes.clear();
                    entry.platforms.clear();
                }
            }
            tree_changed = true;
        }
        if let Some(pending) = ctx.state.pending_vegetation.remove(&key) {
            for tree_index in pending.tree_indices {
                if let Some(entry) = ctx.tree_collisions.entries.get_mut(&tree_index) {
                    if entry.alive {
                        entry.alive = false;
                    } else {
                        ctx.state.cut_trees.insert(tree_index);
                    }
                    entry.boxes.clear();
                    entry.platforms.clear();
                }
            }
            tree_changed = true;
        }
        if ctx.state.canopy_boards.remove(&key).is_some() {
            boards_changed = true;
        }
        if ctx.state.grass_platforms.remove(&key).is_some() {
            grass_changed = true;
        }
    }
    // Refresh canopy LOD when the player moves closer/farther: rebuild the
    // vegetation chunk whose stored trees need a different LOD tier.
    let lod_keys: Vec<StreamChunk> = ctx.state.vegetation_lods.keys().copied().collect();
    for key in lod_keys {
        let Some(lods) = ctx.state.vegetation_lods.get(&key).cloned() else {
            continue;
        };
        let mut rebuild = false;
        for (_, current, position) in &lods {
            let dx = position[0] - pos.x;
            let dz = position[1] - pos.y;
            if canopy_lod_tier(dx * dx + dz * dz, Some(*current)) != *current {
                rebuild = true;
                break;
            }
        }
        if !rebuild {
            continue;
        }
        for (entity, streamed) in &entities {
            if streamed.layer == SceneLayer::Vegetation && streamed.chunk == key {
                commands.entity(entity).despawn();
            }
        }
        if let Some(tree_indices) = ctx.state.vegetation_chunks.remove(&key) {
            for tree_index in tree_indices {
                if let Some(entry) = ctx.tree_collisions.entries.get_mut(&tree_index) {
                    if entry.alive {
                        entry.alive = false;
                    } else {
                        ctx.state.cut_trees.insert(tree_index);
                    }
                    entry.boxes.clear();
                    entry.platforms.clear();
                }
            }
            tree_changed = true;
        }
        if let Some(pending) = ctx.state.pending_vegetation.remove(&key) {
            for tree_index in pending.tree_indices {
                if let Some(entry) = ctx.tree_collisions.entries.get_mut(&tree_index) {
                    if entry.alive {
                        entry.alive = false;
                    } else {
                        ctx.state.cut_trees.insert(tree_index);
                    }
                    entry.boxes.clear();
                    entry.platforms.clear();
                }
            }
            tree_changed = true;
        }
        if ctx.state.canopy_boards.remove(&key).is_some() {
            boards_changed = true;
        }
        if ctx.state.grass_platforms.remove(&key).is_some() {
            grass_changed = true;
        }
        ctx.state.vegetation_lods.remove(&key);
    }

    // 2. Unload character chunks outside the keep radius.
    let character_keys: Vec<StreamChunk> = ctx.state.character_chunks.keys().copied().collect();
    let char_keep_sq = ctx.streaming.characters.keep * ctx.streaming.characters.keep;
    for key in character_keys {
        if chunk_distance_sq(key, ctx.streaming.characters.cell, pos) <= char_keep_sq
            || ctx.fog.revealed.contains_key(&key)
        {
            continue;
        }
        for (entity, streamed) in &entities {
            if streamed.layer == SceneLayer::Characters && streamed.chunk == key {
                commands.entity(entity).despawn();
            }
        }
        ctx.state.character_chunks.remove(&key);
        cylinders_changed = true;
    }

    // Loading is layered per chunk: terrain must exist for a chunk before its
    // buildings, vegetation and characters load; buildings finish bottom-up
    // before vegetation starts; characters load only after the chunk's
    // vegetation pass. Chunks advance asynchronously as terrain arrives, so
    // walking never stalls the content layers behind a global terrain gate.
    let terrain_loaded: std::collections::BTreeSet<StreamChunk> = terrain
        .iter()
        .map(|streamed| chunk_coords(streamed.chunk))
        .collect();

    let b = ctx.streaming.buildings;
    let load_sq = b.load * b.load;
    let candidate_buildings: Vec<BuildingPlacement> = ctx
        .buildings
        .buildings
        .iter()
        .filter(|building| {
            let key = chunk_key(building.position[0], building.position[2], b.cell);
            chunk_distance_sq(key, b.cell, focus_pos) <= load_sq
                || ctx.fog.revealed.contains_key(&key)
        })
        .cloned()
        .collect();
    for building in &candidate_buildings {
        let key = chunk_key(building.position[0], building.position[2], b.cell);
        if !terrain_loaded.contains(&key) || ctx.state.building_chunks.contains_key(&key) {
            continue;
        }
        let mut boxes = Vec::new();
        for placed in candidate_buildings
            .iter()
            .filter(|placed| chunk_key(placed.position[0], placed.position[2], b.cell) == key)
        {
            boxes.extend(building_wall_boxes(placed));
            for part in building_parts(placed) {
                ctx.state
                    .pending_building_parts
                    .push_back(PendingBuildingPart {
                        chunk: key,
                        building: placed.clone(),
                        part,
                    });
            }
        }
        ctx.state.building_chunks.insert(key, boxes);
        building_changed = true;
    }
    // Rebuild bottom-up progressively: at most one part per building per
    // frame and only while the adaptive frame budget allows.
    let mut spawned_buildings = std::collections::HashSet::new();
    let mut deferred = std::collections::VecDeque::new();
    while let Some(pending) = ctx.state.pending_building_parts.pop_front() {
        if std::time::Instant::now() >= deadline {
            deferred.push_back(pending);
            while let Some(rest) = ctx.state.pending_building_parts.pop_front() {
                deferred.push_back(rest);
            }
            break;
        }
        if spawned_buildings.contains(&pending.building.id) {
            deferred.push_back(pending);
            continue;
        }
        spawn_building_part_entity(
            &mut commands,
            &ctx.building_assets,
            &pending.building,
            &pending.part,
            SceneLayer::Buildings,
            pending.chunk,
        );
        spawned_buildings.insert(pending.building.id);
    }
    ctx.state.pending_building_parts.extend(deferred);
    let buildings_settled = ctx.state.pending_building_parts.is_empty();

    if buildings_settled {
        // 3. Load vegetation chunks inside the load radius.
        let veg = ctx.streaming.vegetation;
        let load_sq = veg.load * veg.load;
        let min_x = ((focus_pos.x - veg.load) / veg.cell).floor() as i32;
        let max_x = ((focus_pos.x + veg.load) / veg.cell).floor() as i32;
        let min_z = ((focus_pos.y - veg.load) / veg.cell).floor() as i32;
        let max_z = ((focus_pos.y + veg.load) / veg.cell).floor() as i32;
        let mut vegetation_candidates = std::collections::BTreeSet::new();
        for cx in min_x..=max_x {
            for cz in min_z..=max_z {
                let key = (cx, cz);
                if chunk_distance_sq(key, veg.cell, focus_pos) <= load_sq {
                    vegetation_candidates.insert(key);
                }
            }
        }
        for key in ctx.fog.revealed.keys() {
            vegetation_candidates.insert(*key);
        }
        for &key in &vegetation_candidates {
            if !terrain_loaded.contains(&key)
                || ctx.state.vegetation_chunks.contains_key(&key)
                || ctx.state.pending_vegetation.contains_key(&key)
            {
                continue;
            }
            let mut chunk_instances: Vec<(usize, VegetationInstance)> = Vec::new();
            if let Some(map) = ctx.world.0.heightmap() {
                for (index, instance) in map.scatter_vegetation_in_chunk(
                    chunk_from_coords(key.0, key.1),
                    spec.directional_share,
                ) {
                    let dx = instance.position[0] - spec.clearing_center[0];
                    let dz = instance.position[2] - spec.clearing_center[1];
                    if dx * dx + dz * dz <= spec.clearing_radius * spec.clearing_radius {
                        continue;
                    }
                    chunk_instances.push((index, instance));
                }
            }
            for (offset, instance) in spec.vegetation.iter().enumerate() {
                if chunk_key(instance.position[0], instance.position[2], veg.cell) == key {
                    chunk_instances.push((STATIC_VEGETATION_INDEX_BASE + offset, *instance));
                }
            }
            ctx.state.pending_vegetation.insert(
                key,
                PendingVegetationChunk {
                    instances: chunk_instances,
                    ..Default::default()
                },
            );
        }
        let pending_keys: Vec<StreamChunk> = ctx.state.pending_vegetation.keys().copied().collect();
        'chunks: for key in pending_keys {
            loop {
                if std::time::Instant::now() >= deadline {
                    break 'chunks;
                }
                let next = {
                    let Some(pending) = ctx.state.pending_vegetation.get_mut(&key) else {
                        break;
                    };
                    if pending.cursor >= pending.instances.len() {
                        None
                    } else {
                        let item = pending.instances[pending.cursor];
                        pending.cursor += 1;
                        Some(item)
                    }
                };
                let Some((index, instance)) = next else {
                    if let Some(pending) = ctx.state.pending_vegetation.remove(&key) {
                        if !pending.boards.is_empty() {
                            ctx.state.canopy_boards.insert(key, pending.boards);
                            boards_changed = true;
                        }
                        if !pending.grass_platforms.is_empty() {
                            ctx.state
                                .grass_platforms
                                .insert(key, pending.grass_platforms);
                            grass_changed = true;
                        } else {
                            ctx.state.grass_platforms.insert(key, Vec::new());
                        }
                        ctx.state
                            .vegetation_chunks
                            .insert(key, pending.tree_indices);
                        ctx.state.vegetation_lods.insert(key, pending.lods);
                    }
                    break;
                };
                let is_tree = is_tree_kind(instance.kind);
                if is_tree && ctx.state.cut_trees.contains(&index) {
                    continue;
                }
                let mut grass_platform: Option<CanopyPlatform> = None;
                if matches!(
                    instance.kind,
                    VegetationKind::GrassTuft | VegetationKind::TallGrass
                ) {
                    let cluster_seed =
                        canopy::seed_for(instance.position, spec.seed ^ 0x6772_6173_7300);
                    let cluster = if instance.kind == VegetationKind::TallGrass {
                        grass::GrassCluster::generate_tall(cluster_seed)
                    } else {
                        grass::GrassCluster::generate(cluster_seed)
                    };
                    let origin_y = instance.position[1] + 0.02;
                    let [half_x, half_z] = cluster.top_half_extents();
                    grass_platform = Some(CanopyPlatform {
                        center: [instance.position[0], instance.position[2]],
                        half: [half_x * instance.scale, half_z * instance.scale],
                        top: origin_y + cluster.max_height() * instance.scale,
                        thickness: 0.04,
                    });
                }
                let dx = instance.position[0] - focus_pos.x;
                let dz = instance.position[2] - focus_pos.y;
                let distance_sq = dx * dx + dz * dz;
                let lod_tier = canopy_lod_tier(distance_sq, None);
                let lod = match lod_tier {
                    0 => canopy::CanopyLod::Detailed,
                    1 => canopy::CanopyLod::Simple,
                    _ => canopy::CanopyLod::Distant,
                };
                let tree_seed = canopy::seed_for(instance.position, spec.seed);
                let gx = instance.position[0] - spec.low_grove_center[0];
                let gz = instance.position[2] - spec.low_grove_center[1];
                let low_to_ground = instance.kind == VegetationKind::Broadleaf
                    && gx * gx + gz * gz <= LOW_GROVE_RADIUS * LOW_GROVE_RADIUS;
                let layout = match lod {
                    canopy::CanopyLod::Detailed => canopy::generate_layout_profiled_mode(
                        tree_seed,
                        instance.kind,
                        instance.scale,
                        low_to_ground,
                        instance.defense,
                    ),
                    canopy::CanopyLod::Simple => canopy::generate_simple_layout_profiled_mode(
                        tree_seed,
                        instance.kind,
                        instance.scale,
                        low_to_ground,
                        instance.defense,
                    ),
                    canopy::CanopyLod::Distant => canopy::generate_lod_layout_profiled_mode(
                        tree_seed,
                        instance.kind,
                        instance.scale,
                        canopy::CanopyLod::Distant,
                        low_to_ground,
                        instance.defense,
                    ),
                };
                let origin = Vec3::new(
                    instance.position[0],
                    instance.position[1] + 0.02,
                    instance.position[2],
                );
                let tree_index = is_tree.then_some(index);
                if let Some(tree_index) = tree_index {
                    let base_radius = match instance.kind {
                        VegetationKind::Willow => 0.115f32,
                        VegetationKind::Broadleaf => 0.13,
                        VegetationKind::Conifer => 0.10,
                        _ => 0.12,
                    };
                    let mut chunk_boards = Vec::new();
                    let platforms = if lod == canopy::CanopyLod::Detailed {
                        chunk_boards = layout.boards(origin);
                        layout.platforms(origin)
                    } else {
                        Vec::new()
                    };
                    let solid_blocks = if lod == canopy::CanopyLod::Detailed {
                        layout.solid_boxes(origin)
                    } else {
                        Vec::new()
                    };
                    let trunk_top = layout.trunk_top;
                    let trunk_width = (base_radius * 2.0 * instance.scale).max(0.16);
                    let trunk_box = CollisionBox {
                        center: [instance.position[0], instance.position[2]],
                        half: [trunk_width * 0.5, trunk_width * 0.5],
                        rotation: 0.0,
                        bottom: instance.position[1],
                        top: origin.y + trunk_top,
                    };
                    ctx.tree_collisions.entries.insert(
                        tree_index,
                        tree_lifecycle::TreeCollisionEntry {
                            trunk: trunk_box,
                            boxes: solid_blocks,
                            platforms,
                            alive: true,
                        },
                    );
                    tree_changed = true;
                    if let Some(pending) = ctx.state.pending_vegetation.get_mut(&key) {
                        pending.boards.extend(chunk_boards);
                        pending.lods.push((
                            tree_index,
                            lod_tier,
                            [instance.position[0], instance.position[2]],
                        ));
                        pending.tree_indices.push(tree_index);
                    }
                }
                if let (Some(platform), Some(pending)) =
                    (grass_platform, ctx.state.pending_vegetation.get_mut(&key))
                {
                    pending.grass_platforms.push(platform);
                }
                spawn_streamed_vegetation(
                    &mut commands,
                    &mut ctx.meshes,
                    spec,
                    &ctx.canopy_materials,
                    *ctx.season,
                    *ctx.weather,
                    &instance,
                    layout,
                    tree_index,
                    key,
                );
            }
        }
    }

    // 4. Load character chunks last, per chunk after terrain and vegetation.
    {
        let chars = ctx.streaming.characters;
        let char_load_sq = chars.load * chars.load;
        let c_min_x = ((focus_pos.x - chars.load) / chars.cell).floor() as i32;
        let c_max_x = ((focus_pos.x + chars.load) / chars.cell).floor() as i32;
        let c_min_z = ((focus_pos.y - chars.load) / chars.cell).floor() as i32;
        let c_max_z = ((focus_pos.y + chars.load) / chars.cell).floor() as i32;
        let mut character_candidates = std::collections::BTreeSet::new();
        for cx in c_min_x..=c_max_x {
            for cz in c_min_z..=c_max_z {
                let key = (cx, cz);
                if chunk_distance_sq(key, chars.cell, focus_pos) <= char_load_sq {
                    character_candidates.insert(key);
                }
            }
        }
        for key in ctx.fog.revealed.keys() {
            character_candidates.insert(*key);
        }
        for &key in &character_candidates {
            if !terrain_loaded.contains(&key)
                || !ctx.state.vegetation_chunks.contains_key(&key)
                || ctx.state.character_chunks.contains_key(&key)
            {
                continue;
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            {
                let mut chunk_spawns: Vec<CharacterSpawn> = spec
                    .characters
                    .iter()
                    .filter(|spawn| {
                        chunk_key(spawn.position[0], spawn.position[2], chars.cell) == key
                    })
                    .cloned()
                    .collect();
                for spawn in &mut chunk_spawns {
                    if spawn.scene.is_none()
                        && let Some(path) = &spawn.asset_path
                    {
                        spawn.scene = Some(
                            ctx.asset_server
                                .load(GltfAssetLabel::Scene(0).from_asset(path.clone())),
                        );
                    }
                }
                if !chunk_spawns.is_empty() {
                    let spawned = spawn_characters(
                        &mut commands,
                        &mut ctx.meshes,
                        &mut ctx.materials,
                        spec.hero_light_scene.clone(),
                        spec.hero_1k_scene.clone(),
                        &chunk_spawns,
                        spec.face_budget,
                    );
                    for entity in spawned {
                        commands.entity(entity).insert((
                            WorldSceneObject {
                                layer: SceneLayer::Characters,
                            },
                            StreamedEntity {
                                layer: SceneLayer::Characters,
                                chunk: key,
                            },
                        ));
                    }
                }
                let cylinders: Vec<CollisionCylinder> =
                    chunk_spawns.iter().map(character_cylinder).collect();
                if !cylinders.is_empty() {
                    ctx.state.character_chunks.insert(key, cylinders);
                    cylinders_changed = true;
                } else {
                    ctx.state.character_chunks.insert(key, Vec::new());
                }
            }
        }
    }

    if building_changed {
        ctx.obstacles.building_boxes = ctx
            .state
            .building_chunks
            .values()
            .flat_map(|boxes| boxes.iter().copied())
            .collect();
    }
    if tree_changed {
        ctx.tree_collisions.apply(&mut ctx.obstacles);
    }
    if grass_changed {
        ctx.obstacles.grass_platforms = ctx
            .state
            .grass_platforms
            .values()
            .flat_map(|platforms| platforms.iter().copied())
            .collect();
    }
    if boards_changed {
        ctx.obstacles.canopy_boards = spec.base_canopy_boards.clone();
        for boards in ctx.state.canopy_boards.values() {
            ctx.obstacles.canopy_boards.extend(boards.iter().copied());
        }
    }
    if cylinders_changed {
        ctx.obstacles.cylinders = spec.base_cylinders.clone();
        for cylinders in ctx.state.character_chunks.values() {
            ctx.obstacles.cylinders.extend(cylinders.iter().copied());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludifex_bevy::{LudifexCamera, LudifexCharacters};
    use ludifex_world::World as TerrainWorld;

    #[test]
    fn scene_store_keeps_world_and_arena_separate() {
        use std::fs;
        let dir =
            std::env::temp_dir().join(format!("ludifex-scene-store-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let storage = SceneStorage { root: dir.clone() };
        let mut map = HeightMap::hex(7);
        map.sculpted = true;
        let building = BuildingPlacement {
            id: 4,
            name: String::new(),
            position: [14.0, 6.0, 30.0],
            yaw: 0.25,
            width: 8.0,
            depth: 6.0,
            height: 4.2,
            stages: StagedBuildingInputs::default(),
        };
        let world_snapshot = SceneSnapshot {
            version: 1,
            world_seed: 7,
            heightmap: Some(map.clone()),
            player_position: [12.0, 8.0, 34.0],
            player_yaw: 0.5,
            player_pitch: -0.2,
            player_speed: 4.0,
            anchor: [12.0, 7.0, 34.0],
            buildings: vec![building.clone()],
            markers: vec![MapMarker {
                id: 2,
                name: "camp".to_string(),
                position: [3.0, 4.0, 5.0],
            }],
            staged_plans: Vec::new(),
            teleport_history: vec![[3.0, 4.0, 5.0]],
        };
        storage.save(SceneId::World, &world_snapshot).unwrap();
        assert!(storage.load(SceneId::Arena).unwrap().is_none());
        let loaded = storage.load(SceneId::World).unwrap().unwrap();
        assert_eq!(loaded.world_seed, 7);
        assert_eq!(loaded.player_position, [12.0, 8.0, 34.0]);
        assert_eq!(loaded.heightmap.unwrap().heights, map.heights);
        assert_eq!(loaded.buildings, vec![building]);
        assert_eq!(loaded.markers.len(), 1);
        assert_eq!(loaded.markers[0].name, "camp");
        let arena_snapshot = SceneSnapshot {
            heightmap: None,
            player_position: [32.0, 1.7, 32.0],
            buildings: Vec::new(),
            markers: Vec::new(),
            staged_plans: Vec::new(),
            teleport_history: Vec::new(),
            ..world_snapshot
        };
        storage.save(SceneId::Arena, &arena_snapshot).unwrap();
        assert_eq!(
            storage
                .load(SceneId::Arena)
                .unwrap()
                .unwrap()
                .player_position,
            [32.0, 1.7, 32.0]
        );
        assert_eq!(
            storage
                .load(SceneId::World)
                .unwrap()
                .unwrap()
                .player_position,
            [12.0, 8.0, 34.0]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flatten_clearing_moves_river_water_out_around_the_clearing() {
        let mut map = HeightMap::dev(7);
        let center = [map.extent() * 0.5, map.extent() * 0.5];
        let radius = 18.0f32;
        let cells = map.cells;
        let cell_size = map.cell_size;
        let distance = |index: usize| {
            let i = index % cells;
            let j = index / cells;
            let x = (i as f32 + 0.5) * cell_size - center[0];
            let z = (j as f32 + 0.5) * cell_size - center[1];
            (x * x + z * z).sqrt()
        };
        let before = map
            .river
            .iter()
            .enumerate()
            .filter(|(index, level)| level.is_finite() && distance(*index) <= radius)
            .count();
        assert!(before > 0, "fixture must have river cells in the clearing");
        flatten_clearing(&mut map, center, radius);
        let mut ring = 0usize;
        for (index, level) in map.river.iter().enumerate() {
            let dist = distance(index);
            assert!(
                !level.is_finite() || dist > radius,
                "river cell {index} inside the clearing would float a water quad"
            );
            if level.is_finite() && (dist - (radius + cell_size)).abs() <= cell_size * 0.5 {
                ring += 1;
            }
        }
        assert!(
            ring >= 8,
            "river water should be rerouted around the clearing; ring cells: {ring}"
        );
        assert!(
            map.river.iter().any(|level| level.is_finite()),
            "water outside the clearing must stay"
        );
    }

    #[test]
    fn marker_letters_home_history_and_legacy_snapshot() {
        let mut registry = MarkerRegistry::default();
        registry.ensure_home([64.0, 10.0, 64.0]);
        assert_eq!(registry.markers[0].name, "home");
        assert_eq!(registry.markers[0].position, [64.0, 10.0, 64.0]);
        assert_eq!(registry.next_letter_name(), "a");
        let (_, updated) = registry.upsert_marker("a".to_string(), [1.0, 2.5, 3.0]);
        assert!(!updated);
        assert_eq!(registry.next_letter_name(), "b");
        let (_, updated) = registry.upsert_marker("a".to_string(), [4.0, 5.5, 6.0]);
        assert!(updated);
        assert_eq!(registry.markers.len(), 2);
        assert_eq!(registry.markers[1].position, [4.0, 5.5, 6.0]);
        // Teleport history records full target points, newest first, deduped.
        registry.record_teleport([4.0, 5.5, 6.0]);
        registry.record_teleport([7.0, 8.0, 9.0]);
        registry.record_teleport([4.0, 5.5, 6.0]);
        assert_eq!(
            registry.teleport_history,
            vec![[4.0, 5.5, 6.0], [7.0, 8.0, 9.0]]
        );
        // Legacy snapshot without teleport_history still loads, ordered before it.
        #[derive(Serialize)]
        struct LegacySnapshot {
            version: u32,
            world_seed: u64,
            heightmap: Option<HeightMap>,
            player_position: [f32; 3],
            player_yaw: f32,
            player_pitch: f32,
            player_speed: f32,
            anchor: [f32; 3],
            buildings: Vec<BuildingPlacement>,
            markers: Vec<MapMarker>,
            staged_plans: Vec<StagedBuildingInputs>,
        }
        let legacy = LegacySnapshot {
            version: 1,
            world_seed: 9,
            heightmap: None,
            player_position: [1.0, 2.0, 3.0],
            player_yaw: 0.0,
            player_pitch: 0.0,
            player_speed: 3.2,
            anchor: [1.0, 0.0, 3.0],
            buildings: Vec::new(),
            markers: vec![MapMarker {
                id: 1,
                name: "a".to_string(),
                position: [2.0, 3.0, 4.0],
            }],
            staged_plans: Vec::new(),
        };
        let bytes = postcard::to_stdvec(&legacy).unwrap();
        let loaded = decode_scene_snapshot(&bytes).unwrap();
        assert_eq!(loaded.markers[0].position, [2.0, 3.0, 4.0]);
        assert!(loaded.teleport_history.is_empty());
        // New snapshots round-trip history and heights.
        let mut with_history = loaded;
        with_history.teleport_history = vec![[2.0, 3.0, 4.0]];
        let bytes = postcard::to_stdvec(&with_history).unwrap();
        let decoded = decode_scene_snapshot(&bytes).unwrap();
        assert_eq!(decoded.markers[0].position[1], 3.0);
        assert_eq!(decoded.teleport_history, vec![[2.0, 3.0, 4.0]]);
    }

    #[test]
    fn marker_command_queues_mark_and_teleport() {
        let mut registry = MarkerRegistry::default();
        let mut buildings = BuildingRegistry::default();
        let mut console = LudifexConsole::default();
        assert!(handle_marker_command(
            "mark camp",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(registry.pending_mark.as_deref(), Some("camp"));
        registry.pending_mark = None;
        registry.markers.push(MapMarker {
            id: 1,
            name: "camp".to_string(),
            position: [1.0, 2.0, 3.0],
        });
        assert!(handle_marker_command(
            "tp camp",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(registry.pending_teleport.as_deref(), Some("camp"));
        assert!(handle_marker_command(
            "mark list",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert!(handle_marker_command(
            "mark",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(registry.pending_mark.as_deref(), Some("a"));
        assert!(handle_marker_command(
            "mark remove camp",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        registry.markers.retain(|m| m.name != "camp");
        registry.markers.push(MapMarker {
            id: 2,
            name: "home".to_string(),
            position: [4.0, 5.0, 6.0],
        });
        assert!(handle_marker_command(
            "mark remove home",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert!(registry.markers.iter().any(|m| m.name == "home"));
        assert!(handle_marker_command(
            "tp 1",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(registry.pending_teleport.as_deref(), Some("1"));
        assert!(handle_marker_command(
            "array add gate",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(buildings.pending_array.as_deref(), Some("gate"));
        buildings.pending_array = None;
        buildings.buildings.push(BuildingPlacement {
            id: 2,
            name: "gate".to_string(),
            position: [5.0, 1.0, 6.0],
            yaw: 0.0,
            width: 3.0,
            depth: 3.0,
            height: 0.2,
            stages: StagedBuildingInputs {
                kind: "teleport_array".to_string(),
                stage: 3,
                ..default()
            },
        });
        assert!(handle_marker_command(
            "array teleport gate",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(registry.pending_teleport.as_deref(), Some("array:gate"));
        assert!(handle_marker_command(
            "airdrop 12 14",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert_eq!(registry.pending_airdrop, Some([12.0, 14.0]));
        assert!(handle_marker_command(
            "array remove 2",
            &mut registry,
            &mut buildings,
            &mut console
        ));
        assert!(
            !buildings
                .buildings
                .iter()
                .any(|b| b.stages.kind == "teleport_array")
        );
        assert!(!handle_marker_command(
            "building add",
            &mut registry,
            &mut buildings,
            &mut console
        ));
    }

    #[test]
    fn teleport_curtain_blocks_horizontal_attacks_but_not_from_above() {
        let mut state = TeleportState {
            phase: Some(TeleportPhase::Loading),
            source_feet: Vec3::ZERO,
            target: Some(Vec3::ZERO),
            focus_chunks: Vec::new(),
            elapsed: 0.0,
            loading_hold: 0.0,
            loading_elapsed: 0.0,
            airdrop: false,
        };
        let feet = Vec3::ZERO;
        assert!(state.attack_blocked_from(feet, Vec3::new(1.0, 1.0, 0.0)));
        assert!(
            !state.attack_blocked_from(feet, Vec3::new(0.0, TELEPORT_CURTAIN_HEIGHT + 1.0, 0.0))
        );
        state.airdrop = true;
        assert!(!state.attack_blocked_from(feet, Vec3::new(1.0, 1.0, 0.0)));
        state.airdrop = false;
        state.phase = None;
        assert!(!state.attack_blocked_from(feet, Vec3::new(1.0, 1.0, 0.0)));
    }

    #[test]
    fn building_command_and_wall_boxes_work() {
        let map = HeightMap::new_flat(32, 1.0, 0.0);
        let mut registry = BuildingRegistry::from_world_snapshot(None, &map);
        assert!(registry.buildings.is_empty());
        let mut console = LudifexConsole::default();
        assert!(handle_building_command(
            "building add 9 7 4",
            &mut registry,
            &mut console
        ));
        assert_eq!(registry.pending_add, Some([9.0, 7.0, 4.0]));
        let building = BuildingPlacement {
            id: 1,
            name: String::new(),
            position: [10.0, 5.0, 10.0],
            yaw: 0.3,
            width: 9.0,
            depth: 7.0,
            height: 4.0,
            stages: StagedBuildingInputs::default(),
        };
        let stages = StagedBuildingInputs {
            kind: "wall".to_string(),
            stage: 1,
            foundations: Vec::new(),
            curve: vec![CurvePointInput {
                point: [0.0, 0.0],
                handle: [1.0, 0.5],
            }],
            closed: true,
            thickness: 0.35,
            height: 4.0,
            decorations: Vec::new(),
            fill_progress: 0.5,
            ridge_length: 0.0,
        };
        assert_eq!(stages.fill_progress, 0.5);
        let parts = building_parts(&building);
        assert!(!parts.is_empty());
        assert!(matches!(parts[0].kind, BuildingPartKind::Foundation));
        assert!(matches!(
            parts[parts.len() - 1].kind,
            BuildingPartKind::Roof
        ));
        assert!(!building_wall_boxes(&building).is_empty());
        assert!(handle_building_command(
            "building list",
            &mut registry,
            &mut console
        ));
        assert!(!handle_building_command(
            "sniper reveal",
            &mut registry,
            &mut console
        ));
    }

    #[test]
    fn fog_command_queues_reveal_and_respects_charges() {
        let mut state = FogState::new();
        let mut console = LudifexConsole::default();
        assert!(handle_fog_command(
            "sniper reveal 15",
            &mut state,
            &mut console
        ));
        assert_eq!(state.pending, Some(15.0));
        state.pending = None;
        state.charges = 0;
        state.recharge = 7.5;
        assert!(handle_fog_command("fog reveal", &mut state, &mut console));
        assert_eq!(state.pending, None);
        assert!(
            console
                .output
                .iter()
                .any(|line| line.contains("no charges"))
        );
        assert!(!handle_fog_command(
            "subspace enter",
            &mut state,
            &mut console
        ));
    }

    #[test]
    fn subspace_command_validates_enter_and_exit() {
        let mut state = SubspaceState::default();
        let mut console = LudifexConsole::default();
        assert!(handle_subspace_command(
            "subspace enter",
            &mut state,
            &mut console
        ));
        assert_eq!(state.request, Some(true));
        state.request = None;
        state.inside = true;
        assert!(handle_subspace_command(
            "subspace exit",
            &mut state,
            &mut console
        ));
        assert_eq!(state.request, Some(false));
        assert!(handle_subspace_command(
            "subspace nonsense",
            &mut state,
            &mut console
        ));
        assert_eq!(state.request, Some(false));
    }

    #[test]
    fn camera_rigs_follow_mode_and_protagonist() {
        let mut app = App::new();
        app.init_resource::<LudifexCamera>()
            .init_resource::<LudifexConsole>()
            .init_resource::<LudifexCharacters>()
            .insert_resource(LudifexWorld(TerrainWorld::new()))
            .insert_resource(ProtagonistAnchor(Vec3::ZERO))
            .add_systems(Update, sync_character_rig);
        app.world_mut()
            .resource_mut::<LudifexWorld>()
            .0
            .set_heightmap(HeightMap::new_flat(128, 1.0, 10.0));
        app.world_mut()
            .resource_mut::<LudifexConsole>()
            .selected_characters = vec![0];
        let player = app
            .world_mut()
            .spawn((
                Transform::from_xyz(20.0, 11.7, 30.0),
                LudifexPlayer {
                    yaw: 0.0,
                    pitch: 0.0,
                    speed: 8.0,
                },
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((FollowCamera, Transform::default()))
            .id();
        let actor = app
            .world_mut()
            .spawn((
                CharacterActor { id: 0 },
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        let ring = app
            .world_mut()
            .spawn((SelectionRing { id: 0 }, Visibility::Hidden))
            .id();
        app.update();
        // Third person (RPG): behind-above the head, following the view.
        let player_transform = *app.world().get::<Transform>(player).unwrap();
        let forward = player_transform.rotation * Vec3::NEG_Z;
        let camera_transform = *app.world().get::<Transform>(camera).unwrap();
        let expected_third = player_transform.translation - forward * 4.5 + Vec3::Y * 0.55;
        assert!(
            (camera_transform.translation - expected_third).length() < 1e-3,
            "{:?}",
            camera_transform.translation
        );
        assert!((camera_transform.rotation * Vec3::NEG_Z - forward).length() < 1e-4);
        let actor_transform = *app.world().get::<Transform>(actor).unwrap();
        assert!((actor_transform.translation - Vec3::new(20.0, 10.0, 30.0)).length() < 1e-3);
        assert_eq!(
            app.world().get::<Visibility>(ring).unwrap(),
            &Visibility::Inherited
        );

        // First person (Embodied): camera fixed at the protagonist's head; hero hidden.
        app.world_mut().resource_mut::<LudifexCamera>().rig = CameraRig::FirstPerson;
        app.update();
        let camera_transform = *app.world().get::<Transform>(camera).unwrap();
        assert!((camera_transform.translation - player_transform.translation).length() < 1e-3);
        assert_eq!(
            app.world().get::<Visibility>(actor).unwrap(),
            &Visibility::Hidden
        );
        assert_eq!(
            app.world().get::<Visibility>(ring).unwrap(),
            &Visibility::Hidden
        );

        // Top-down locked (Observer): 45° pitch, orbit distance 24√2, focus on
        // the hero.
        {
            let mut camera_cfg = app.world_mut().resource_mut::<LudifexCamera>();
            camera_cfg.rig = CameraRig::TopDown;
            camera_cfg.topdown_distance = ludifex_bevy::DEFAULT_TOPDOWN_DISTANCE;
            camera_cfg.topdown_pitch = std::f32::consts::FRAC_PI_4;
            camera_cfg.topdown_follow = true;
        }
        app.update();
        let camera_transform = *app.world().get::<Transform>(camera).unwrap();
        assert!(
            (camera_transform.translation - Vec3::new(20.0, 34.0, 54.0)).length() < 1e-3,
            "{:?}",
            camera_transform.translation
        );
        let look = camera_transform.rotation * Vec3::NEG_Z;
        assert!(
            (look.y + std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4,
            "{look:?}"
        );
        assert_eq!(
            app.world().get::<Visibility>(actor).unwrap(),
            &Visibility::Inherited
        );

        // Raising the top-down pitch orbits around the focus at the same
        // distance instead of moving closer to the hero.
        {
            let mut camera_cfg = app.world_mut().resource_mut::<LudifexCamera>();
            camera_cfg.topdown_pitch = ludifex_bevy::MAX_TOPDOWN_PITCH;
        }
        app.update();
        let camera_transform = *app.world().get::<Transform>(camera).unwrap();
        let focus = Vec3::new(20.0, 10.0, 30.0);
        assert!(
            ((camera_transform.translation - focus).length()
                - ludifex_bevy::DEFAULT_TOPDOWN_DISTANCE)
                .abs()
                < 1e-2,
            "orbit distance stays constant when pitch rises: {:?}",
            camera_transform.translation
        );
        assert!(
            camera_transform.translation.y > 34.0,
            "higher pitch raises the camera: {:?}",
            camera_transform.translation
        );
        app.world_mut()
            .resource_mut::<LudifexCamera>()
            .topdown_pitch = std::f32::consts::FRAC_PI_4;
        app.update();

        // Top-down free focus (Command): player moves, focus stays on the panned point.
        {
            let mut camera_cfg = app.world_mut().resource_mut::<LudifexCamera>();
            camera_cfg.topdown_follow = false;
            camera_cfg.topdown_focus = [40.0, 60.0];
        }
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = Vec3::new(50.0, 11.7, 70.0);
        app.update();
        let camera_transform = *app.world().get::<Transform>(camera).unwrap();
        assert!(
            (camera_transform.translation - Vec3::new(40.0, 34.0, 84.0)).length() < 1e-3,
            "{:?}",
            camera_transform.translation
        );
        let actor_transform = *app.world().get::<Transform>(actor).unwrap();
        assert!((actor_transform.translation - Vec3::new(50.0, 10.0, 70.0)).length() < 1e-3);

        // Third person looking up: the camera swings down behind the head but
        // is clamped above the terrain instead of going underground.
        {
            let mut camera_cfg = app.world_mut().resource_mut::<LudifexCamera>();
            camera_cfg.rig = CameraRig::ThirdPerson;
            camera_cfg.view_distance = 4.5;
        }
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .rotation = Quat::from_rotation_x(1.2);
        app.update();
        let camera_transform = *app.world().get::<Transform>(camera).unwrap();
        assert!(
            (camera_transform.translation.y - (10.0 + 0.35)).abs() < 0.02,
            "{:?}",
            camera_transform.translation
        );
        assert!(camera_transform.translation.y > 10.0 + 0.34);
        // Pulled in toward the head instead of staying 4.5 m out.
        let current_head = app.world().get::<Transform>(player).unwrap().translation;
        let pulled = (camera_transform.translation - current_head).length();
        assert!(
            pulled < 4.5 && pulled > 0.5,
            "camera should pull in along the head ray, got {pulled}"
        );
    }

    #[test]
    fn ring_surface_stays_on_the_standing_platform() {
        let map = HeightMap::new_flat(32, 1.0, 2.0);
        // On the ground the ring follows the terrain.
        let ground = ring_surface(Vec3::new(5.0, 2.0, 5.0), &map);
        assert!(!ground.elevated);
        assert!((ground.y_at(5.0, 5.0) - 2.06).abs() < 1e-4);
        // On an elevated platform (tree canopy, built top) the ring is flat
        // at the feet height and never drops back to the terrain below.
        let elevated = ring_surface(Vec3::new(5.0, 8.0, 5.0), &map);
        assert!(elevated.elevated);
        assert!((elevated.y_at(5.0, 5.0) - 8.06).abs() < 1e-4);
        assert!(
            (elevated.y_at(20.0, -20.0) - 8.06).abs() < 1e-4,
            "flat ring ignores the terrain below the platform"
        );
        // The teleport curtain skin uses the same standing surface: on an
        // elevated feet its bottom edge sits at the feet, not on the ground.
        let mesh = teleport_curtain_surface_mesh(
            &map,
            Vec3::new(5.0, 8.0, 5.0),
            CHARACTER_RING_RADIUS,
            None,
            8.06 + TELEPORT_CURTAIN_HEIGHT,
            40,
        );
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(BevyMesh::ATTRIBUTE_POSITION)
        else {
            panic!("curtain mesh has positions");
        };
        let min_y = positions
            .iter()
            .map(|point| point[1])
            .fold(f32::INFINITY, f32::min);
        assert!(
            (min_y - 8.06).abs() < 1e-3,
            "curtain bottom stays at the feet, got min y {min_y}"
        );
    }
}
