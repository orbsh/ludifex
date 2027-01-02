//! Bevy plugin: components, async evaluation, mesh and collider swap.
//!
//! `LudifexPlugin` owns a [`LudifexWorld`] resource. An [`LudifexEdit`] message
//! applies its command through the world's command bus, evaluates the named
//! node on `AsyncComputeTaskPool` and, when the task finishes, swaps `Mesh3d` +
//! `MeshMaterial3d` on the matching [`LudifexNode`] entity, then rebuilds the
//! trimesh collider of every chunk the edit dirtied. A decoration node spawns a
//! child entity on its anchor transform and carries no collider.
//!
//! In `FixedUpdate` the plugin runs the authoritative kernel chain: `Emit`
//! ticks the logic host against the last published snapshot, `Apply` runs the
//! write-domain authority check and applies each emitted envelope, `Publish`
//! replaces the read-only `Snapshot<LudifexSnapshot>` with the tick number. A
//! `LudifexPreview` message evaluates a draft mesh against a discarded copy of
//! the world (coarse `Tessellation::Draft`) and never writes the world.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

pub mod action;
pub mod console;
pub mod locomotion;
pub mod modes;
pub mod stream;
pub mod vocabulary;
pub use action::{ActionState, ClashOutcome, LegContact, LudifexAction, resolve_leg_clash};
pub use console::{
    ConsoleContext, HelpTab, LudifexConsole, LudifexInputCapture, LudifexPointerMode,
    LudifexRenderSettings, PointerMode, Selection, execute_console_line,
};
pub use modes::{
    AuxMode, LudifexModes, MainMode, ModeChange, ModePreset, ModeTransition, apply_mode_preset,
};

use avian3d::prelude::Collider;
use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::{MouseButton, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::log::warn;
use bevy::mesh::{Indices, Mesh as BevyMesh, Mesh3d, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::*;
use bevy::render::occlusion_culling::OcclusionCulling;
use bevy::tasks::{AsyncComputeTaskPool, Task, TaskPool, block_on};
use ludifex_eval::{Evaluator, LodPolicy, Tessellation};
use ludifex_ext::{CommandOut, LudifexSet, Snapshot, Tick, configure_kernel_schedule};
use ludifex_kernel::{GeometryBackend, Mesh as KernelMesh};
use ludifex_logic::{LogicHost, ProcessLogicHost};
use ludifex_op::{NodeId, Op, SubtreeHash};
use ludifex_world::{
    CHUNK_SIZE, ChunkId, ColliderSink, Command, CommandOutcome, Envelope, HeightMap,
    ReferenceStrength, Region, SculptMode, TargetId, TerrainGenerator, TerrainMesh,
    Transform as LudifexTransform, TreeId, VoxelChunk, World, apply, apply_from, chunk_from_coords,
    chunk_of_point, chunk_origin, hlod_proxy_mesh, visible_chunks,
};

/// A tree of the ludifex world attached to this entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LudifexTree {
    pub tree: TreeId,
}

/// A node of a ludifex tree attached to this entity; the evaluated mesh lands
/// here as `Mesh3d` + `MeshMaterial3d`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LudifexNode {
    pub tree: TreeId,
    pub node: NodeId,
}

/// A chunk entity; its `Collider` is rebuilt when the chunk's delta list
/// changes.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LudifexChunk {
    pub chunk: ChunkId,
}

/// The world snapshot and command bus of this app.
#[derive(Resource, Debug, Default)]
pub struct LudifexWorld(pub World);

/// The read-only kernel state published each tick for modules and logic
/// extensions to read. The tick number rides on [`Snapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct LudifexSnapshot {
    pub trees: Vec<TreeId>,
    pub journal_len: usize,
}

/// The installed logic extension host. Extensions are admitted before or
/// after the plugin is added, through this handle.
#[derive(Resource, Clone)]
pub struct LudifexLogic(pub Arc<Mutex<LogicHost>>);

/// The installed induction-style resident stdio child host.
#[derive(Resource, Clone)]
pub struct LudifexProcessLogic(pub Arc<Mutex<ProcessLogicHost>>);

/// The chunk visibility pass state. `origin = None` disables chunk culling
/// (every chunk is visible); when an origin is set, the visible set is the
/// chunk flood-fill around it, clipped by `max_distance` and blocked by
/// `occluders` (which stay visible themselves).
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ChunkVisibility {
    pub origin: Option<[f64; 3]>,
    pub radius_chunks: u32,
    pub max_distance: f64,
    pub occluders: BTreeSet<ChunkId>,
    pub visible: BTreeSet<ChunkId>,
    pub checked: usize,
}

impl Default for ChunkVisibility {
    fn default() -> Self {
        Self {
            origin: None,
            radius_chunks: 2,
            max_distance: 128.0,
            occluders: BTreeSet::new(),
            visible: BTreeSet::new(),
            checked: 0,
        }
    }
}

impl ChunkVisibility {
    pub fn culling_enabled(&self) -> bool {
        self.origin.is_some()
    }

    pub fn is_visible(&self, chunk: ChunkId) -> bool {
        !self.culling_enabled() || self.visible.contains(&chunk)
    }
}

/// Chunk streaming configuration: which world voxel chunks are streamed as
/// entities around the view origin, when they switch to the merged HLOD proxy
/// box and when they are unloaded from the scene (world voxels stay intact).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct ChunkStreaming {
    pub load_radius_chunks: u32,
    pub lod_distance: f64,
    pub unload_distance: f64,
    pub voxel_size: f64,
}

impl Default for ChunkStreaming {
    fn default() -> Self {
        Self {
            load_radius_chunks: 4,
            lod_distance: 64.0,
            unload_distance: 128.0,
            voxel_size: 1.0,
        }
    }
}

/// Heightmap terrain streaming radius around the player chunk. Existing
/// chunks stay until `keep_radius`, new chunks are only built inside
/// `load_radius` (hysteresis avoids rebuild churn at the boundary). When
/// visibility culling has no origin yet (headless tests) all chunks stream.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct TerrainStreaming {
    pub load_radius: f32,
    pub keep_radius: f32,
}

impl Default for TerrainStreaming {
    fn default() -> Self {
        Self {
            load_radius: 128.0,
            keep_radius: 160.0,
        }
    }
}

/// Extra chunks forced to stream outside the player-centred radius (e.g. a
/// sniper skill revealing a cone through the fog of war). The terrain streamer
/// keeps these chunks loaded until the skill clears them.
#[derive(Resource, Debug, Clone, Default)]
pub struct StreamingFocus {
    pub chunks: std::collections::BTreeSet<ChunkId>,
}

/// Which representation a streamed chunk entity currently carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChunkLodTier {
    Full,
    Proxy,
}

/// Marks a chunk entity spawned by the streaming system for a world voxel
/// chunk; it also carries [`LudifexChunk`] so visibility/collider systems see it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamedChunk {
    pub chunk: ChunkId,
    pub tier: ChunkLodTier,
    pub version: u64,
}

/// First-person fly controller state on a camera/player entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct LudifexPlayer {
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
}

impl Default for LudifexPlayer {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            speed: 8.0,
        }
    }
}

/// Input for the player controller. `move_axis` is local `[right, up, forward]`;
/// `look_delta` is `[yaw, pitch]` radians. `delta_seconds` is the fallback step
/// when no Bevy `Time` resource is present (headless tests).
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerInput {
    pub move_axis: [f32; 3],
    pub look_delta: [f32; 2],
    pub delta_seconds: f32,
    /// Edge/held states used by the action buffer and locomotion controller.
    pub jump_pressed: bool,
    pub jump_held: bool,
    pub crouch_pressed: bool,
    pub crouch_held: bool,
    pub forward_pressed: bool,
    pub left_pressed: bool,
    pub right_pressed: bool,
    /// Attack button edge; airborne attack starts a flying kick.
    pub attack_pressed: bool,
    /// Signed mouse-wheel steps accumulated this frame (first-class action /
    /// parameter input; positive is wheel up).
    pub wheel_steps: f32,
}

/// Current locomotion action chosen by the buffered action controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoveAction {
    #[default]
    Walk,
    Run,
    Dash,
    SideStep,
    Slide,
    Crouch,
    Crawl,
    Air,
    Climb,
}

const STAND_HEIGHT: f32 = 1.7;

/// Persistent locomotion state for the roaming player.
#[derive(Resource, Debug, Clone)]
pub struct PlayerLocomotion {
    pub action: MoveAction,
    pub feet_y: f32,
    pub vertical_velocity: f32,
    pub grounded: bool,
    pub horizontal_velocity: Vec2,
    pub eye_height: f32,
    pub body_height: f32,
    pub dash_timer: f32,
    pub side_timer: f32,
    pub side_sign: f32,
    pub slide_timer: f32,
    pub slide_direction: Vec2,
    pub jumps_used: u8,
    pub crawl_toggled: bool,
    pub clock: f32,
    initialized: bool,
}

impl Default for PlayerLocomotion {
    fn default() -> Self {
        Self {
            action: MoveAction::Walk,
            feet_y: 0.0,
            vertical_velocity: 0.0,
            grounded: true,
            horizontal_velocity: Vec2::ZERO,
            eye_height: 1.7,
            body_height: STAND_HEIGHT,
            dash_timer: 0.0,
            side_timer: 0.0,
            side_sign: 1.0,
            slide_timer: 0.0,
            slide_direction: Vec2::ZERO,
            jumps_used: 0,
            crawl_toggled: false,
            clock: 0.0,
            initialized: false,
        }
    }
}

impl PlayerLocomotion {
    pub(crate) fn apply_mirror(&mut self, mirror: &crate::locomotion::LocomotionMirror) {
        self.action = mirror.action;
        self.feet_y = mirror.feet_y;
        self.vertical_velocity = mirror.vertical_velocity;
        self.grounded = mirror.grounded;
        self.horizontal_velocity =
            Vec2::new(mirror.horizontal_velocity[0], mirror.horizontal_velocity[1]);
        self.eye_height = mirror.eye_height;
        self.body_height = mirror.body_height;
        self.dash_timer = mirror.dash_timer;
        self.side_timer = mirror.side_timer;
        self.side_sign = mirror.side_sign;
        self.slide_timer = mirror.slide_timer;
        self.slide_direction = Vec2::new(mirror.slide_direction[0], mirror.slide_direction[1]);
        self.jumps_used = mirror.jumps_used;
        self.crawl_toggled = mirror.crawl_toggled;
        self.clock = mirror.clock;
        self.initialized = true;
    }
}

/// Keyboard and mouse bindings for the player controller and voxel tools.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct LudifexInputMap {
    pub forward: KeyCode,
    pub back: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub up: KeyCode,
    pub down: KeyCode,
    pub attack: KeyCode,
    /// Observer teleport skill: arms the ground cursor; a click teleports the
    /// protagonist to the cursor.
    pub teleport: KeyCode,
    pub dig: MouseButton,
    pub place: MouseButton,
    pub sensitivity: f32,
    pub reach: f64,
}

impl Default for LudifexInputMap {
    fn default() -> Self {
        Self {
            forward: KeyCode::KeyW,
            back: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            up: KeyCode::Space,
            down: KeyCode::ShiftLeft,
            attack: KeyCode::KeyF,
            teleport: KeyCode::KeyT,
            dig: MouseButton::Left,
            place: MouseButton::Right,
            sensitivity: 0.002,
            reach: 8.0,
        }
    }
}

/// Optional terrain generator installed by `LudifexPlugin::with_terrain`.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct WorldTerrain(pub Option<TerrainGenerator>);

/// Gameplay tool messages translated into world commands.
#[derive(Message, Debug, Clone)]
pub enum LudifexTool {
    Place {
        tree: TreeId,
        item: TreeId,
        target: TargetId,
        anchor: String,
        transform: LudifexTransform,
        strength: ReferenceStrength,
    },
    Cut {
        tree: TreeId,
        target: TargetId,
        region: Region,
    },
    Voxel {
        chunk: ChunkId,
        at: [i32; 3],
        solid: bool,
    },
    Sculpt {
        center: [f64; 2],
        radius: f64,
        strength: f32,
        mode: SculptMode,
    },
}

/// Camera movement mode: ground roaming (default) or free flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    Roam,
    Fly,
}

/// Configurable camera behaviour; roaming clamps the eye height above the
/// heightfield surface, flying moves freely in 3D.
/// Who the player controls/selects: Embodied fixes one protagonist; Command
/// (指挥, the unlocked Observer state) can select any number of any characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlMode {
    Embodied,
    Command,
    /// Editor/observer mode: every lock and flight/ground state is toggleable.
    God,
}

impl ControlMode {
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "embodied" | "代入" | "rpg" | "arpg" | "adventure" | "single" => {
                Some(ControlMode::Embodied)
            }
            "command" | "指挥" | "rts" | "strategy" | "multi" => Some(ControlMode::Command),
            "god" | "edit" | "free" | "godmode" => Some(ControlMode::God),
            _ => None,
        }
    }
}

/// One character known to the command/config layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterInfo {
    pub id: u32,
    pub name: String,
    pub protagonist: bool,
    /// Whether the unit itself can enter the flight/ground mode.
    pub can_fly: bool,
}

/// Characters registered for selection/debug commands (rendered by the app).
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct LudifexCharacters {
    pub characters: Vec<CharacterInfo>,
}

impl LudifexCharacters {
    pub fn protagonist(&self) -> Option<u32> {
        self.characters
            .iter()
            .find(|character| character.protagonist)
            .map(|character| character.id)
    }

    pub fn contains(&self, id: u32) -> bool {
        self.characters.iter().any(|character| character.id == id)
    }

    pub fn get(&self, id: u32) -> Option<&CharacterInfo> {
        self.characters.iter().find(|character| character.id == id)
    }

    pub fn can_fly(&self, id: u32) -> bool {
        self.get(id).is_some_and(|character| character.can_fly)
    }
}

/// Player collision radius (metres) in the horizontal plane.
pub const PLAYER_RADIUS: f32 = 0.32;

/// Vertical capsule/cylinder obstacle collider (trees' trunks, characters,
/// deer). Crowns/leaves deliberately have no collider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionCylinder {
    pub center: [f32; 2],
    pub radius: f32,
    pub bottom: f32,
    pub top: f32,
}

/// Thick circular wall (the fence ring): blocks crossing from either side.
/// An optional angular gap (`gap_center` + `gap_half`, radians around Y)
/// leaves an opening such as the camp gate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionRing {
    pub center: [f32; 2],
    pub radius: f32,
    pub half_thickness: f32,
    pub bottom: f32,
    pub top: f32,
    pub gap_center: Option<f32>,
    pub gap_half: f32,
}

/// Capsule-like 2D segment collider (built walls): a thick line from `a` to
/// `b` with radius `radius`, spanning `bottom..top` vertically.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionSegment {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub radius: f32,
    pub bottom: f32,
    pub top: f32,
}

/// Oriented box collider footprint (built house volumes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionBox {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub rotation: f32,
    pub bottom: f32,
    pub top: f32,
}

/// One-way horizontal canopy platform: its top is solid to land on, while the
/// underside is passable from below regardless of sunlight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanopyPlatform {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub top: f32,
    pub thickness: f32,
}

/// Vertical canopy board: it does not collide with movement (passable in all
/// directions) and only acts as a visual/line-of-sight occluder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanopyBoard {
    pub center: [f32; 2],
    pub half_length: f32,
    pub half_thickness: f32,
    pub normal: [f32; 2],
    pub bottom: f32,
    pub top: f32,
}

/// Static collision volumes the roaming player cannot pass through. `built_*`
/// lists are regenerated from the build state (walls, houses) while the object
/// exists; `canopy_*` come from tree canopy platforms and are regenerated on
/// the periodic sunlight check.
#[derive(Resource, Debug, Default, Clone)]
pub struct LudifexObstacles {
    pub cylinders: Vec<CollisionCylinder>,
    pub rings: Vec<CollisionRing>,
    pub built_cylinders: Vec<CollisionCylinder>,
    pub built_segments: Vec<CollisionSegment>,
    pub built_boxes: Vec<CollisionBox>,
    /// Static full-collision boxes: square tree trunks extending into canopies.
    pub static_boxes: Vec<CollisionBox>,
    /// Streamed building wall boxes loaded around the player.
    pub building_boxes: Vec<CollisionBox>,
    pub canopy_platforms: Vec<CanopyPlatform>,
    /// Top-collidable grass pillar clusters (horizontal pass-through below top).
    pub grass_platforms: Vec<CanopyPlatform>,
    pub canopy_boards: Vec<CanopyBoard>,
}

impl LudifexObstacles {
    /// Pushes a horizontal move from `from` to `to` out of every obstacle,
    /// keeping the `radius` footprint free; `body_height` is the walker height
    /// above `feet_y` (flying above an obstacle clears it). Large moves are
    /// substepped so fast motion cannot tunnel through a thin wall.
    pub fn resolve(
        &self,
        from: [f32; 2],
        to: [f32; 2],
        feet_y: f32,
        radius: f32,
        body_height: f32,
    ) -> [f32; 2] {
        let from_vec = Vec2::from(from);
        let to_vec = Vec2::from(to);
        let delta = to_vec - from_vec;
        let distance = delta.length();
        let max_step = (radius * 0.5).max(0.08);
        let steps = ((distance / max_step).ceil() as usize).clamp(1, 96);
        let step_delta = delta / steps as f32;
        let mut current = from;
        for _ in 0..steps {
            let target = Vec2::from(current) + step_delta;
            current = self.resolve_once(current, target.to_array(), feet_y, radius, body_height);
        }
        current
    }

    fn resolve_once(
        &self,
        from: [f32; 2],
        to: [f32; 2],
        feet_y: f32,
        radius: f32,
        body_height: f32,
    ) -> [f32; 2] {
        let mut p = Vec2::from(to);
        let from = Vec2::from(from);
        for _ in 0..3 {
            for cylinder in self.cylinders.iter().chain(self.built_cylinders.iter()) {
                if feet_y >= cylinder.top || feet_y + body_height <= cylinder.bottom {
                    continue;
                }
                let center = Vec2::from(cylinder.center);
                let offset = p - center;
                let min_distance = cylinder.radius + radius;
                let distance = offset.length();
                if distance < min_distance {
                    let normal = if distance > 1e-4 {
                        offset / distance
                    } else {
                        let start = from - center;
                        if start.length() > 1e-4 {
                            start.normalize()
                        } else {
                            Vec2::X
                        }
                    };
                    p = center + normal * min_distance;
                }
            }
            for segment in &self.built_segments {
                if feet_y >= segment.top || feet_y + body_height <= segment.bottom {
                    continue;
                }
                let start = Vec2::from(segment.a);
                let end = Vec2::from(segment.b);
                let line = end - start;
                let length_sq = line.length_squared();
                let t = if length_sq > 1e-8 {
                    ((p - start).dot(line) / length_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let closest = start + line * t;
                let offset = p - closest;
                let min_distance = segment.radius + radius;
                let distance = offset.length();
                if distance < min_distance {
                    let normal = if distance > 1e-4 {
                        offset / distance
                    } else {
                        let perpendicular = Vec2::new(-line.y, line.x);
                        if perpendicular.length_squared() > 1e-8 {
                            perpendicular.normalize()
                        } else {
                            Vec2::X
                        }
                    };
                    p = closest + normal * min_distance;
                }
            }
            for box_collider in self
                .built_boxes
                .iter()
                .chain(self.static_boxes.iter())
                .chain(self.building_boxes.iter())
            {
                if feet_y >= box_collider.top || feet_y + body_height <= box_collider.bottom {
                    continue;
                }
                let center = Vec2::from(box_collider.center);
                let (sin, cos) = box_collider.rotation.sin_cos();
                let rel = p - center;
                let mut local = Vec2::new(rel.x * cos + rel.y * sin, -rel.x * sin + rel.y * cos);
                let limit_x = box_collider.half[0] + radius;
                let limit_y = box_collider.half[1] + radius;
                if local.x.abs() < limit_x && local.y.abs() < limit_y {
                    let push_x = limit_x - local.x.abs();
                    let push_y = limit_y - local.y.abs();
                    if push_x < push_y {
                        local.x = if local.x >= 0.0 { limit_x } else { -limit_x };
                    } else {
                        local.y = if local.y >= 0.0 { limit_y } else { -limit_y };
                    }
                    p = center
                        + Vec2::new(local.x * cos - local.y * sin, local.x * sin + local.y * cos);
                }
            }
            for ring in &self.rings {
                if feet_y >= ring.top || feet_y + body_height <= ring.bottom {
                    continue;
                }
                let center = Vec2::from(ring.center);
                let inner = ring.radius - ring.half_thickness - radius;
                let outer = ring.radius + ring.half_thickness + radius;
                let start_distance = (from - center).length();
                let offset = p - center;
                let distance = offset.length();
                if let Some(gap_center) = ring.gap_center {
                    let mut delta = offset.y.atan2(offset.x) - gap_center;
                    while delta > std::f32::consts::PI {
                        delta -= std::f32::consts::TAU;
                    }
                    while delta < -std::f32::consts::PI {
                        delta += std::f32::consts::TAU;
                    }
                    if delta.abs() < ring.gap_half {
                        continue;
                    }
                }
                let normal = if distance > 1e-4 {
                    offset / distance
                } else if start_distance > 1e-4 {
                    (from - center) / start_distance
                } else {
                    Vec2::X
                };
                if start_distance <= ring.radius {
                    if distance > inner {
                        p = center + normal * inner;
                    }
                } else if distance < outer {
                    p = center + normal * outer;
                }
            }
        }
        [p.x, p.y]
    }

    /// Highest walkable support under the player at `(x, z)` not above
    /// `ceiling`: terrain height plus built wall and house tops.
    pub fn support_height(&self, x: f32, z: f32, radius: f32, ceiling: f32, terrain: f32) -> f32 {
        let point = Vec2::new(x, z);
        let mut support = terrain;
        // Includes the walking radius so a player pressed against a wall face
        // is still supported by the top when their body overlaps it.
        let margin = radius + 0.03;
        for segment in &self.built_segments {
            if segment.top > ceiling || segment.top <= support {
                continue;
            }
            let start = Vec2::from(segment.a);
            let end = Vec2::from(segment.b);
            let line = end - start;
            let length_sq = line.length_squared();
            let t = if length_sq > 1e-8 {
                ((point - start).dot(line) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if (point - (start + line * t)).length() <= segment.radius + margin {
                support = segment.top;
            }
        }
        for box_collider in &self.built_boxes {
            if box_collider.top > ceiling || box_collider.top <= support {
                continue;
            }
            let center = Vec2::from(box_collider.center);
            let (sin, cos) = box_collider.rotation.sin_cos();
            let rel = point - center;
            let local = Vec2::new(rel.x * cos + rel.y * sin, -rel.x * sin + rel.y * cos);
            if local.x.abs() <= box_collider.half[0] + margin
                && local.y.abs() <= box_collider.half[1] + margin
            {
                support = box_collider.top;
            }
        }
        for platform in self
            .canopy_platforms
            .iter()
            .chain(self.grass_platforms.iter())
        {
            if platform.top > ceiling || platform.top <= support {
                continue;
            }
            if (point.x - platform.center[0]).abs() <= platform.half[0] + margin
                && (point.y - platform.center[1]).abs() <= platform.half[1] + margin
            {
                support = platform.top;
            }
        }
        support
    }

    /// Top of a climbable tree surface (trunk/canopy solid box, or canopy
    /// floor platform) overlapping the player at `(x, z)`. Built walls, houses
    /// and streamed buildings are deliberately not climbable.
    pub fn climbable_top(
        &self,
        x: f32,
        z: f32,
        feet_y: f32,
        radius: f32,
        body_height: f32,
    ) -> Option<f32> {
        let point = Vec2::new(x, z);
        let mut best: Option<f32> = None;
        for box_collider in &self.static_boxes {
            if feet_y >= box_collider.top - 0.02 || feet_y + body_height <= box_collider.bottom {
                continue;
            }
            let center = Vec2::from(box_collider.center);
            let (sin, cos) = box_collider.rotation.sin_cos();
            let rel = point - center;
            let local = Vec2::new(rel.x * cos + rel.y * sin, -rel.x * sin + rel.y * cos);
            if local.x.abs() <= box_collider.half[0] + radius + 0.08
                && local.y.abs() <= box_collider.half[1] + radius + 0.08
            {
                best = Some(best.map_or(box_collider.top, |current: f32| {
                    current.max(box_collider.top)
                }));
            }
        }
        for platform in &self.canopy_platforms {
            let bottom = platform.top - platform.thickness.max(0.0);
            if feet_y >= platform.top - 0.02 || feet_y + body_height <= bottom {
                continue;
            }
            if (point.x - platform.center[0]).abs() <= platform.half[0] + radius + 0.08
                && (point.y - platform.center[1]).abs() <= platform.half[1] + radius + 0.08
            {
                best = Some(best.map_or(platform.top, |current: f32| current.max(platform.top)));
            }
        }
        best
    }
}

/// Camera framing owned by the active game mode:
/// - `FirstPerson`: camera sits at the protagonist's head and looks along the
///   protagonist's view direction (the hero is hidden).
/// - `ThirdPerson`: camera sits behind and above the head and follows the
///   protagonist's view direction.
/// - `TopDown`: isometric-style top-down view pitched 45° by default; camera
///   height and pitch angle are adjustable, and the focus is either locked to
///   the protagonist (Observer) or freely pannable (Command).
/// - `Free`: editor observer camera (God/Assets); follows the logical focus
///   with right-drag look and right-drag/left-drag cursor actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraRig {
    FirstPerson,
    ThirdPerson,
    TopDown,
    Free,
}

/// Per-mode camera settings. The active mode preset owns `rig`, `control`,
/// `topdown_follow` and `selection_locked`; the remaining fields are the
/// per-mode adjustable parameters (wheel / right-drag / console commands).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct LudifexCamera {
    pub rig: CameraRig,
    /// Free-camera movement mode (God/Assets): ground roaming or free flight.
    pub mode: CameraMode,
    pub control: ControlMode,
    pub eye_height: f32,
    /// Third-person distance behind the head (Embodied) / free follow distance.
    pub view_distance: f32,
    /// Top-down orbit radius (camera-to-focus distance) in metres. Height
    /// above the focus and horizontal back-off are derived from the pitch,
    /// so changing pitch rotates around the focus without moving closer.
    pub topdown_distance: f32,
    /// Top-down pitch angle below the horizon in radians (default 45°).
    pub topdown_pitch: f32,
    /// Top-down orbit yaw around the focus in radians (Alt+mouse rotate).
    pub topdown_yaw: f32,
    /// Command pan focus (x, z); ignored while `topdown_follow` is on (Observer).
    pub topdown_focus: [f32; 2],
    /// Top-down focus is locked to the protagonist (Observer).
    pub topdown_follow: bool,
    /// Selection is fixed to the protagonist (all modes except Command).
    pub selection_locked: bool,
    /// Y-axis inversion (flight/cannon style): mouse down looks down.
    /// Off (default) is the natural look: mouse up looks up.
    pub invert_y: bool,
}

impl Default for LudifexCamera {
    fn default() -> Self {
        Self {
            rig: CameraRig::ThirdPerson,
            mode: CameraMode::Roam,
            control: ControlMode::Embodied,
            eye_height: 1.7,
            view_distance: 4.5,
            topdown_distance: DEFAULT_TOPDOWN_DISTANCE,
            topdown_pitch: std::f32::consts::FRAC_PI_4,
            topdown_yaw: 0.0,
            topdown_focus: [0.0, 0.0],
            topdown_follow: true,
            selection_locked: true,
            invert_y: false,
        }
    }
}

pub const MIN_VIEW_DISTANCE: f32 = 0.0;
pub const MAX_VIEW_DISTANCE: f32 = 24.0;
/// Top-down orbit radius limits (camera-to-focus distance, metres).
/// The nearest view is twice the old closest distance (old 4 m height at 45°
/// pitch = 4√2 m) and the farthest is half the old farthest (old 80 m height
/// = 80√2 m), so the near view shows the hero at half the old size and the
/// far view at twice the old size.
pub const MIN_TOPDOWN_DISTANCE: f32 = 8.0 * std::f32::consts::SQRT_2;
pub const MAX_TOPDOWN_DISTANCE: f32 = 40.0 * std::f32::consts::SQRT_2;
/// Default orbit radius: the old 24 m height at the default 45° pitch.
pub const DEFAULT_TOPDOWN_DISTANCE: f32 = 24.0 * std::f32::consts::SQRT_2;
/// Top-down pitch limits (radians below the horizon). The minimum is 45° so
/// the Observer view never drops near the ground plane like Embodied.
pub const MIN_TOPDOWN_PITCH: f32 = 45.0 * std::f32::consts::PI / 180.0;
pub const MAX_TOPDOWN_PITCH: f32 = 85.0 * std::f32::consts::PI / 180.0;
const TOPDOWN_ZOOM_STEP: f32 = 2.0;

impl LudifexCamera {
    /// Top-down camera height above the focus at the current pitch.
    pub fn topdown_height(&self) -> f32 {
        self.topdown_distance * self.topdown_pitch.sin()
    }
}

/// Wheel zoom: positive scroll zooms in. Only the top-down rig binds the
/// wheel to the orbit distance; the wheel is the leg action input (ADR-0032),
/// so the Embodied/first-person/free rigs do not zoom with it. Returns
/// whether the value changed.
pub fn apply_zoom(camera: &mut LudifexCamera, scroll: f32) -> bool {
    if !scroll.is_finite() || scroll == 0.0 {
        return false;
    }
    match camera.rig {
        CameraRig::FirstPerson | CameraRig::ThirdPerson | CameraRig::Free => false,
        CameraRig::TopDown => {
            let next = (camera.topdown_distance - scroll * TOPDOWN_ZOOM_STEP)
                .clamp(MIN_TOPDOWN_DISTANCE, MAX_TOPDOWN_DISTANCE);
            if (next - camera.topdown_distance).abs() < 1e-4 {
                return false;
            }
            camera.topdown_distance = next;
            true
        }
    }
}

/// Top-down orbit rotation from an Alt+mouse motion delta (winit +right/+down).
/// Only the top-down rig rotates; horizontal motion orbits the yaw, vertical
/// motion adjusts pitch within its limits. The orbit radius is unchanged, so
/// the camera stays at the same distance from the focus.
pub fn apply_topdown_rotate(camera: &mut LudifexCamera, delta: Vec2) -> bool {
    if camera.rig != CameraRig::TopDown || delta == Vec2::ZERO {
        return false;
    }
    const ROTATE_SENSITIVITY: f32 = 0.005;
    let yaw_before = camera.topdown_yaw;
    let pitch_before = camera.topdown_pitch;
    let yaw = camera.topdown_yaw - delta.x * ROTATE_SENSITIVITY;
    camera.topdown_yaw =
        (yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    camera.topdown_pitch = (camera.topdown_pitch + delta.y * ROTATE_SENSITIVITY)
        .clamp(MIN_TOPDOWN_PITCH, MAX_TOPDOWN_PITCH);
    camera.topdown_yaw != yaw_before || camera.topdown_pitch != pitch_before
}

/// Click-to-move order for the protagonist (Command/Observer left click on the
/// ground or on a target). Consumed and cleared by `drive_player` on arrival.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct ClickMoveTarget(pub Option<[f32; 2]>);

/// Click-to-move orders for non-protagonist characters (Command multi-select),
/// written by the stream bridge from `Command::MoveTo` and consumed by the
/// app's character movement system.
/// ECS mirror of stream-owned gameplay stats (pilot: rage).
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct LudifexStats {
    pub rage: f32,
}

#[derive(Resource, Debug, Default, Clone)]
pub struct CharacterMoveOrders {
    pub orders: std::collections::HashMap<u32, [f32; 2]>,
}

pub fn set_flight_mode(
    camera: &mut LudifexCamera,
    characters: &LudifexCharacters,
    console: &LudifexConsole,
    target: CameraMode,
) -> Result<(), String> {
    if camera.control != ControlMode::God && target == CameraMode::Fly {
        let selected: Vec<u32> =
            if console.selected_characters.is_empty() && camera.selection_locked {
                characters.protagonist().into_iter().collect()
            } else {
                console.selected_characters.clone()
            };
        if selected.is_empty() {
            return Err("no character selected; cannot toggle flight".to_string());
        }
        if let Some(id) = selected.iter().find(|id| !characters.can_fly(**id)) {
            let name = characters
                .get(*id)
                .map(|character| character.name.as_str())
                .unwrap_or("unknown");
            return Err(format!("character {id} ({name}) cannot fly"));
        }
    }
    camera.mode = target;
    Ok(())
}

/// Active sculpt brush for heightfield terrain.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SculptTool {
    pub mode: SculptMode,
    pub radius: f64,
    pub strength: f32,
}

impl Default for SculptTool {
    fn default() -> Self {
        Self {
            mode: SculptMode::Raise,
            radius: 3.0,
            strength: 0.35,
        }
    }
}

/// Whether the pointer-driven terrain sculpt brush is armed. Off by default:
/// terrain editing is an explicit mode (`Ctrl-b`), so a stray click never
/// reshapes the terrain; the build interaction layer drives its own
/// handle-based sculpt strokes on the heightfield.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerrainSculptMode(pub bool);

/// Marks a streamed heightfield terrain chunk mesh.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamedTerrainChunk {
    pub chunk: ChunkId,
    pub version: u64,
}

#[derive(Resource, Default)]
struct HeightMapAssets {
    handles: HashMap<(ChunkId, u64), Handle<BevyMesh>>,
    material: Option<Handle<StandardMaterial>>,
}

#[derive(SystemParam)]
struct TerrainAssets<'w> {
    heightmap_assets: ResMut<'w, HeightMapAssets>,
    meshes: ResMut<'w, Assets<BevyMesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

#[derive(Resource, Default)]
struct ChunkStreamAssets {
    handles: HashMap<(ChunkId, u64, ChunkLodTier), Handle<BevyMesh>>,
    material: Option<Handle<StandardMaterial>>,
}

#[derive(SystemParam)]
struct StreamAssets<'w> {
    chunk_assets: ResMut<'w, ChunkStreamAssets>,
    meshes: ResMut<'w, Assets<BevyMesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

fn chunk_version(voxels: &VoxelChunk) -> u64 {
    let mut hasher = DefaultHasher::new();
    voxels.hash(&mut hasher);
    hasher.finish()
}

fn chunk_distance(origin: [f64; 3], chunk: ChunkId) -> f64 {
    let base = chunk_origin(chunk);
    let delta = [
        base[0] + CHUNK_SIZE / 2.0 - origin[0],
        base[1] + CHUNK_SIZE / 2.0 - origin[1],
        base[2] + CHUNK_SIZE / 2.0 - origin[2],
    ];
    (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt()
}

/// Enables Bevy's GPU occlusion culling on every [`Camera3d`] when true
/// (off by default; requires `DepthPrepass`, incompatible with
/// `DeferredPrepass`).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct GpuOcclusionCulling(bool);

/// Distance LOD policy installed on the plugin (`LudifexPlugin::with_lod`).
#[derive(Resource, Debug, Clone, Copy)]
pub struct LudifexLodPolicy(pub LodPolicy);

/// Shared mesh handles keyed by `(subtree hash, tolerance bits)`: equal
/// subtrees reuse one GPU mesh asset.
#[derive(Resource, Default)]
struct SharedMeshCache {
    handles: HashMap<(SubtreeHash, u64), Handle<BevyMesh>>,
}

#[derive(SystemParam)]
struct EvalAssets<'w> {
    cache: ResMut<'w, SharedMeshCache>,
    meshes: ResMut<'w, Assets<BevyMesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

/// One edit: apply `command` to the world, then evaluate `node` of `tree`.
#[derive(Message, Debug, Clone)]
pub struct LudifexEdit {
    pub command: Command,
    pub tree: TreeId,
    pub node: NodeId,
}

/// A drag preview: evaluate `command` against a copy of the world and show
/// the draft mesh on a preview entity. This message is also the component
/// marking that entity; it never enters the world and writes no journal row.
#[derive(Message, Component, Debug, Clone)]
pub struct LudifexPreview {
    pub tree: TreeId,
    pub command: Command,
    pub tolerance: Tessellation,
}

#[derive(Resource)]
struct SharedEvaluator<B: GeometryBackend + Send + Sync + 'static> {
    evaluator: Arc<Mutex<Evaluator<B>>>,
    tolerance: f64,
}

#[derive(Component)]
struct PendingEvaluation {
    task: Option<Task<Result<KernelMesh, String>>>,
    key: Option<(SubtreeHash, u64)>,
}

/// The Bevy plugin over a geometry backend.
pub struct LudifexPlugin<B: GeometryBackend + Clone + Send + Sync + 'static> {
    backend: B,
    tolerance: f64,
    lod: LodPolicy,
    gpu_occlusion_culling: bool,
    terrain: Option<TerrainGenerator>,
    logic: Arc<Mutex<LogicHost>>,
    process_logic: Option<Arc<Mutex<ProcessLogicHost>>>,
}

impl<B: GeometryBackend + Clone + Send + Sync + 'static> LudifexPlugin<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            tolerance: 0.01,
            lod: LodPolicy::new(32.0, 0.01),
            gpu_occlusion_culling: false,
            terrain: None,
            logic: Arc::new(Mutex::new(LogicHost::new())),
            process_logic: None,
        }
    }

    pub fn with_tolerance(mut self, tolerance: f64) -> Self {
        self.tolerance = tolerance;
        self.lod.near_tolerance = tolerance;
        self
    }

    pub fn with_lod(mut self, lod: LodPolicy) -> Self {
        self.lod = lod;
        self
    }

    pub fn with_gpu_occlusion_culling(mut self, enabled: bool) -> Self {
        self.gpu_occlusion_culling = enabled;
        self
    }

    pub fn with_terrain(mut self, terrain: TerrainGenerator) -> Self {
        self.terrain = Some(terrain);
        self
    }

    pub fn with_logic(mut self, logic: LogicHost) -> Self {
        self.logic = Arc::new(Mutex::new(logic));
        self
    }

    /// Installs an induction-style resident stdio child logic host; it is
    /// ticked in the same Emit stage as the Wasm host and its command
    /// envelopes go through the same authority check.
    pub fn with_process_logic(mut self, host: ProcessLogicHost) -> Self {
        self.process_logic = Some(Arc::new(Mutex::new(host)));
        self
    }
}

impl<B: GeometryBackend + Clone + Send + Sync + 'static> Plugin for LudifexPlugin<B> {
    fn build(&self, app: &mut App) {
        configure_kernel_schedule(app);
        if let Some(host) = &self.process_logic {
            app.insert_resource(LudifexProcessLogic(Arc::clone(host)));
        }
        app.add_message::<LudifexEdit>()
            .add_message::<LudifexPreview>()
            .add_message::<LudifexTool>()
            .add_message::<MouseMotion>()
            .add_message::<MouseWheel>()
            .add_message::<vocabulary::DomainEvent>()
            .init_resource::<LudifexWorld>()
            .init_resource::<CommandOut<Envelope>>()
            .init_resource::<Assets<BevyMesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(Snapshot::new(LudifexSnapshot::default()))
            .insert_resource(LudifexLogic(Arc::clone(&self.logic)))
            .init_resource::<ChunkVisibility>()
            .init_resource::<ChunkStreaming>()
            .init_resource::<TerrainStreaming>()
            .init_resource::<StreamingFocus>()
            .init_resource::<PlayerInput>()
            .init_resource::<PlayerLocomotion>()
            .init_resource::<LudifexAction>()
            .init_resource::<LudifexInputMap>()
            .init_resource::<LudifexCamera>()
            .init_resource::<ClickMoveTarget>()
            .init_resource::<CharacterMoveOrders>()
            .init_resource::<LudifexStats>()
            .init_resource::<LudifexObstacles>()
            .init_resource::<LudifexCharacters>()
            .init_resource::<SculptTool>()
            .init_resource::<TerrainSculptMode>()
            .init_resource::<LudifexConsole>()
            .init_resource::<LudifexRenderSettings>()
            .init_resource::<LudifexInputCapture>()
            .init_resource::<LudifexPointerMode>()
            .init_resource::<LudifexModes>()
            .init_resource::<stream::RawInputQueue>()
            .init_resource::<stream::CommandInputQueue>()
            .init_resource::<stream::PendingInput>()
            .init_resource::<stream::StreamOutbox>()
            .init_resource::<stream::LudifexStream>()
            .init_resource::<HeightMapAssets>()
            .insert_resource(WorldTerrain(self.terrain))
            .init_resource::<ChunkStreamAssets>()
            .init_resource::<SharedMeshCache>()
            .insert_resource(GpuOcclusionCulling(self.gpu_occlusion_culling))
            .insert_resource(LudifexLodPolicy(self.lod))
            .insert_resource(SharedEvaluator {
                evaluator: Arc::new(Mutex::new(Evaluator::new(self.backend.clone(), 256))),
                tolerance: self.tolerance,
            })
            .add_systems(FixedUpdate, tick_logic.in_set(LudifexSet::Emit))
            .add_systems(
                FixedUpdate,
                stream::stream_tick
                    .after(LudifexSet::Emit)
                    .before(LudifexSet::Apply),
            )
            .add_systems(FixedUpdate, apply_commands.in_set(LudifexSet::Apply))
            .add_systems(FixedUpdate, publish_snapshot.in_set(LudifexSet::Publish))
            .add_systems(
                Update,
                (
                    (stream::stream_bridge, stream::commit_stream_input).chain(),
                    apply_mode_preset,
                    stream::collect_raw_input_events,
                    apply_wheel_zoom,
                    drive_topdown_camera,
                    select_sculpt_mode,
                    apply_voxel_picking,
                    apply_sculpt_picking,
                    generate_terrain_around_view,
                    sync_chunk_streaming,
                    sync_heightmap_streaming,
                    update_chunk_visibility,
                    apply_edits::<B>,
                    apply_previews::<B>,
                    apply_tools::<B>,
                    poll_evaluations,
                    sync_chunk_colliders,
                    sync_heightmap_colliders,
                    install_gpu_occlusion_culling,
                )
                    .chain(),
            );
    }
}

/// Emit: tick every logic extension against the last published snapshot and
/// push the emitted command envelopes into the kernel outbox.
fn tick_logic(
    tick: Res<Tick>,
    logic: Res<LudifexLogic>,
    process: Option<Res<LudifexProcessLogic>>,
    snapshot: Res<Snapshot<LudifexSnapshot>>,
    mut out: ResMut<CommandOut<Envelope>>,
) {
    let next = tick.next();
    let bytes = postcard::to_stdvec(snapshot.get()).unwrap_or_default();
    let Ok(mut host) = logic.0.lock() else {
        warn!("ludifex logic host lock is poisoned");
        return;
    };
    let report = host.tick(next.0, &bytes);
    for error in &report.errors {
        warn!(%error, "ludifex logic extension error");
    }
    for envelope in report.commands {
        out.emit(envelope);
    }
    drop(host);
    if let Some(process) = process {
        let Ok(mut host) = process.0.lock() else {
            warn!("ludifex child logic host lock is poisoned");
            return;
        };
        let report = host.tick(next.0, &bytes);
        for error in &report.errors {
            warn!(%error, "ludifex child extension error");
        }
        for envelope in report.commands {
            out.emit(envelope);
        }
    }
}

/// Apply: run the write-domain authority check for every emitted envelope and
/// apply the commands through the one mutation path.
fn apply_commands(mut world: ResMut<LudifexWorld>, mut out: ResMut<CommandOut<Envelope>>) {
    for envelope in out.take() {
        if let Err(error) = apply_from(&mut world.0, envelope.issuer, envelope.command) {
            warn!(%error, "ludifex command refused");
        }
    }
}

/// Publish: replace the read-only snapshot modules and logic extensions read.
fn publish_snapshot(
    world: Res<LudifexWorld>,
    tick: Res<Tick>,
    mut snapshot: ResMut<Snapshot<LudifexSnapshot>>,
) {
    let state = LudifexSnapshot {
        trees: world.0.forest().iter().map(|(id, _)| *id).collect(),
        journal_len: world.0.journal().len(),
    };
    snapshot.publish(state, *tick);
}

fn apply_edits<B: GeometryBackend + Send + Sync + 'static>(
    mut edits: MessageReader<LudifexEdit>,
    mut world: ResMut<LudifexWorld>,
    shared: Res<SharedEvaluator<B>>,
    nodes: Query<(Entity, &LudifexNode)>,
    previews: Query<Entity, With<LudifexPreview>>,
    mut commands: Commands,
) {
    for edit in edits.read() {
        if let Err(error) = apply(&mut world.0, edit.command.clone()) {
            warn!(%error, "ludifex edit refused");
            continue;
        }
        // A settled drag replaces its preview with the committed node's final mesh.
        for entity in &previews {
            commands.entity(entity).despawn();
        }
        let Some(tree) = world.0.tree(edit.tree) else {
            continue;
        };
        let op = tree.dag().node(edit.node).map(|node| node.op().clone());
        let existing = nodes
            .iter()
            .find(|(_, marker)| marker.tree == edit.tree && marker.node == edit.node)
            .map(|(entity, _)| entity);

        if matches!(op, Some(Op::Decor(_))) {
            let parent = existing.unwrap_or_else(|| {
                commands
                    .spawn(LudifexNode {
                        tree: edit.tree,
                        node: edit.node,
                    })
                    .id()
            });
            // A decoration is a child on its anchor transform and has no collider.
            commands.spawn((ChildOf(parent), Transform::default()));
            continue;
        }

        let dag = tree.dag().clone();
        let hash = tree.dag().node(edit.node).map(|node| node.hash());
        let evaluator = Arc::clone(&shared.evaluator);
        let tolerance = shared.tolerance;
        let root = edit.node;
        let task = AsyncComputeTaskPool::get_or_init(TaskPool::default).spawn(async move {
            let mut evaluator = evaluator.lock().expect("evaluator lock");
            evaluator
                .mesh(&dag, root, Tessellation::Final(tolerance))
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "no mesh for this node".to_string())
        });
        let entity = existing.unwrap_or_else(|| {
            commands
                .spawn(LudifexNode {
                    tree: edit.tree,
                    node: edit.node,
                })
                .id()
        });
        commands.entity(entity).insert(PendingEvaluation {
            task: Some(task),
            key: hash.map(|hash| (hash, tolerance.to_bits())),
        });
    }
}

/// Drag preview: evaluate the command against a flushed copy of the world and
/// spawn or replace the preview entity. The copy is discarded, so no command,
/// chunk delta or journal row is written.
fn apply_previews<B: GeometryBackend + Send + Sync + 'static>(
    mut previews: MessageReader<LudifexPreview>,
    world: Res<LudifexWorld>,
    shared: Res<SharedEvaluator<B>>,
    existing: Query<Entity, With<LudifexPreview>>,
    mut assets: EvalAssets,
    mut commands: Commands,
) {
    for preview in previews.read() {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        let mut draft = world.0.clone();
        let node = match apply(&mut draft, preview.command.clone()) {
            Ok(
                CommandOutcome::Root(node)
                | CommandOutcome::Edited(node)
                | CommandOutcome::Cut(node)
                | CommandOutcome::Attached(node)
                | CommandOutcome::Decorated(node),
            ) => node,
            Ok(_) => continue,
            Err(error) => {
                warn!(%error, "ludifex preview refused");
                continue;
            }
        };
        let Some(tree) = draft.tree(preview.tree) else {
            continue;
        };
        let dag = tree.dag().clone();
        let hash = tree.dag().node(node).map(|n| n.hash());
        let mesh = {
            let mut evaluator = shared.evaluator.lock().expect("evaluator lock");
            evaluator.mesh(&dag, node, preview.tolerance)
        };
        match mesh {
            Ok(Some(mesh)) => {
                let handle = match hash {
                    Some(hash) => shared_mesh_handle(
                        &mut assets.cache,
                        &mut assets.meshes,
                        (hash, preview.tolerance.tolerance().to_bits()),
                        &mesh,
                    ),
                    None => assets.meshes.add(to_bevy_mesh(&mesh)),
                };
                let material = assets.materials.add(StandardMaterial::default());
                commands.spawn((
                    preview.clone(),
                    Mesh3d(handle),
                    MeshMaterial3d(material),
                    Transform::default(),
                ));
            }
            Ok(None) => {}
            Err(error) => warn!(%error, "ludifex preview evaluation failed"),
        }
    }
}

fn poll_evaluations(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut PendingEvaluation)>,
    mut assets: EvalAssets,
    mut world: ResMut<LudifexWorld>,
    visibility: Res<ChunkVisibility>,
    chunks: Query<(Entity, &LudifexChunk)>,
) {
    for (entity, mut evaluation) in &mut pending {
        if !evaluation
            .task
            .as_ref()
            .is_some_and(|task| task.is_finished())
        {
            continue;
        }
        let task = evaluation.task.take().expect("task is present");
        let key = evaluation.key;
        let result = block_on(task);
        commands.entity(entity).remove::<PendingEvaluation>();
        match result {
            Ok(mesh) => {
                let handle = match key {
                    Some(key) => {
                        shared_mesh_handle(&mut assets.cache, &mut assets.meshes, key, &mesh)
                    }
                    None => assets.meshes.add(to_bevy_mesh(&mesh)),
                };
                let material = assets.materials.add(StandardMaterial::default());
                commands
                    .entity(entity)
                    .insert((Mesh3d(handle), MeshMaterial3d(material)));
                let mut rebuilt = RebuiltChunks::default();
                let mesh_for_chunks = mesh.clone();
                let voxel_chunks: BTreeSet<ChunkId> =
                    world.0.voxel_chunks().map(|(chunk, _)| chunk).collect();
                let heightmap_chunks: BTreeSet<ChunkId> = world
                    .0
                    .heightmap()
                    .map(|map| map.chunk_ids().into_iter().collect())
                    .unwrap_or_default();
                world.0.rebuild_dirty_if(
                    &mut rebuilt,
                    |_| mesh_for_chunks.clone(),
                    |chunk| {
                        visibility.is_visible(chunk)
                            && !voxel_chunks.contains(&chunk)
                            && !heightmap_chunks.contains(&chunk)
                    },
                );
                for (chunk, chunk_mesh) in rebuilt.0 {
                    let Some(collider) = to_collider(&chunk_mesh) else {
                        continue;
                    };
                    for (chunk_entity, marker) in &chunks {
                        if marker.chunk == chunk {
                            commands.entity(chunk_entity).insert(collider.clone());
                        }
                    }
                }
            }
            Err(error) => warn!(%error, "ludifex evaluation failed"),
        }
    }
}

fn shared_mesh_handle(
    cache: &mut SharedMeshCache,
    meshes: &mut Assets<BevyMesh>,
    key: (SubtreeHash, u64),
    mesh: &KernelMesh,
) -> Handle<BevyMesh> {
    if let Some(handle) = cache.handles.get(&key) {
        return handle.clone();
    }
    let handle = meshes.add(to_bevy_mesh(mesh));
    cache.handles.insert(key, handle.clone());
    handle
}

/// CPU chunk visibility pass: flood-fill from the camera's chunk, clip by
/// distance, then reflect the result on every chunk entity's `Visibility`.
fn update_chunk_visibility(
    mut view: ResMut<ChunkVisibility>,
    mut commands: Commands,
    mut chunks: Query<(Entity, &LudifexChunk, Option<&mut Visibility>)>,
) {
    let checked = chunks.iter().count();
    view.checked = checked;
    let visible: BTreeSet<ChunkId> = if let Some(origin) = view.origin {
        let origin_chunk = chunk_of_point(origin);
        let candidates = visible_chunks(origin_chunk, view.radius_chunks, &view.occluders);
        let mut visible = BTreeSet::new();
        for chunk in candidates {
            if view.max_distance <= 0.0 || chunk_distance(origin, chunk) <= view.max_distance {
                visible.insert(chunk);
            }
        }
        visible
    } else {
        chunks.iter().map(|(_, chunk, _)| chunk.chunk).collect()
    };

    for (entity, chunk, visibility) in &mut chunks {
        let desired = if visible.contains(&chunk.chunk) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(mut visibility) = visibility {
            if *visibility != desired {
                *visibility = desired;
            }
        } else {
            commands.entity(entity).insert(desired);
        }
    }
    view.visible = visible;
}

/// Generates terrain chunks around the view origin when a terrain generator
/// is installed; existing chunks (including player edits) are left untouched.
fn generate_terrain_around_view(
    mut world: ResMut<LudifexWorld>,
    view: Res<ChunkVisibility>,
    streaming: Res<ChunkStreaming>,
    terrain: Res<WorldTerrain>,
) {
    let (Some(generator), Some(origin)) = (terrain.0, view.origin) else {
        return;
    };
    let origin_chunk = chunk_of_point(origin);
    generator.ensure_around(&mut world.0, origin_chunk, streaming.load_radius_chunks);
}

/// Applies wheel zoom to the camera; the wheel as action input (leg actions)
/// is normalised by the fixed-tick stream (`PlayerInput.wheel_steps`).
fn apply_wheel_zoom(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut wheel: MessageReader<MouseWheel>,
    capture: Option<Res<LudifexInputCapture>>,
    action: Option<Res<LudifexAction>>,
    mut camera: ResMut<LudifexCamera>,
) {
    let mut scroll = 0.0f32;
    for event in wheel.read() {
        scroll += match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 60.0,
        };
    }
    let alt = keys
        .as_ref()
        .is_some_and(|keys| keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight));
    if camera.rig == CameraRig::TopDown {
        // Observer camera: Alt+wheel zooms (also while build mode raises input
        // capture); plain wheel stays gameplay/build input.
        if alt {
            apply_zoom(&mut camera, scroll);
        }
        return;
    }
    if capture.is_some_and(|capture| capture.0) {
        return;
    }
    // The wheel is first-class: an active combat action owns it for steering
    // instead of letting the same scroll zoom the camera.
    if action.as_ref().is_some_and(|action| action.owns_wheel()) {
        return;
    }
    apply_zoom(&mut camera, scroll);
}

/// Top-down camera controls (Command/Observer): wheel height is handled by
/// `read_mouse_wheel`/`apply_zoom`; WASD pans the Command focus and right-drag
/// adjusts the pitch angle in both top-down modes.
fn drive_topdown_camera(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    _buttons: Option<Res<ButtonInput<MouseButton>>>,
    mut motion: MessageReader<MouseMotion>,
    capture: Option<Res<LudifexInputCapture>>,
    time: Option<Res<Time>>,
    mut camera: ResMut<LudifexCamera>,
) {
    let motions: Vec<MouseMotion> = motion.read().copied().collect();
    if camera.rig != CameraRig::TopDown {
        return;
    }
    let alt = keys
        .as_ref()
        .is_some_and(|keys| keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight));
    if alt {
        // Alt+mouse rotates the Observer orbit (also in build mode); the
        // camera resource is module-local state, never a stream event.
        let mut delta = Vec2::ZERO;
        for motion in motions {
            delta += motion.delta;
        }
        apply_topdown_rotate(&mut camera, delta);
        return;
    }
    if capture.is_some_and(|capture| capture.0) {
        return;
    }
    let dt = time
        .map(|time| time.delta_secs())
        .unwrap_or(0.016)
        .clamp(0.0, 0.1);
    if !camera.topdown_follow
        && let Some(keys) = keys.as_ref()
    {
        let mut direction = Vec2::ZERO;
        if keys.pressed(KeyCode::KeyW) {
            direction.y -= 1.0;
        }
        if keys.pressed(KeyCode::KeyS) {
            direction.y += 1.0;
        }
        if keys.pressed(KeyCode::KeyA) {
            direction.x -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) {
            direction.x += 1.0;
        }
        if direction.length_squared() > 0.0 {
            let direction = direction.normalize();
            let speed = (camera.topdown_height() * 0.9).max(8.0);
            camera.topdown_focus[0] += direction.x * speed * dt;
            camera.topdown_focus[1] += direction.y * speed * dt;
        }
    }
}

/// Left click digs the picked voxel, right click places a voxel on the face
/// next to the picked voxel. The ray starts at the player transform.
fn apply_voxel_picking(
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    capture: Option<Res<LudifexInputCapture>>,
    camera: Option<Res<LudifexCamera>>,
    map: Res<LudifexInputMap>,
    players: Query<&Transform, With<LudifexPlayer>>,
    mut world: ResMut<LudifexWorld>,
) {
    if capture.is_some_and(|capture| capture.0) {
        return;
    }
    // Command/Observer and the editor cursor modes reserve the primary mouse button
    // for selection, click-to-move or UI; voxel tools stay off there.
    if camera.is_some_and(|camera| camera.control != ControlMode::Embodied) {
        return;
    }
    let Some(buttons) = buttons else {
        return;
    };
    let dig = buttons.just_pressed(map.dig);
    let place = buttons.just_pressed(map.place);
    if !dig && !place {
        return;
    }
    let Some(transform) = players.iter().next() else {
        return;
    };
    let origin = [
        transform.translation.x as f64,
        transform.translation.y as f64,
        transform.translation.z as f64,
    ];
    let forward = transform.rotation * Vec3::NEG_Z;
    let direction = [forward.x as f64, forward.y as f64, forward.z as f64];
    let Some(hit) = world.0.raycast_voxel(origin, direction, map.reach) else {
        return;
    };
    if dig {
        if let Err(error) = apply(
            &mut world.0,
            Command::SetVoxel {
                chunk: hit.chunk,
                at: hit.at,
                solid: false,
            },
        ) {
            warn!(%error, "ludifex dig refused");
        }
    } else if place && hit.normal != [0, 0, 0] {
        let adjacent = [
            hit.world[0] + i64::from(hit.normal[0]),
            hit.world[1] + i64::from(hit.normal[1]),
            hit.world[2] + i64::from(hit.normal[2]),
        ];
        let Some((chunk, at)) = world.0.voxel_location(adjacent) else {
            return;
        };
        if let Err(error) = apply(
            &mut world.0,
            Command::SetVoxel {
                chunk,
                at,
                solid: true,
            },
        ) {
            warn!(%error, "ludifex place refused");
        }
    }
}

/// Keys 1-4 select Raise / Lower / Smooth / Flatten sculpt brush modes.
fn select_sculpt_mode(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    capture: Option<Res<LudifexInputCapture>>,
    mut tool: ResMut<SculptTool>,
) {
    if capture.is_some_and(|capture| capture.0) {
        return;
    }
    let Some(keys) = keys else {
        return;
    };
    if keys.just_pressed(KeyCode::Digit1) {
        tool.mode = SculptMode::Raise;
    } else if keys.just_pressed(KeyCode::Digit2) {
        tool.mode = SculptMode::Lower;
    } else if keys.just_pressed(KeyCode::Digit3) {
        tool.mode = SculptMode::Smooth;
    } else if keys.just_pressed(KeyCode::Digit4) {
        tool.mode = SculptMode::Flatten;
    }
}

/// Left click sculpts the heightfield under the crosshair with the selected
/// brush; right click lowers. Voxel tools are a separate object/tool set and
/// only touch voxel chunks.
fn apply_sculpt_picking(
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    capture: Option<Res<LudifexInputCapture>>,
    camera: Option<Res<LudifexCamera>>,
    armed: Option<Res<TerrainSculptMode>>,
    tool: Res<SculptTool>,
    players: Query<&Transform, With<LudifexPlayer>>,
    mut world: ResMut<LudifexWorld>,
) {
    if capture.is_some_and(|capture| capture.0) {
        return;
    }
    // Default pointer actions never sculpt: terrain editing is an explicit
    // mode (`Ctrl-b`), so the brush must be armed first.
    if !armed.is_some_and(|armed| armed.0) {
        return;
    }
    let Some(buttons) = buttons else {
        return;
    };
    // In Command/Observer (and the top-down rig) the mouse drives selection, panning
    // and click orders; terrain picking brushes stay off (console `sculpt`
    // still edits terrain). Direct-control modes keep LMB/RMB brushes.
    if camera.as_ref().is_some_and(|camera| {
        camera.control == ControlMode::Command || camera.rig == CameraRig::TopDown
    }) {
        return;
    }
    let apply_tool = buttons.just_pressed(MouseButton::Left);
    let lower = buttons.just_pressed(MouseButton::Right);
    if !apply_tool && !lower {
        return;
    }
    if world.0.heightmap().is_none() {
        return;
    }
    let Some(transform) = players.iter().next() else {
        return;
    };
    let origin = [
        transform.translation.x,
        transform.translation.y,
        transform.translation.z,
    ];
    let forward = transform.rotation * Vec3::NEG_Z;
    let direction = [forward.x, forward.y, forward.z];
    let Some(hit) = world
        .0
        .heightmap()
        .and_then(|map| map.raycast(origin, direction, 48.0))
    else {
        return;
    };
    let mode = if lower { SculptMode::Lower } else { tool.mode };
    if let Err(error) = apply(
        &mut world.0,
        Command::SculptTerrain {
            center: [hit[0] as f64, hit[2] as f64],
            radius: tool.radius,
            strength: tool.strength,
            mode,
        },
    ) {
        warn!(%error, "ludifex sculpt refused");
    }
}

/// Translates gameplay tools into world commands. A cut evaluates the cut node
/// on the async pool like an edit; voxel edits dirty the chunk for streaming
/// and collider rebuilds; placement writes the placement record and journal.
fn apply_tools<B: GeometryBackend + Send + Sync + 'static>(
    mut tools: MessageReader<LudifexTool>,
    mut world: ResMut<LudifexWorld>,
    shared: Res<SharedEvaluator<B>>,
    nodes: Query<(Entity, &LudifexNode)>,
    previews: Query<Entity, With<LudifexPreview>>,
    mut commands: Commands,
) {
    for tool in tools.read() {
        let (command, tree) = match tool {
            LudifexTool::Place {
                tree,
                item,
                target,
                anchor,
                transform,
                strength,
            } => (
                Command::Attach {
                    tree: *tree,
                    item: *item,
                    target: *target,
                    anchor: anchor.clone(),
                    transform: *transform,
                    strength: *strength,
                },
                Some(*tree),
            ),
            LudifexTool::Cut {
                tree,
                target,
                region,
            } => (
                Command::CutRegion {
                    tree: *tree,
                    target: *target,
                    region: *region,
                },
                Some(*tree),
            ),
            LudifexTool::Voxel { chunk, at, solid } => (
                Command::SetVoxel {
                    chunk: *chunk,
                    at: *at,
                    solid: *solid,
                },
                None,
            ),
            LudifexTool::Sculpt {
                center,
                radius,
                strength,
                mode,
            } => (
                Command::SculptTerrain {
                    center: *center,
                    radius: *radius,
                    strength: *strength,
                    mode: *mode,
                },
                None,
            ),
        };
        let outcome = match apply(&mut world.0, command) {
            Ok(outcome) => outcome,
            Err(error) => {
                warn!(%error, "ludifex tool command refused");
                continue;
            }
        };
        let CommandOutcome::Cut(node) = outcome else {
            continue;
        };
        for entity in &previews {
            commands.entity(entity).despawn();
        }
        let Some(tree) = tree else {
            continue;
        };
        let Some(tree_ref) = world.0.tree(tree) else {
            continue;
        };
        let dag = tree_ref.dag().clone();
        let hash = tree_ref.dag().node(node).map(|n| n.hash());
        let evaluator = Arc::clone(&shared.evaluator);
        let tolerance = shared.tolerance;
        let task = AsyncComputeTaskPool::get_or_init(TaskPool::default).spawn(async move {
            let mut evaluator = evaluator.lock().expect("evaluator lock");
            evaluator
                .mesh(&dag, node, Tessellation::Final(tolerance))
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "no mesh for this node".to_string())
        });
        let existing = nodes
            .iter()
            .find(|(_, marker)| marker.tree == tree && marker.node == node)
            .map(|(entity, _)| entity);
        let entity = existing.unwrap_or_else(|| commands.spawn(LudifexNode { tree, node }).id());
        commands.entity(entity).insert(PendingEvaluation {
            task: Some(task),
            key: hash.map(|hash| (hash, tolerance.to_bits())),
        });
    }
}

/// Spawns, updates and unloads chunk entities for world voxel chunks around
/// the view origin. Full chunks carry the greedy mesh; chunks beyond
/// `lod_distance` carry the merged HLOD box proxy. Unload removes the scene
/// entity only; the world's voxel content stays.
fn sync_chunk_streaming(
    mut commands: Commands,
    world: Res<LudifexWorld>,
    streaming: Res<ChunkStreaming>,
    view: Res<ChunkVisibility>,
    mut assets: StreamAssets,
    existing: Query<(Entity, &StreamedChunk)>,
) {
    let mut desired: BTreeMap<ChunkId, (ChunkLodTier, u64)> = BTreeMap::new();
    for (chunk, voxels) in world.0.voxel_chunks() {
        let tier = if let Some(origin) = view.origin {
            let origin_chunk = chunk_of_point(origin);
            let in_radius =
                visible_chunks(origin_chunk, streaming.load_radius_chunks, &BTreeSet::new())
                    .contains(&chunk);
            let distance = chunk_distance(origin, chunk);
            if !in_radius || distance > streaming.unload_distance {
                continue;
            }
            if distance > streaming.lod_distance {
                ChunkLodTier::Proxy
            } else {
                ChunkLodTier::Full
            }
        } else {
            ChunkLodTier::Full
        };
        desired.insert(chunk, (tier, chunk_version(voxels)));
    }

    for (entity, streamed) in &existing {
        if !desired.contains_key(&streamed.chunk) {
            commands.entity(entity).despawn();
        }
    }

    for (chunk, (tier, version)) in desired {
        let Some(voxels) = world.0.chunk_voxels(chunk) else {
            continue;
        };
        let current = existing
            .iter()
            .find(|(_, streamed)| streamed.chunk == chunk);
        if let Some((_, streamed)) = current
            && streamed.tier == tier
            && streamed.version == version
        {
            continue;
        }
        let key = (chunk, version, tier);
        let handle = if let Some(handle) = assets.chunk_assets.handles.get(&key) {
            handle.clone()
        } else {
            let mesh = match tier {
                ChunkLodTier::Full => voxels.greedy_mesh(streaming.voxel_size),
                ChunkLodTier::Proxy => {
                    let bounds = voxels.bounds(streaming.voxel_size);
                    hlod_proxy_mesh(&[bounds])
                }
            };
            let handle = assets.meshes.add(to_bevy_mesh_stylized(&mesh));
            assets.chunk_assets.handles.insert(key, handle.clone());
            handle
        };
        let material = match &assets.chunk_assets.material {
            Some(material) => material.clone(),
            None => {
                let material = assets.materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    metallic: 0.0,
                    perceptual_roughness: 1.0,
                    reflectance: 0.0,
                    ..default()
                });
                assets.chunk_assets.material = Some(material.clone());
                material
            }
        };
        let origin = chunk_origin(chunk);
        let transform = Transform::from_xyz(origin[0] as f32, origin[1] as f32, origin[2] as f32);
        let marker = StreamedChunk {
            chunk,
            tier,
            version,
        };
        if let Some((entity, _)) = current {
            commands.entity(entity).insert((
                marker,
                Mesh3d(handle),
                MeshMaterial3d(material),
                transform,
            ));
        } else {
            commands.spawn((
                LudifexChunk { chunk },
                marker,
                Mesh3d(handle),
                MeshMaterial3d(material),
                transform,
                Visibility::Inherited,
            ));
        }
    }
}

/// Rebuilds colliders for visible dirty voxel chunks from their greedy mesh;
/// hidden chunks stay dirty (the world's `rebuild_dirty_if` re-queues them).
fn sync_chunk_colliders(
    mut commands: Commands,
    mut world: ResMut<LudifexWorld>,
    visibility: Res<ChunkVisibility>,
    streaming: Res<ChunkStreaming>,
    chunks: Query<(Entity, &LudifexChunk)>,
) {
    let dirty = world.0.dirty_chunks();
    let meshes: BTreeMap<ChunkId, KernelMesh> = dirty
        .iter()
        .filter_map(|&chunk| {
            world
                .0
                .chunk_voxels(chunk)
                .map(|voxels| (chunk, voxels.greedy_mesh(streaming.voxel_size)))
        })
        .collect();
    let mut rebuilt = RebuiltChunks::default();
    world.0.rebuild_dirty_if(
        &mut rebuilt,
        |chunk| {
            meshes
                .get(&chunk)
                .cloned()
                .expect("included chunk has a greedy mesh")
        },
        |chunk| visibility.is_visible(chunk) && meshes.contains_key(&chunk),
    );
    for (chunk, mesh) in rebuilt.0 {
        let Some(collider) = to_collider(&mesh) else {
            continue;
        };
        for (entity, marker) in &chunks {
            if marker.chunk == chunk {
                commands.entity(entity).insert(collider.clone());
            }
        }
    }
}

/// A heightmap chunk mesh generated asynchronously on the compute task pool.
struct PendingHeightmapTask {
    task: Task<(ChunkId, u64, Option<TerrainMesh>, Option<Collider>)>,
}

/// Streams heightfield terrain chunks as grid meshes with vertex colours.
///
/// Chunk mesh generation runs on the async compute task pool and no fixed
/// number of chunks is loaded per frame: tasks are scheduled as workers allow
/// and finished meshes are uploaded under a small frame time budget. The
/// player-centred radius controls which chunks are requested; pending tasks
/// are dropped when the player moves away or the heightmap version changes.
#[allow(clippy::too_many_arguments)]
fn sync_heightmap_streaming(
    mut commands: Commands,
    world: Res<LudifexWorld>,
    streaming: Res<TerrainStreaming>,
    visibility: Res<ChunkVisibility>,
    streaming_focus: Res<StreamingFocus>,
    mut assets: TerrainAssets,
    existing: Query<(Entity, &StreamedTerrainChunk)>,
    mut pending: Local<HashMap<ChunkId, PendingHeightmapTask>>,
    mut map_cache: Local<Option<(u64, Arc<HeightMap>)>>,
) {
    let Some(map) = world.0.heightmap() else {
        for (entity, _) in &existing {
            commands.entity(entity).despawn();
        }
        pending.clear();
        return;
    };
    let version = map.version;
    if map_cache.as_ref().map(|(cached, _)| *cached) != Some(version) {
        pending.clear();
        *map_cache = Some((version, Arc::new(map.clone())));
    }
    let map_arc = Arc::clone(&map_cache.as_ref().expect("heightmap cache initialized").1);
    let focus = visibility
        .culling_enabled()
        .then(|| visibility.origin)
        .flatten()
        .map(|origin| Vec2::new(origin[0] as f32, origin[2] as f32));
    let chunk_distance = |chunk: ChunkId| -> f32 {
        let Some(focus) = focus else {
            return 0.0;
        };
        let [x, _, z] = chunk_origin(chunk);
        (Vec2::new(x as f32 + 8.0, z as f32 + 8.0) - focus).length()
    };
    for (entity, streamed) in &existing {
        let keep = streaming_focus.chunks.contains(&streamed.chunk)
            || chunk_distance(streamed.chunk) <= streaming.keep_radius;
        if !map.contains_chunk(streamed.chunk) || !keep {
            commands.entity(entity).despawn();
        }
    }
    // Drop queued work that is no longer wanted.
    pending.retain(|chunk, _| {
        map.contains_chunk(*chunk)
            && (streaming_focus.chunks.contains(chunk)
                || chunk_distance(*chunk) <= streaming.keep_radius)
    });
    let material = match &assets.heightmap_assets.material {
        Some(material) => material.clone(),
        None => {
            let material = assets.materials.add(StandardMaterial {
                base_color: Color::WHITE,
                metallic: 0.0,
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                // Heightfield terrain is a single-sided sheet; render both
                // sides so steep/rotated viewing angles never punch holes.
                cull_mode: None,
                double_sided: true,
                ..default()
            });
            assets.heightmap_assets.material = Some(material.clone());
            material
        }
    };
    let mut current_version: BTreeSet<ChunkId> = existing
        .iter()
        .filter(|(_, streamed)| streamed.version == version)
        .map(|(_, streamed)| streamed.chunk)
        .collect();
    let upload_deadline = std::time::Instant::now() + std::time::Duration::from_millis(4);
    let finished: Vec<ChunkId> = pending
        .iter()
        .filter(|(_, task)| task.task.is_finished())
        .map(|(chunk, _)| *chunk)
        .collect();
    for chunk in finished {
        if std::time::Instant::now() >= upload_deadline {
            break;
        }
        let Some(task) = pending.remove(&chunk) else {
            continue;
        };
        let (finished_chunk, task_version, mesh, collider) = block_on(task.task);
        if task_version != version || !map.contains_chunk(finished_chunk) {
            continue;
        }
        let Some(mesh) = mesh else {
            continue;
        };
        let key = (finished_chunk, version);
        let handle = if let Some(handle) = assets.heightmap_assets.handles.get(&key) {
            handle.clone()
        } else {
            let handle = assets.meshes.add(to_bevy_mesh_terrain(&mesh));
            assets.heightmap_assets.handles.insert(key, handle.clone());
            handle
        };
        let origin = chunk_origin(finished_chunk);
        let transform = Transform::from_xyz(origin[0] as f32, 0.0, origin[2] as f32);
        let marker = StreamedTerrainChunk {
            chunk: finished_chunk,
            version,
        };
        if let Some((entity, _)) = existing
            .iter()
            .find(|(_, streamed)| streamed.chunk == finished_chunk)
        {
            let mut entity_commands = commands.entity(entity);
            entity_commands.insert((
                marker,
                Mesh3d(handle),
                MeshMaterial3d(material.clone()),
                transform,
            ));
            if let Some(collider) = collider {
                entity_commands.insert(collider);
            }
        } else {
            let mut entity_commands = commands.spawn((
                LudifexChunk {
                    chunk: finished_chunk,
                },
                marker,
                Mesh3d(handle),
                MeshMaterial3d(material.clone()),
                transform,
                Visibility::Inherited,
            ));
            if let Some(collider) = collider {
                entity_commands.insert(collider);
            }
        }
        current_version.insert(finished_chunk);
    }
    // Only inspect chunks around the focus (plus explicit streaming focus
    // chunks); scanning every chunk of a 2 km map every frame is wasteful.
    let candidates: Vec<ChunkId> = if let Some(focus) = focus {
        let cx = (focus.x / 16.0).floor() as i32;
        let cz = (focus.y / 16.0).floor() as i32;
        let reach = (streaming.load_radius / 16.0).ceil() as i32 + 1;
        let mut list = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let chunk = chunk_from_coords(cx + dx, cz + dz);
                if map.contains_chunk(chunk) {
                    list.push(chunk);
                }
            }
        }
        for chunk in &streaming_focus.chunks {
            if map.contains_chunk(*chunk) {
                list.push(*chunk);
            }
        }
        list
    } else {
        map.chunk_ids()
    };
    let mut wanted: Vec<(f32, ChunkId)> = candidates
        .into_iter()
        .filter(|chunk| !current_version.contains(chunk) && !pending.contains_key(chunk))
        .filter(|chunk| {
            streaming_focus.chunks.contains(chunk)
                || chunk_distance(*chunk) <= streaming.load_radius
        })
        .map(|chunk| (chunk_distance(chunk), chunk))
        .collect();
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
    wanted.dedup_by_key(|(_, chunk)| *chunk);
    let max_pending = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .saturating_mul(4)
        .max(8);
    for (_, chunk) in wanted {
        if pending.len() >= max_pending {
            break;
        }
        let map_for_task = Arc::clone(&map_arc);
        let task = AsyncComputeTaskPool::get_or_init(TaskPool::default).spawn(async move {
            let mesh = map_for_task.chunk_mesh(chunk);
            let collider = mesh
                .as_ref()
                .and_then(|terrain| to_collider(&terrain.to_kernel_mesh()));
            (chunk, version, mesh, collider)
        });
        pending.insert(chunk, PendingHeightmapTask { task });
    }
}

/// Rebuilds colliders for visible dirty heightfield chunks from their grid
/// mesh; hidden or dirty voxel chunks are left for the voxel path.
fn sync_heightmap_colliders(
    mut commands: Commands,
    mut world: ResMut<LudifexWorld>,
    visibility: Res<ChunkVisibility>,
    chunks: Query<(Entity, &LudifexChunk)>,
) {
    world.0.discard_heightmap_dirty_chunks();
    let dirty = world.0.dirty_chunks();
    let meshes: BTreeMap<ChunkId, KernelMesh> = {
        let Some(map) = world.0.heightmap() else {
            return;
        };
        // Only build meshes for visible dirty chunks. On the 2 km map the
        // heightmap covers ~16k chunks and set_heightmap marks them all dirty;
        // meshing invisible chunks every frame stalls the whole app.
        dirty
            .iter()
            .filter(|chunk| {
                visibility.is_visible(**chunk)
                    && map.contains_chunk(**chunk)
                    && world.0.chunk_voxels(**chunk).is_none()
            })
            .filter_map(|chunk| {
                map.chunk_mesh(*chunk)
                    .map(|mesh| (*chunk, mesh.to_kernel_mesh()))
            })
            .collect()
    };
    if meshes.is_empty() {
        return;
    }
    let mut rebuilt = RebuiltChunks::default();
    world.0.rebuild_dirty_if(
        &mut rebuilt,
        |chunk| {
            meshes
                .get(&chunk)
                .cloned()
                .expect("included height chunk has a mesh")
        },
        |chunk| visibility.is_visible(chunk) && meshes.contains_key(&chunk),
    );
    for (chunk, mesh) in rebuilt.0 {
        let Some(collider) = to_collider(&mesh) else {
            continue;
        };
        for (entity, marker) in &chunks {
            if marker.chunk == chunk {
                commands.entity(entity).insert(collider.clone());
            }
        }
    }
}

fn install_gpu_occlusion_culling(
    enabled: Res<GpuOcclusionCulling>,
    cameras: Query<Entity, (With<Camera3d>, Without<OcclusionCulling>)>,
    mut commands: Commands,
) {
    if !enabled.0 {
        return;
    }
    for entity in &cameras {
        commands
            .entity(entity)
            .insert((DepthPrepass, OcclusionCulling));
    }
}

#[derive(Default)]
struct RebuiltChunks(Vec<(ChunkId, KernelMesh)>);

impl ColliderSink for RebuiltChunks {
    fn rebuild(&mut self, chunk: ChunkId, mesh: &KernelMesh) {
        self.0.push((chunk, mesh.clone()));
    }
}

fn to_bevy_mesh(mesh: &KernelMesh) -> BevyMesh {
    let mut bevy = BevyMesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    if !mesh.positions.is_empty() {
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_POSITION,
            VertexAttributeValues::Float32x3(mesh.positions.clone()),
        );
        let normals = compute_normals(&mesh.positions, &mesh.indices);
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_NORMAL,
            VertexAttributeValues::Float32x3(normals),
        );
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_UV_0,
            VertexAttributeValues::Float32x2(vec![[0.0, 0.0]; mesh.positions.len()]),
        );
        bevy.insert_indices(Indices::U32(
            mesh.indices.iter().flatten().copied().collect(),
        ));
    }
    bevy
}

fn compute_normals(positions: &[[f32; 3]], indices: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut normals = vec![[0.0f32; 3]; positions.len()];
    for triangle in indices {
        let p0 = Vec3::from_array(positions[triangle[0] as usize]);
        let p1 = Vec3::from_array(positions[triangle[1] as usize]);
        let p2 = Vec3::from_array(positions[triangle[2] as usize]);
        let face = (p1 - p0).cross(p2 - p0);
        for vertex in triangle {
            let index = *vertex as usize;
            if let Some(normal) = normals.get_mut(index) {
                let sum = Vec3::from_array(*normal) + face;
                *normal = sum.to_array();
            }
        }
    }
    for normal in &mut normals {
        let vector = Vec3::from_array(*normal);
        let length = vector.length();
        *normal = if length > 1e-12 {
            (vector / length).to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
    normals
}

/// Stylized terrain colour: vertex-coloured grass tops, earth and rock cliffs,
/// with a little height variation for a hand-painted look.
fn terrain_vertex_color(position: [f32; 3], normal: [f32; 3]) -> [f32; 4] {
    let y = position[1];
    let jitter = {
        let h = (position[0].floor() as i32).wrapping_mul(374_761_393)
            ^ (position[2].floor() as i32).wrapping_mul(668_265_263)
            ^ (position[1].floor() as i32).wrapping_mul(2_147_483_647);
        (h.unsigned_abs() % 1000) as f32 / 1000.0 * 0.08 - 0.04
    };
    let srgb_to_linear = |channel: f32| -> f32 {
        let c = channel.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let return_color = |r: f32, g: f32, b: f32| -> [f32; 4] {
        [
            srgb_to_linear(r + jitter),
            srgb_to_linear(g + jitter),
            srgb_to_linear(b + jitter),
            1.0,
        ]
    };
    if normal[1] > 0.5 {
        if y < 5.0 {
            return_color(0.84, 0.74, 0.48)
        } else if y > 13.0 {
            let t = ((y - 13.0) / 4.0).clamp(0.0, 1.0);
            return_color(0.36 + 0.26 * t, 0.56 + 0.08 * t, 0.30 + 0.28 * t)
        } else {
            let t = ((y - 5.0) / 8.0).clamp(0.0, 1.0);
            return_color(0.46 - 0.16 * t, 0.68 - 0.14 * t, 0.28 - 0.04 * t)
        }
    } else if normal[1] < -0.5 {
        return_color(0.24, 0.19, 0.14)
    } else {
        let t = (y / 11.0).clamp(0.0, 1.0);
        return_color(0.44 + 0.10 * t, 0.34 + 0.14 * t, 0.23 + 0.18 * t)
    }
}

fn to_bevy_mesh_stylized(mesh: &KernelMesh) -> BevyMesh {
    let mut bevy = to_bevy_mesh(mesh);
    if !mesh.positions.is_empty() {
        let normals = compute_normals(&mesh.positions, &mesh.indices);
        let colors: Vec<[f32; 4]> = mesh
            .positions
            .iter()
            .zip(normals)
            .map(|(position, normal)| terrain_vertex_color(*position, normal))
            .collect();
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_COLOR,
            VertexAttributeValues::Float32x4(colors),
        );
    }
    bevy
}

fn srgb_to_linear(channel: f32) -> f32 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_bevy_mesh_terrain(mesh: &TerrainMesh) -> BevyMesh {
    let mut bevy = BevyMesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    if !mesh.positions.is_empty() {
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_POSITION,
            VertexAttributeValues::Float32x3(mesh.positions.clone()),
        );
        let normals = compute_normals(&mesh.positions, &mesh.indices);
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_NORMAL,
            VertexAttributeValues::Float32x3(normals),
        );
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_UV_0,
            VertexAttributeValues::Float32x2(vec![[0.0, 0.0]; mesh.positions.len()]),
        );
        let colors: Vec<[f32; 4]> = mesh
            .colors
            .iter()
            .map(|color| {
                [
                    srgb_to_linear(color[0]),
                    srgb_to_linear(color[1]),
                    srgb_to_linear(color[2]),
                    1.0,
                ]
            })
            .collect();
        bevy.insert_attribute(
            BevyMesh::ATTRIBUTE_COLOR,
            VertexAttributeValues::Float32x4(colors),
        );
        bevy.insert_indices(Indices::U32(
            mesh.indices.iter().flatten().copied().collect(),
        ));
    }
    bevy
}

fn to_collider(mesh: &KernelMesh) -> Option<Collider> {
    if mesh.indices.is_empty() {
        return None;
    }
    let vertices = mesh
        .positions
        .iter()
        .map(|position| Vec3::from_array(*position))
        .collect();
    Collider::try_trimesh(vertices, mesh.indices.clone()).ok()
}
