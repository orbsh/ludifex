//! Tree canopy as layered plank shells.
//!
//! Double-random algorithm:
//! 1. A coarse silhouette is stacked from 6-foot cubes in connected random
//!    layers (species differ mainly in layer count).
//! 2. Every exposed cube face is cut into non-uniform BSP sub-panels with
//!    bounded visible size and aspect ratio, gaps (default 0.20 m, tunable
//!    with `LUDIFEX_CANOPY_LEAF_GAP`), random normal stagger and 20%
//!    cross-cell merging; 12–14% of small pieces are omitted. Horizontal
//!    panels are opaque one-way platforms (pass upward, solid from above);
//!    vertical panels are passable in all directions and only occlude sight,
//!    and leave at least one foot (tunable `LUDIFEX_CANOPY_TIER_CLEARANCE`)
//!    above and below the tier floor planes.
//!
//! Sunlight only changes face colours (lit / shadow), not passability and not
//! the collision shape. Sun direction is checked every ten game minutes for a
//! future moving sun. Seasons: autumn is yellow; winter hides all faces/hulls
//! of non-conifers and shows only border edges. Later trees cancel overlapping
//! pieces generated earlier (time order, no global consistency required).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Mesh as BevyMesh, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ColorWrites, Face};
use bevy::shader::ShaderRef;
use ludifex_bevy::{CanopyBoard, CanopyPlatform, CollisionBox};
use ludifex_world::{TreeDefense, VegetationKind};
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use crate::grass::GrassCluster;
use crate::lowpoly::{FlatMesh, rand_signed, rand_unit};

type CellSet = BTreeSet<(i32, i32)>;

const SNAP: f32 = 0.15;
pub(crate) const CANOPY_PLANK_THICKNESS: f32 = 0.15;

/// Conifer tier boards are as thin as the conifer sticks; other species keep
/// the heavier canopy plank thickness.
fn platform_thickness(kind: VegetationKind) -> f32 {
    match kind {
        VegetationKind::Conifer => CONIFER_STICK_SIZE,
        _ => CANOPY_PLANK_THICKNESS,
    }
}
/// 6 feet (1 尺 = 0.30 m): coarse silhouette cube edge.
const CUBE: f32 = 1.80;
const HALF_CUBE: f32 = CUBE * 0.5;
/// Broadleaf canopy layer height: twice the 6-foot cube (12 feet per layer).
/// Horizontal footprint stays on the 6-foot cell grid; only the vertical
/// layer pitch and vertical board span double.
const LAYER_HEIGHT: f32 = CUBE * 2.0;
const HALF_LAYER_HEIGHT: f32 = LAYER_HEIGHT * 0.5;
/// Half-foot square cross-section for detailed canopy bars.
const BAR_SIZE: f32 = 0.15;
/// Conifer tiers: 21 short-stick tiers = 7 six-foot layers, each holding
/// three 2-foot sub-tiers. The square footprint shrinks every tier so the
/// silhouette is tall and slim instead of squat.
const CONIFER_TIERS: usize = 21;
const CONIFER_TIER_SPACING: f32 = CUBE / 3.0;
const CONIFER_BASE_RADIUS: f32 = 2.10;
const CONIFER_TOP_RADIUS: f32 = 0.15;
/// Short conifer sticks: one third of the old 1.2 m sticks, diameter one
/// third of BAR_SIZE (0.05 m), dense perimeter placement at detailed LOD
/// (spacing 0.15 m = double density; one ring after two rings looked dense).
const CONIFER_STICK_HEIGHT: f32 = 0.40;
const CONIFER_STICK_SIZE: f32 = BAR_SIZE / 3.0;
const CONIFER_STICK_SPACING: f32 = BAR_SIZE;
const CONIFER_STICK_KEEP_CHANCE: f32 = 0.78;
/// One ring after the two-ring trial looked too dense in game; keep the
/// constant so the ring count stays a single tunable.
const CONIFER_RING_LAYERS: usize = 1;
const CONIFER_RING_GAP: f32 = BAR_SIZE;
/// Approximate human arm length; plank dimensions are 1-2 arm lengths.
const ARM_LENGTH: f32 = 0.60;
pub(crate) const OUTLINE_MARGIN: f32 = 0.022;
const SUN_CHECK_INTERVAL: f32 = 600.0;
/// Omni-directional trees (ADR-0031) drop all vertical faces and randomly
/// thicken some horizontal blocks into cover/obstacle slabs.
const OMNI_THICKEN_CHANCE: f32 = 0.28;
const OMNI_BROADLEAF_MAX_EXTRA: f32 = 0.75;
const OMNI_CONIFER_MAX_EXTRA: f32 = 0.30;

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

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum CanopySeason {
    Spring,
    #[default]
    Summer,
    Autumn,
    Winter,
}

impl CanopySeason {
    pub(crate) fn from_env() -> Self {
        match std::env::var("LUDIFEX_CANOPY_SEASON")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "spring" => Self::Spring,
            "autumn" | "fall" => Self::Autumn,
            "winter" => Self::Winter,
            _ => Self::Summer,
        }
    }
}

/// World weather state; default is snow (winter appearance). Horizontal
/// winter floor boards stay snow-white in snow, but become outline-only when
/// winter weather is clear or rain.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum Weather {
    Clear,
    Rain,
    #[default]
    Snow,
}

impl Weather {
    pub(crate) fn from_env() -> Self {
        std::env::var("LUDIFEX_WEATHER")
            .ok()
            .and_then(|value| Self::parse(&value))
            .unwrap_or(Self::Snow)
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "clear" | "sunny" | "sun" | "晴" => Some(Self::Clear),
            "rain" | "rainy" | "雨" => Some(Self::Rain),
            "snow" | "snowy" | "雪" => Some(Self::Snow),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Rain => "rain",
            Self::Snow => "snow",
        }
    }
}

/// Visibility policy for one canopy visual under a season/weather pair.
/// Rules live in one place because winter/weather presentation changes often;
/// seasons and weather stay closed enums (not extension traits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CanopyLook {
    pub leaf_faces: bool,
    pub leaf_outline: bool,
    pub leaf_haze: bool,
    pub leaf_contour: bool,
    pub floor_faces: bool,
    pub floor_outline: bool,
    pub floor_haze: bool,
    pub floor_contour: bool,
    pub snow_floor: bool,
    pub edges: bool,
}

pub(crate) fn canopy_look(
    season: CanopySeason,
    weather: Weather,
    kind: VegetationKind,
) -> CanopyLook {
    let winter = season == CanopySeason::Winter;
    let leafless = winter && kind != VegetationKind::Conifer;
    let snow = winter && weather == Weather::Snow;
    CanopyLook {
        // Winter leafless trees render normally (normal outline hull) but the
        // green leaf faces are replaced by the white high-transparency depth-
        // writing haze material; normal opaque leaf faces are hidden.
        leaf_faces: !leafless,
        leaf_outline: true,
        leaf_haze: leafless,
        leaf_contour: false,
        // Snow keeps near-opaque white floor boards; clear/rain winter turns
        // floor boards into hollow contour shells. Non-winter always renders
        // opaque boards with normal outline.
        floor_faces: !winter || snow,
        // Snow keeps near-opaque white boards, but their silhouette outline
        // stays on; clear/rain winter boards render as outline silhouettes with
        // the same near-transparent white haze as winter leaves.
        floor_outline: true,
        floor_haze: winter && !snow,
        floor_contour: false,
        snow_floor: snow,
        edges: false,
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
    let towards_sun = Vec3::new(0.5, std::f32::consts::FRAC_1_SQRT_2, 0.5).normalize();
    Quat::from_rotation_arc(Vec3::Z, towards_sun)
}

/// `DirectionalLight` shines along local -Z; towards the sun is +Z.
pub(crate) fn default_sun_direction() -> Vec3 {
    (default_sun_rotation() * Vec3::Z).normalize()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PieceKind {
    Horizontal,
    Vertical,
}

/// Visual level of detail: detailed carries full thickness and collision;
/// simple keeps every layer but turns leaf planks into zero-thickness single
/// faces; distant additionally keeps only the first random silhouette layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CanopyLod {
    Detailed,
    Simple,
    Distant,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CanopyPiece {
    pub kind: PieceKind,
    /// Tree-local centre; y is measured from the tree ground.
    pub center: [f32; 3],
    pub half: [f32; 3],
}

impl CanopyPiece {
    fn overlaps_3d(&self, other: &CanopyPiece) -> bool {
        overlap_aabb(self.center, self.half, other.center, other.half)
    }
}

fn overlap_aabb(
    a_center: [f32; 3],
    a_half: [f32; 3],
    b_center: [f32; 3],
    b_half: [f32; 3],
) -> bool {
    let eps = 1e-4;
    (a_center[0] - b_center[0]).abs() < a_half[0] + b_half[0] - eps
        && (a_center[1] - b_center[1]).abs() < a_half[1] + b_half[1] - eps
        && (a_center[2] - b_center[2]).abs() < a_half[2] + b_half[2] - eps
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    cx: f32,
    cz: f32,
    hx: f32,
    hz: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CanopySupport {
    pub x: f32,
    pub z: f32,
    pub hx: f32,
    pub hz: f32,
    pub top: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct CanopyLayout {
    pub kind: VegetationKind,
    pub pieces: Vec<CanopyPiece>,
    pub supports: Vec<CanopySupport>,
    /// Square trunk top height (tree-local): reaches inside the canopy shell.
    pub trunk_top: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct CanopyMeshes {
    pub lit: BevyMesh,
    pub shadow: BevyMesh,
    /// Horizontal floor boards are kept in their own opaque meshes so they
    /// stay solid even when leaf faces fade or winter hides the leaves.
    pub lit_floor: BevyMesh,
    pub shadow_floor: BevyMesh,
    pub outline: BevyMesh,
    pub outline_floor: BevyMesh,
    pub winter_leaf: BevyMesh,
    pub winter_floor: BevyMesh,
    pub contour: BevyMesh,
    pub contour_floor: BevyMesh,
    pub edges: BevyMesh,
}

#[derive(Component)]
pub(crate) struct CanopyVisual {
    pub layout: CanopyLayout,
    pub lit_mesh: Handle<BevyMesh>,
    pub shadow_mesh: Handle<BevyMesh>,
    pub lit_floor_mesh: Handle<BevyMesh>,
    pub shadow_floor_mesh: Handle<BevyMesh>,
    pub outline_child: Entity,
    pub outline_floor_child: Entity,
    pub winter_leaf_child: Entity,
    pub winter_floor_child: Entity,
    pub winter_leaf_depth_child: Entity,
    pub winter_floor_depth_child: Entity,
    pub contour_child: Entity,
    pub contour_floor_child: Entity,
    pub shadow_child: Entity,
    pub lit_child: Entity,
    pub lit_floor_child: Entity,
    pub shadow_floor_child: Entity,
    pub edges_child: Entity,
}

/// Invisible opaque depth prepass for winter transparency: writes depth (no
/// color) so the inverted-hull outline only survives on silhouettes while the
/// white haze stays alpha-blended and see-through.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub(crate) struct WinterDepthMaterial {}

impl Material for WinterDepthMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/winter_depth.wgsl".into()
    }

    fn alpha_mode(&self) -> bevy::material::AlphaMode {
        bevy::material::AlphaMode::Opaque
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::render::mesh::MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        if let Some(target) = descriptor
            .fragment
            .as_mut()
            .and_then(|fragment| fragment.targets.get_mut(0))
            .and_then(|target| target.as_mut())
        {
            target.write_mask = ColorWrites::empty();
        }
        Ok(())
    }
}

#[derive(Resource, Clone)]
pub(crate) struct CanopyMaterials {
    pub outline: Handle<StandardMaterial>,
    pub outline_winter: Handle<StandardMaterial>,
    pub winter_leaf: Handle<StandardMaterial>,
    pub winter_depth: Handle<WinterDepthMaterial>,
    pub floor_snow: Handle<StandardMaterial>,
    pub contour: Handle<StandardMaterial>,
    pub edges: Handle<StandardMaterial>,
    pub lit: HashMap<(CanopySeason, VegetationKind), Handle<StandardMaterial>>,
    pub shadow: HashMap<(CanopySeason, VegetationKind), Handle<StandardMaterial>>,
    pub faded_outline: Handle<StandardMaterial>,
    pub faded_edges: Handle<StandardMaterial>,
    pub faded_lit: HashMap<(CanopySeason, VegetationKind), Handle<StandardMaterial>>,
    pub faded_shadow: HashMap<(CanopySeason, VegetationKind), Handle<StandardMaterial>>,
}

pub(crate) fn make_canopy_materials(
    materials: &mut Assets<StandardMaterial>,
    depth_materials: &mut Assets<WinterDepthMaterial>,
) -> CanopyMaterials {
    use bevy::material::AlphaMode;
    let opaque_mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3]| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            unlit: true,
            cull_mode: None,
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })
    };
    let translucent_mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], alpha: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(rgb[0], rgb[1], rgb[2], alpha),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })
    };
    let faded_mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], alpha: f32| {
        translucent_mat(materials, rgb, alpha)
    };
    let outline = materials.add(StandardMaterial {
        base_color: Color::srgb(0.055, 0.045, 0.035),
        unlit: true,
        cull_mode: Some(Face::Front),
        ..default()
    });
    let contour = materials.add(StandardMaterial {
        base_color: Color::srgb(0.055, 0.045, 0.035),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Nearly transparent white haze: normal alpha blending, no depth write.
    let winter_leaf = materials.add(StandardMaterial {
        base_color: Color::srgba(0.98, 0.99, 1.0, 0.10),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Transparent-phase silhouette outline: depth-tested against the invisible
    // winter depth prepass so only the border band renders dark.
    let outline_winter = materials.add(StandardMaterial {
        base_color: Color::srgba(0.055, 0.045, 0.035, 1.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: Some(Face::Front),
        ..default()
    });
    let winter_depth = depth_materials.add(WinterDepthMaterial {});
    // Snow-covered horizontal boards: opaque white so the opaque inverted-hull
    // outline has a solid depth surface to cut against.
    let floor_snow = materials.add(StandardMaterial {
        base_color: Color::srgb(0.98, 0.99, 1.0),
        alpha_mode: AlphaMode::Opaque,
        unlit: true,
        cull_mode: None,
        ..Default::default()
    });
    let edges = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.13, 0.10),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let faded_outline = materials.add(StandardMaterial {
        base_color: Color::srgba(0.055, 0.045, 0.035, 0.16),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: Some(Face::Front),
        ..default()
    });
    let faded_edges = materials.add(StandardMaterial {
        base_color: Color::srgba(0.16, 0.13, 0.10, 0.26),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let mut lit = HashMap::new();
    let mut shadow = HashMap::new();
    let mut faded_lit = HashMap::new();
    let mut faded_shadow = HashMap::new();
    for season in [
        CanopySeason::Spring,
        CanopySeason::Summer,
        CanopySeason::Autumn,
        CanopySeason::Winter,
    ] {
        for kind in [
            VegetationKind::Reed,
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
            VegetationKind::Fern,
            VegetationKind::Flower,
            VegetationKind::GrassTuft,
            VegetationKind::TallGrass,
        ] {
            let (lit_color, shadow_color) = palette(season, kind);
            let winter_leafless = season == CanopySeason::Winter && kind != VegetationKind::Conifer;
            if winter_leafless {
                // Leaf faces/hull are hidden in winter; only border edges are
                // drawn for leaves. Horizontal floor boards remain visible and
                // must stay opaque, so the winter lit/shadow materials are
                // opaque too.
                lit.insert((season, kind), opaque_mat(materials, lit_color));
                shadow.insert((season, kind), opaque_mat(materials, shadow_color));
                faded_lit.insert((season, kind), faded_mat(materials, lit_color, 0.06));
                faded_shadow.insert((season, kind), faded_mat(materials, shadow_color, 0.05));
            } else {
                lit.insert((season, kind), opaque_mat(materials, lit_color));
                shadow.insert((season, kind), opaque_mat(materials, shadow_color));
                faded_lit.insert((season, kind), faded_mat(materials, lit_color, 0.30));
                faded_shadow.insert((season, kind), faded_mat(materials, shadow_color, 0.24));
            }
        }
    }
    CanopyMaterials {
        outline,
        outline_winter,
        winter_leaf,
        winter_depth,
        floor_snow,
        contour,
        edges,
        lit,
        shadow,
        faded_outline,
        faded_edges,
        faded_lit,
        faded_shadow,
    }
}

pub(crate) fn palette(season: CanopySeason, kind: VegetationKind) -> ([f32; 3], [f32; 3]) {
    if kind == VegetationKind::Conifer {
        // Pines are evergreen: same green in all four seasons.
        let lit = [0.40, 0.58, 0.36];
        return (lit, [lit[0] * 0.86, lit[1] * 0.88, lit[2] * 0.86]);
    }
    if season == CanopySeason::Winter {
        // Leafless: faces and hull are hidden at render time; only border
        // edge lines remain. Winter palette is kept for any leftover samples.
        let lit = [0.98, 0.99, 1.0];
        let shadow = [0.86, 0.90, 0.96];
        return (lit, shadow);
    }
    let lit = match (season, kind) {
        (CanopySeason::Spring, VegetationKind::Willow) => [0.84, 0.88, 0.52],
        (CanopySeason::Spring, VegetationKind::Broadleaf) => [0.72, 0.82, 0.46],
        (CanopySeason::Spring, VegetationKind::Reed) => [0.62, 0.72, 0.38],
        (CanopySeason::Spring, VegetationKind::Fern) => [0.42, 0.68, 0.38],
        (CanopySeason::Spring, VegetationKind::Flower) => [0.90, 0.78, 0.44],
        (CanopySeason::Spring, VegetationKind::GrassTuft) => [0.46, 0.70, 0.32],
        (CanopySeason::Spring, VegetationKind::TallGrass) => [0.42, 0.66, 0.30],
        (CanopySeason::Autumn, VegetationKind::Willow) => [0.86, 0.72, 0.30],
        (CanopySeason::Autumn, VegetationKind::Broadleaf) => [0.84, 0.66, 0.20],
        (CanopySeason::Autumn, VegetationKind::Reed) => [0.72, 0.58, 0.26],
        (CanopySeason::Autumn, VegetationKind::Fern) => [0.62, 0.52, 0.24],
        (CanopySeason::Autumn, VegetationKind::Flower) => [0.78, 0.56, 0.22],
        (CanopySeason::Autumn, VegetationKind::GrassTuft) => [0.64, 0.56, 0.26],
        (CanopySeason::Autumn, VegetationKind::TallGrass) => [0.58, 0.50, 0.22],
        (_, VegetationKind::Willow) => [0.78, 0.80, 0.48],
        (_, VegetationKind::Broadleaf) => [0.64, 0.74, 0.42],
        (_, VegetationKind::Reed) => [0.52, 0.64, 0.30],
        (_, VegetationKind::Fern) => [0.29, 0.54, 0.30],
        (_, VegetationKind::Flower) => [0.86, 0.72, 0.30],
        (_, VegetationKind::GrassTuft) => [0.34, 0.60, 0.25],
        (_, VegetationKind::TallGrass) => [0.30, 0.56, 0.24],
        _ => [0.42, 0.58, 0.38],
    };
    let shadow = [lit[0] * 0.86, lit[1] * 0.88, lit[2] * 0.86];
    (lit, shadow)
}

fn snap(value: f32) -> f32 {
    (value / SNAP).round() * SNAP
}

fn pick_step(seed: u64, a: u64, b: u64, base: f32, step: f32, count: usize) -> f32 {
    let index = (rand_unit(seed, a, b) * count as f32).floor() as usize;
    snap(base + step * index.min(count - 1) as f32)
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

#[cfg(test)]
pub(crate) fn generate_layout(seed: u64, kind: VegetationKind, scale: f32) -> CanopyLayout {
    generate_lod_layout(seed, kind, scale, CanopyLod::Detailed)
}

/// LOD keeps all layers but reduces leaf planks to one zero-thickness face.
#[cfg(test)]
pub(crate) fn generate_simple_layout(seed: u64, kind: VegetationKind, scale: f32) -> CanopyLayout {
    generate_lod_layout(seed, kind, scale, CanopyLod::Simple)
}

#[cfg(test)]
pub(crate) fn generate_layout_profiled(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    low_to_ground: bool,
) -> CanopyLayout {
    generate_lod_layout_profiled(seed, kind, scale, CanopyLod::Detailed, low_to_ground)
}

pub(crate) fn generate_layout_profiled_mode(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    low_to_ground: bool,
    defense: TreeDefense,
) -> CanopyLayout {
    generate_lod_layout_profiled_mode(
        seed,
        kind,
        scale,
        CanopyLod::Detailed,
        low_to_ground,
        defense,
    )
}

pub(crate) fn generate_simple_layout_profiled_mode(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    low_to_ground: bool,
    defense: TreeDefense,
) -> CanopyLayout {
    generate_lod_layout_profiled_mode(seed, kind, scale, CanopyLod::Simple, low_to_ground, defense)
}

#[cfg(test)]
pub(crate) fn generate_lod_layout(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
) -> CanopyLayout {
    generate_lod_layout_profiled(seed, kind, scale, lod, false)
}

#[cfg(test)]
pub(crate) fn generate_lod_layout_profiled(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
    low_to_ground: bool,
) -> CanopyLayout {
    generate_lod_layout_profiled_mode(
        seed,
        kind,
        scale,
        lod,
        low_to_ground,
        TreeDefense::Directional,
    )
}

pub(crate) fn generate_lod_layout_profiled_mode(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
    low_to_ground: bool,
    defense: TreeDefense,
) -> CanopyLayout {
    let layout = match kind {
        VegetationKind::Willow => generate_palm(seed, kind, scale, lod),
        VegetationKind::Conifer => generate_conifer(seed, kind, scale, lod),
        VegetationKind::Broadleaf => generate_broadleaf(seed, kind, scale, lod, low_to_ground),
        VegetationKind::Reed => generate_reeds_block(seed, kind, scale, lod),
        VegetationKind::Fern => generate_fern_block(seed, kind, scale, lod),
        VegetationKind::Flower => generate_flower_block(seed, kind, scale, lod),
        VegetationKind::GrassTuft | VegetationKind::TallGrass => {
            generate_grass_block(seed, kind, scale, lod)
        }
    };
    apply_tree_defense(layout, defense, seed, lod)
}

fn is_tree_kind(kind: VegetationKind) -> bool {
    matches!(
        kind,
        VegetationKind::Willow | VegetationKind::Broadleaf | VegetationKind::Conifer
    )
}

/// ADR-0031: default omni trees remove every vertical face; detailed blocks
/// randomly thicken some horizontal slabs into cover/obstacle volumes (their
/// top stays unchanged so one-way platforms and supports keep the same level).
fn apply_tree_defense(
    mut layout: CanopyLayout,
    defense: TreeDefense,
    seed: u64,
    lod: CanopyLod,
) -> CanopyLayout {
    if defense == TreeDefense::Directional || !is_tree_kind(layout.kind) {
        return layout;
    }
    layout
        .pieces
        .retain(|piece| piece.kind == PieceKind::Horizontal);
    if lod == CanopyLod::Detailed {
        let max_extra = if layout.kind == VegetationKind::Conifer {
            OMNI_CONIFER_MAX_EXTRA
        } else {
            OMNI_BROADLEAF_MAX_EXTRA
        };
        let steps = (max_extra / SNAP).round().max(1.0) as usize;
        for (index, piece) in layout.pieces.iter_mut().enumerate() {
            let key = 0x0b10_0000u64.wrapping_add(index as u64 * 17);
            if rand_unit(seed, key, 1) >= OMNI_THICKEN_CHANCE {
                continue;
            }
            let step = ((rand_unit(seed, key, 2) * steps as f32).floor() as usize).min(steps - 1);
            let extra = SNAP * (step + 1) as f32;
            piece.center[1] -= extra * 0.5;
            piece.half[1] += extra * 0.5;
        }
    }
    layout.supports = layout
        .pieces
        .iter()
        .filter(|piece| piece.kind == PieceKind::Horizontal)
        .map(|piece| CanopySupport {
            x: piece.center[0],
            z: piece.center[2],
            hx: piece.half[0],
            hz: piece.half[2],
            top: piece.center[1] + piece.half[1],
        })
        .collect();
    layout
}

fn to_single_face(mut piece: CanopyPiece) -> CanopyPiece {
    match piece.kind {
        PieceKind::Horizontal => {
            // Move the plane to the board's top surface before zeroing
            // thickness, matching the visible top of a solid board.
            piece.center[1] += piece.half[1];
            piece.half[1] = 0.0;
        }
        PieceKind::Vertical => {
            if piece.half[0].abs() <= piece.half[2].abs() {
                piece.half[0] = 0.0;
            } else {
                piece.half[2] = 0.0;
            }
        }
    }
    piece
}

fn simplify_layout(mut layout: CanopyLayout, lod: CanopyLod) -> CanopyLayout {
    if lod == CanopyLod::Detailed {
        return layout;
    }
    layout.pieces = layout.pieces.into_iter().map(to_single_face).collect();
    layout
}

fn grow_layer(seed: u64, layer: usize, previous: Option<&CellSet>) -> CellSet {
    let mut cells = CellSet::new();
    if let Some(prev) = previous {
        let mut ordered: Vec<(i32, i32)> = prev.iter().copied().collect();
        ordered.sort();
        let start = ordered[(rand_unit(seed, 100 + layer as u64, 1) * ordered.len() as f32)
            .floor()
            .min((ordered.len() - 1) as f32) as usize];
        cells.insert(start);
        let keep_fraction = 0.65 + 0.30 * rand_unit(seed, 100 + layer as u64, 2);
        let keep_target = ((prev.len() as f32 * keep_fraction).ceil() as usize)
            .max(1)
            .min(prev.len());
        let mut frontier = vec![start];
        let mut cursor = 0usize;
        while cells.len() < keep_target && cursor < frontier.len() {
            let (cx, cz) = frontier[cursor];
            cursor += 1;
            let mut neighbors = Vec::new();
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let candidate = (cx + dx, cz + dz);
                    if prev.contains(&candidate) && !cells.contains(&candidate) {
                        neighbors.push(candidate);
                    }
                }
            }
            let mut order = 0usize;
            while cells.len() < keep_target && !neighbors.is_empty() {
                let pick = (rand_unit(
                    seed,
                    200 + layer as u64 * 31 + cursor as u64,
                    7 + order as u64,
                ) * neighbors.len() as f32)
                    .floor() as usize;
                let cell = neighbors.swap_remove(pick.min(neighbors.len() - 1));
                if cells.insert(cell) {
                    frontier.push(cell);
                }
                order += 1;
            }
        }
    } else {
        let (dx, dz) = cardinal((rand_unit(seed, 10, 1) * 4.0).floor() as usize);
        cells.insert((dx as i32, dz as i32));
    }

    let target_size = if let Some(prev) = previous {
        (prev.len() + 2).clamp(3, 9)
    } else {
        (4 + (rand_unit(seed, 20, 1) * 3.0).floor() as usize).clamp(4, 7)
    };
    let max_radius: i32 = 3;
    let mut attempts = 0usize;
    while cells.len() < target_size && attempts < 80 {
        attempts += 1;
        let list: Vec<(i32, i32)> = cells.iter().copied().collect();
        let pick = (rand_unit(seed, 300 + layer as u64 * 37 + attempts as u64, 1)
            * list.len() as f32)
            .floor() as usize;
        let (cx, cz) = list[pick.min(list.len() - 1)];
        let mut candidates = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let candidate = (cx + dx, cz + dz);
                if candidate == (0, 0)
                    || candidate.0.abs() > max_radius
                    || candidate.1.abs() > max_radius
                    || cells.contains(&candidate)
                {
                    continue;
                }
                if let Some(prev) = previous {
                    let near_prev = prev
                        .iter()
                        .any(|p| (p.0 - candidate.0).abs() <= 1 && (p.1 - candidate.1).abs() <= 1);
                    if !near_prev {
                        continue;
                    }
                }
                let touches = cells
                    .iter()
                    .any(|c| (c.0 - candidate.0).abs() <= 1 && (c.1 - candidate.1).abs() <= 1);
                if touches {
                    candidates.push(candidate);
                }
            }
        }
        if candidates.is_empty() {
            continue;
        }
        let pick = (rand_unit(seed, 400 + layer as u64 * 41 + attempts as u64, 2)
            * candidates.len() as f32)
            .floor() as usize;
        cells.insert(candidates[pick.min(candidates.len() - 1)]);
    }
    cells
}

fn broadleaf_layers(seed: u64) -> Vec<CellSet> {
    let min_layers = 3usize;
    let max_layers = 5usize;
    let span = max_layers - min_layers + 1;
    let layer_count = min_layers + (rand_unit(seed, 1, 1) * span as f32).floor() as usize;
    let mut layers = Vec::with_capacity(layer_count);
    let mut previous: Option<CellSet> = None;
    for layer in 0..layer_count {
        let full = grow_layer(seed, layer, previous.as_ref());
        let scaled: CellSet = full.iter().map(|&(x, z)| (x * 2, z * 2)).collect();
        layers.push(scaled);
        previous = Some(full);
    }
    layers
}

/// Conifer tier footprint radius (square half-side, meters): linearly
/// contracts from the wide bottom to a narrow top; every upper tier sits
/// inside the previous tier's footprint.
fn conifer_radius(tier: usize, tier_count: usize) -> f32 {
    if tier_count <= 1 {
        return CONIFER_BASE_RADIUS;
    }
    let t = tier as f32 / (tier_count - 1) as f32;
    CONIFER_BASE_RADIUS + (CONIFER_TOP_RADIUS - CONIFER_BASE_RADIUS) * t
}

/// Point on a square perimeter of half-side `radius`; `distance` runs from
/// (-r, -r) along +x, then +z, -x, -z.
fn conifer_perimeter_point(radius: f32, distance: f32) -> (f32, f32) {
    let side = 2.0 * radius;
    let total = 4.0 * side;
    let mut d = distance.rem_euclid(total);
    let r = radius;
    if d < side {
        return (-r + d, -r);
    }
    d -= side;
    if d < side {
        return (r, -r + d);
    }
    d -= side;
    if d < side {
        return (r - d, r);
    }
    d -= side;
    (-r, r - d)
}

/// Default edge-to-edge gap between leaf boards (meters). The previous gap
/// was 0.10 m; it is doubled here and can be overridden with
/// `LUDIFEX_CANOPY_LEAF_GAP`.
const DEFAULT_LEAF_GAP: f32 = 0.20;
/// Default vertical clearance between vertical leaf boards and the horizontal
/// tier floor boards, ~1 foot (0.30 m). Override with
/// `LUDIFEX_CANOPY_TIER_CLEARANCE`.
const DEFAULT_TIER_CLEARANCE: f32 = 0.30;
/// Non-uniform BSP split ratios (asymmetric Mondrian-like rectangles).
const BSP_RATIOS: [f32; 4] = [0.33, 0.40, 0.60, 0.67];
/// Upper bound on sub-panels produced from one face / merged floor region.
/// Safety cap only: with the doubled panel size bounds typical regions stay
/// well under it, so it just limits pathological seeds.
const BSP_MAX_PIECES: usize = 24;
/// Smallest visible board side after gap inset; BSP never creates a region
/// whose remaining board would be narrower than this. Doubled together with
/// `BSP_MAX_PANEL_DIM` (was 0.22 m) so canopy boards read twice as large.
const MIN_VISIBLE_DIM: f32 = 0.44;
/// No visible leaf board may stay larger than this in either direction;
/// oversized regions keep splitting even after the random cut count is met.
/// Doubled from 1.05 m together with `MIN_VISIBLE_DIM`.
const BSP_MAX_PANEL_DIM: f32 = 2.10;
/// Ordinary trees may not keep long narrow strips; elongated regions are
/// cut across their long axis until the visible aspect ratio drops below
/// this bound.
const BSP_MAX_ASPECT: f32 = 1.60;

fn env_f32(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap_or(default)
}

/// Full edge-to-edge leaf-board gap; tunable via `LUDIFEX_CANOPY_LEAF_GAP`.
pub(crate) fn leaf_gap() -> f32 {
    static VALUE: OnceLock<f32> = OnceLock::new();
    *VALUE.get_or_init(|| env_f32("LUDIFEX_CANOPY_LEAF_GAP", DEFAULT_LEAF_GAP).min(0.60))
}

fn leaf_gap_half() -> f32 {
    leaf_gap() * 0.5
}

/// Vertical gap between vertical leaf boards and tier floor boards; tunable
/// via `LUDIFEX_CANOPY_TIER_CLEARANCE` (default one foot / 0.30 m).
pub(crate) fn tier_clearance() -> f32 {
    static VALUE: OnceLock<f32> = OnceLock::new();
    *VALUE.get_or_init(|| {
        env_f32("LUDIFEX_CANOPY_TIER_CLEARANCE", DEFAULT_TIER_CLEARANCE).clamp(0.0, CUBE * 0.35)
    })
}

/// Vertical extent of a vertical leaf-board region inside one cube layer:
/// the region itself is inset so that after the edge-gap inset the visible
/// board leaves `tier_clearance()` above and below to the floor planes.
fn vertical_leaf_span(gap: f32) -> f32 {
    let clearance = tier_clearance();
    (LAYER_HEIGHT - 2.0 * (clearance - gap * 0.5).max(0.0))
        .clamp(LAYER_HEIGHT * 0.35, LAYER_HEIGHT)
}
/// Chance that adjacent cells on the same plane merge into one wider region
/// before BSP cutting (each axis is tried independently).
const CROSS_CELL_MERGE_CHANCE: f32 = 0.85;
/// Up to this many cells merge along a vertical face strip (3 × 6 ft).
const MAX_FACE_MERGE_CELLS: usize = 3;
/// Per-region gap is `leaf_gap()` times a random factor in `1..=this`.
const MAX_GAP_MULTIPLIER: f32 = 2.0;

/// Gap for one BSP region: the base gap with a random widening so board
/// separation varies instead of being uniform.
fn region_gap(seed: u64, key: u64) -> f32 {
    let factor = 1.0 + rand_unit(seed, key, 61) * (MAX_GAP_MULTIPLIER - 1.0);
    leaf_gap() * factor
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PanelRect {
    u0: f32,
    u1: f32,
    v0: f32,
    v1: f32,
}

impl PanelRect {
    fn width_u(self) -> f32 {
        self.u1 - self.u0
    }
    fn width_v(self) -> f32 {
        self.v1 - self.v0
    }
    fn center_u(self) -> f32 {
        (self.u0 + self.u1) * 0.5
    }
    fn center_v(self) -> f32 {
        (self.v0 + self.v1) * 0.5
    }
    fn area(self) -> f32 {
        self.width_u() * self.width_v()
    }
}

/// Asymmetric recursive BSP cut of a rectangular leaf face. Each cut picks
/// one of the non-half ratios {0.33,0.40,0.60,0.67}, stops on area/size
/// limits and caps at `BSP_MAX_PIECES`; no regular N×N grid is used.
fn bsp_rects(
    seed: u64,
    key: u64,
    width_u: f32,
    width_v: f32,
    gap: f32,
    detailed: bool,
) -> Vec<PanelRect> {
    let mut rects = vec![PanelRect {
        u0: -width_u * 0.5,
        u1: width_u * 0.5,
        v0: -width_v * 0.5,
        v1: width_v * 0.5,
    }];
    if !detailed {
        return rects;
    }
    let min_region = gap + MIN_VISIBLE_DIM;
    let target_cuts = (rand_unit(seed, key, 1) * 2.0).floor() as usize;
    let mut cuts = 0usize;
    loop {
        if rects.len() >= BSP_MAX_PIECES {
            break;
        }
        let visible_dims = |rect: PanelRect| -> (f32, f32) {
            (
                (rect.width_u() - gap).max(0.01),
                (rect.width_v() - gap).max(0.01),
            )
        };
        let needs_fix = |rect: PanelRect| {
            let (w, h) = visible_dims(rect);
            let max = w.max(h);
            let min = w.min(h);
            max > BSP_MAX_PANEL_DIM || max / min > BSP_MAX_ASPECT
        };
        if cuts >= target_cuts && !rects.iter().any(|rect| needs_fix(*rect)) {
            break;
        }
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by(|a, b| {
            needs_fix(rects[*b])
                .cmp(&needs_fix(rects[*a]))
                .then_with(|| rects[*b].area().total_cmp(&rects[*a].area()))
        });
        let mut split_done = false;
        for index in order {
            let rect = rects[index];
            let valid_ratios = |length: f32| -> Vec<usize> {
                BSP_RATIOS
                    .iter()
                    .enumerate()
                    .filter(|(_, ratio)| {
                        length * **ratio >= min_region - 1e-4
                            && length * (1.0 - **ratio) >= min_region - 1e-4
                    })
                    .map(|(idx, _)| idx)
                    .collect()
            };
            let mut ratios_u = valid_ratios(rect.width_u());
            let mut ratios_v = valid_ratios(rect.width_v());
            if ratios_u.is_empty() && rect.width_u() * 0.5 >= min_region - 1e-4 {
                ratios_u.push(4);
            }
            if ratios_v.is_empty() && rect.width_v() * 0.5 >= min_region - 1e-4 {
                ratios_v.push(4);
            }
            let can_u = !ratios_u.is_empty();
            let can_v = !ratios_v.is_empty();
            if !can_u && !can_v {
                continue;
            }
            let (vis_w, vis_h) = visible_dims(rect);
            let long_is_u = vis_w >= vis_h;
            let must_split_long = vis_w.max(vis_h) > BSP_MAX_PANEL_DIM
                || vis_w.max(vis_h) / vis_w.min(vis_h) > BSP_MAX_ASPECT;
            let cut_u = match (can_u, can_v) {
                (true, false) => true,
                (false, true) => false,
                (true, true) => {
                    if must_split_long {
                        long_is_u
                    } else {
                        rand_unit(seed, key, 300 + cuts as u64 * 17 + index as u64 * 3) < 0.5
                    }
                }
                (false, false) => unreachable!(),
            };
            let ratios = if cut_u { &ratios_u } else { &ratios_v };
            let ratio = if must_split_long {
                // Repair cuts break long strips / oversized blocks in the
                // middle so the resulting boards stay compact.
                if ratios.contains(&4) {
                    0.5
                } else {
                    let best = ratios
                        .iter()
                        .copied()
                        .min_by(|a, b| {
                            (BSP_RATIOS[*a] - 0.5)
                                .abs()
                                .total_cmp(&(BSP_RATIOS[*b] - 0.5).abs())
                        })
                        .unwrap();
                    BSP_RATIOS[best]
                }
            } else {
                let pick = ((rand_unit(seed, key, 400 + cuts as u64 * 13 + index as u64 * 5)
                    * ratios.len() as f32)
                    .floor() as usize)
                    .min(ratios.len() - 1);
                if ratios[pick] == 4 {
                    0.5
                } else {
                    BSP_RATIOS[ratios[pick]]
                }
            };
            if cut_u {
                let split = rect.u0 + rect.width_u() * ratio;
                rects[index] = PanelRect {
                    u0: rect.u0,
                    u1: split,
                    ..rect
                };
                rects.push(PanelRect {
                    u0: split,
                    u1: rect.u1,
                    v0: rect.v0,
                    v1: rect.v1,
                });
            } else {
                let split = rect.v0 + rect.width_v() * ratio;
                rects[index] = PanelRect {
                    v0: rect.v0,
                    v1: split,
                    ..rect
                };
                rects.push(PanelRect {
                    u0: rect.u0,
                    u1: rect.u1,
                    v0: split,
                    v1: rect.v1,
                });
            }
            split_done = true;
            break;
        }
        if !split_done {
            break;
        }
        cuts += 1;
    }
    rects
}

#[derive(Debug, Clone, Copy)]
struct FloorRegion {
    center_x: f32,
    center_z: f32,
    width_u: f32,
    width_v: f32,
}

/// Build floor regions from available cells, merging a 20% subset of
/// adjacent cell pairs across the cube boundary so some boards span two
/// cells instead of always stopping at the voxel grid.
fn merge_floor_cells(
    seed: u64,
    layer_index: usize,
    cells: &CellSet,
    hole: &CellSet,
) -> Vec<FloorRegion> {
    let available: CellSet = cells.difference(hole).copied().collect();
    let mut consumed = CellSet::new();
    let mut regions = Vec::new();
    for &(ix, iz) in &available {
        if consumed.contains(&(ix, iz)) {
            continue;
        }
        consumed.insert((ix, iz));
        let key = 0x9000u64
            .wrapping_add(layer_index as u64 * 4099)
            .wrapping_add((ix as u64).wrapping_mul(97))
            .wrapping_add((iz as u64).wrapping_mul(193));
        let neighbor_x = (ix + 2, iz);
        let neighbor_z = (ix, iz + 2);
        let corner = (ix + 2, iz + 2);
        let merge_x = rand_unit(seed, key, 1) < CROSS_CELL_MERGE_CHANCE
            && available.contains(&neighbor_x)
            && !consumed.contains(&neighbor_x);
        let mut merge_z = rand_unit(seed, key, 2) < CROSS_CELL_MERGE_CHANCE
            && available.contains(&neighbor_z)
            && !consumed.contains(&neighbor_z);
        if merge_x && merge_z && (!available.contains(&corner) || consumed.contains(&corner)) {
            // A 2×2 block needs the corner cell; otherwise keep one axis only.
            merge_z = false;
        }
        if merge_x {
            consumed.insert(neighbor_x);
        }
        if merge_z {
            consumed.insert(neighbor_z);
        }
        if merge_x && merge_z {
            consumed.insert(corner);
        }
        regions.push(FloorRegion {
            center_x: (ix as f32 + if merge_x { 1.0 } else { 0.0 }) * HALF_CUBE,
            center_z: (iz as f32 + if merge_z { 1.0 } else { 0.0 }) * HALF_CUBE,
            width_u: if merge_x { CUBE * 2.0 } else { CUBE },
            width_v: if merge_z { CUBE * 2.0 } else { CUBE },
        });
    }
    regions
}

/// Discrete horizontal floor boards filling a region on a flat layer level.
/// Detailed mode cuts the region with asymmetric BSP (varied large/small
/// boards, gaps and uneven heights); far LOD keeps one narrow horizontal
/// plank per region. No vertical stagger: every layer is a flat level.
#[allow(clippy::too_many_arguments)]
fn push_floor_panels(
    seed: u64,
    key: u64,
    center_x: f32,
    center_z: f32,
    width_u: f32,
    width_v: f32,
    top: f32,
    detailed: bool,
    thickness: f32,
    pieces: &mut Vec<CanopyPiece>,
) {
    if !detailed {
        let far_wide_x = rand_unit(seed, key, 77) > 0.5;
        let max_u = (width_u * 0.5 - leaf_gap_half()).max(0.02);
        let max_v = (width_v * 0.5 - leaf_gap_half()).max(0.02);
        let (half_u, half_v) = if far_wide_x {
            ((CUBE * 0.42).min(max_u), (CUBE * 0.18).min(max_v))
        } else {
            ((CUBE * 0.18).min(max_u), (CUBE * 0.42).min(max_v))
        };
        pieces.push(CanopyPiece {
            kind: PieceKind::Horizontal,
            center: [center_x, top - thickness * 0.5, center_z],
            half: [half_u, thickness * 0.5, half_v],
        });
        return;
    }
    let gap = region_gap(seed, key);
    let rects = bsp_rects(seed, key, width_u, width_v, gap, detailed);
    let largest = rects
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.area().total_cmp(&b.1.area()))
        .map(|(index, _)| index)
        .unwrap_or(0);
    let mut emitted = 0usize;
    for (index, rect) in rects.iter().enumerate() {
        if rects.len() > 1 && index != largest && rand_unit(seed, key, 40 + index as u64) < 0.14 {
            continue;
        }
        let half_u = rect.width_u() * 0.5 - gap * 0.5;
        let half_v = rect.width_v() * 0.5 - gap * 0.5;
        if half_u <= 0.02 || half_v <= 0.02 {
            continue;
        }
        let stagger = pick_step(seed, key, 300 + index as u64, -0.30, 0.15, 5);
        pieces.push(CanopyPiece {
            kind: PieceKind::Horizontal,
            center: [
                center_x + rect.center_u(),
                top - thickness * 0.5 + stagger,
                center_z + rect.center_v(),
            ],
            half: [half_u, thickness * 0.5, half_v],
        });
        emitted += 1;
    }
    if emitted == 0 {
        let half_u = (width_u * 0.5 - gap * 0.5).max(0.05);
        let half_v = (width_v * 0.5 - gap * 0.5).max(0.05);
        pieces.push(CanopyPiece {
            kind: PieceKind::Horizontal,
            center: [center_x, top - thickness * 0.5, center_z],
            half: [half_u, thickness * 0.5, half_v],
        });
    }
}

const FLOOR_HOLE_CHANCE: f32 = 0.32;

/// Random big-hole rule for a floor layer: with FLOOR_HOLE_CHANCE pick one
/// cell and remove all cells within a 1-cell Chebyshev radius (up to 3×3
/// cells), always leaving at least one solid floor cell in the layer.
fn make_big_hole(seed: u64, layer_index: usize, cells: &CellSet) -> CellSet {
    let mut hole = CellSet::new();
    if cells.len() < 3 {
        return hole;
    }
    if rand_unit(seed, 1500 + layer_index as u64, 1) > FLOOR_HOLE_CHANCE {
        return hole;
    }
    let ordered: Vec<(i32, i32)> = cells.iter().copied().collect();
    let pick = ((rand_unit(seed, 1500 + layer_index as u64, 2) * ordered.len() as f32).floor()
        as usize)
        .min(ordered.len() - 1);
    let (cx, cz) = ordered[pick];
    for &(ix, iz) in cells {
        if (ix - cx).abs() <= 2 && (iz - cz).abs() <= 2 {
            hole.insert((ix, iz));
        }
    }
    if hole.len() >= cells.len() {
        hole.remove(&ordered[0]);
    }
    hole
}

/// Broadleaf leaf layer: the previous random panel scheme on the outer surface
/// of the cotton-ball canopy layer (4/9 sub-panels with gaps and stagger).
fn generate_broadleaf(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
    low_to_ground: bool,
) -> CanopyLayout {
    let detailed = lod == CanopyLod::Detailed;
    let layers = broadleaf_layers(seed);
    let layer_count = if lod == CanopyLod::Distant {
        1.min(layers.len())
    } else {
        layers.len()
    };
    // Most broadleaf canopies sit high on a tall trunk; only the grove zone
    // adjacent to the camp lets the canopy reach the ground.
    let base_y = if low_to_ground {
        snap((0.90 + 0.08 * (scale - 1.0)).clamp(0.75, 1.05))
    } else {
        snap((5.10 + 0.60 * (scale - 1.0)).clamp(4.40, 5.80))
    };
    let normals = [
        (Vec3::X, 0usize),
        (Vec3::NEG_X, 1),
        (Vec3::Y, 2),
        (Vec3::NEG_Y, 3),
        (Vec3::Z, 4),
        (Vec3::NEG_Z, 5),
    ];
    let mut pieces: Vec<CanopyPiece> = Vec::new();
    for (layer_index, cells) in layers.iter().enumerate().take(layer_count) {
        let center_y = base_y + layer_index as f32 * LAYER_HEIGHT;
        let layer_top = center_y + HALF_LAYER_HEIGHT;
        let hole = make_big_hole(seed, layer_index, cells);

        // Leaf faces: grow tangent-adjacent exposed cells into merged strips
        // (up to `MAX_FACE_MERGE_CELLS` cells, each step `CROSS_CELL_MERGE_CHANCE`
        // likely), then cut each strip with asymmetric BSP. Each region gets a
        // random widened gap so board separation varies instead of being
        // uniform.
        for (normal, normal_id) in normals {
            if normal_id == 2 || normal_id == 3 {
                continue;
            }
            let tangent_x = normal_id == 4 || normal_id == 5;
            let exposed: CellSet = cells
                .iter()
                .copied()
                .filter(|&(ix, iz)| {
                    let neighbor_present = match normal_id {
                        0 => cells.contains(&(ix + 2, iz)),
                        1 => cells.contains(&(ix - 2, iz)),
                        4 => cells.contains(&(ix, iz + 2)),
                        _ => cells.contains(&(ix, iz - 2)),
                    };
                    !neighbor_present
                })
                .collect();
            if exposed.is_empty() {
                continue;
            }
            let mut consumed = CellSet::new();
            let ordered: Vec<(i32, i32)> = exposed.iter().copied().collect();
            for (ix, iz) in ordered {
                if consumed.contains(&(ix, iz)) {
                    continue;
                }
                consumed.insert((ix, iz));
                let cell_x = ix as f32 * HALF_CUBE;
                let cell_z = iz as f32 * HALF_CUBE;
                let face_key = 600u64
                    .wrapping_add(layer_index as u64 * 1009)
                    .wrapping_add((ix as u64).wrapping_mul(31))
                    .wrapping_add((iz as u64).wrapping_mul(131))
                    .wrapping_add(normal_id as u64 * 7);
                let mut merged_cells = 1usize;
                if detailed {
                    let mut cursor = (ix, iz);
                    while merged_cells < MAX_FACE_MERGE_CELLS {
                        let next = if tangent_x {
                            (cursor.0 + 2, cursor.1)
                        } else {
                            (cursor.0, cursor.1 + 2)
                        };
                        if !exposed.contains(&next) || consumed.contains(&next) {
                            break;
                        }
                        if rand_unit(seed, face_key, 10 + merged_cells as u64)
                            >= CROSS_CELL_MERGE_CHANCE
                        {
                            break;
                        }
                        consumed.insert(next);
                        merged_cells += 1;
                        cursor = next;
                    }
                }
                if !detailed {
                    // Far LOD keeps one elongated narrow plank per exposed
                    // face instead of a full face-sized square.
                    let vertical_span = vertical_leaf_span(leaf_gap());
                    let panel_half_u = CUBE * 0.22;
                    let panel_half_v = vertical_span * 0.5 - leaf_gap_half();
                    let face_center = Vec3::new(cell_x, center_y, cell_z) + normal * HALF_CUBE;
                    let piece = if normal_id == 0 || normal_id == 1 {
                        CanopyPiece {
                            kind: PieceKind::Vertical,
                            center: [face_center.x, face_center.y, cell_z],
                            half: [CANOPY_PLANK_THICKNESS * 0.5, panel_half_v, panel_half_u],
                        }
                    } else {
                        CanopyPiece {
                            kind: PieceKind::Vertical,
                            center: [cell_x, face_center.y, face_center.z],
                            half: [panel_half_u, panel_half_v, CANOPY_PLANK_THICKNESS * 0.5],
                        }
                    };
                    pieces.push(piece);
                    continue;
                }
                let gap = region_gap(seed, face_key);
                let vertical_span = vertical_leaf_span(gap);
                let width_u = CUBE * merged_cells as f32;
                let tangent_center = if tangent_x {
                    (ix as f32 + (merged_cells as f32 - 1.0)) * HALF_CUBE
                } else {
                    (iz as f32 + (merged_cells as f32 - 1.0)) * HALF_CUBE
                };
                let rects = bsp_rects(seed, face_key, width_u, vertical_span, gap, detailed);
                let largest = rects
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.area().total_cmp(&b.1.area()))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                for (r_index, rect) in rects.iter().enumerate() {
                    if rects.len() > 1
                        && r_index != largest
                        && rand_unit(seed, face_key, 500 + r_index as u64) < 0.12
                    {
                        continue;
                    }
                    let half_u = rect.width_u() * 0.5 - gap * 0.5;
                    let half_v = rect.width_v() * 0.5 - gap * 0.5;
                    if half_u <= 0.02 || half_v <= 0.02 {
                        continue;
                    }
                    let stagger = pick_step(seed, face_key, 1000 + r_index as u64, -0.45, 0.15, 7);
                    let center = if tangent_x {
                        Vec3::new(
                            tangent_center + rect.center_u(),
                            center_y + rect.center_v(),
                            cell_z + normal.z * (HALF_CUBE + stagger),
                        )
                    } else {
                        Vec3::new(
                            cell_x + normal.x * (HALF_CUBE + stagger),
                            center_y + rect.center_v(),
                            tangent_center + rect.center_u(),
                        )
                    };
                    let piece = if normal_id == 0 || normal_id == 1 {
                        CanopyPiece {
                            kind: PieceKind::Vertical,
                            center: [center.x, center.y, center.z],
                            half: [CANOPY_PLANK_THICKNESS * 0.5, half_v, half_u],
                        }
                    } else {
                        CanopyPiece {
                            kind: PieceKind::Vertical,
                            center: [center.x, center.y, center.z],
                            half: [half_u, half_v, CANOPY_PLANK_THICKNESS * 0.5],
                        }
                    };
                    if pieces.iter().any(|other| piece.overlaps_3d(other)) {
                        continue;
                    }
                    pieces.push(piece);
                }
            }
        }

        // Tier floor: adjacent available cells merge into 2×2 or 1×2 blocks
        // with `CROSS_CELL_MERGE_CHANCE`, then each region is BSP-cut into
        // uneven boards (never a regular grid). Big-hole cells stay empty.
        let regions = if detailed {
            merge_floor_cells(seed, layer_index, cells, &hole)
        } else {
            cells
                .difference(&hole)
                .map(|&(ix, iz)| FloorRegion {
                    center_x: ix as f32 * HALF_CUBE,
                    center_z: iz as f32 * HALF_CUBE,
                    width_u: CUBE,
                    width_v: CUBE,
                })
                .collect()
        };
        for region in regions {
            let floor_key = 950u64
                .wrapping_add(layer_index as u64 * 2003)
                .wrapping_add((region.center_x.to_bits() as u64).wrapping_mul(37))
                .wrapping_add((region.center_z.to_bits() as u64).wrapping_mul(173));
            push_floor_panels(
                seed,
                floor_key,
                region.center_x,
                region.center_z,
                region.width_u,
                region.width_v,
                layer_top,
                detailed,
                platform_thickness(kind),
                &mut pieces,
            );
        }
    }
    let supports = pieces
        .iter()
        .filter(|piece| piece.kind == PieceKind::Horizontal)
        .map(|piece| CanopySupport {
            x: piece.center[0],
            z: piece.center[2],
            hx: piece.half[0],
            hz: piece.half[2],
            top: piece.center[1] + piece.half[1],
        })
        .collect();
    let trunk_top = base_y + (layers.len() as f32 - 0.75) * LAYER_HEIGHT;
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports,
            trunk_top,
        },
        lod,
    )
}

/// Conifer leaf layer: 1/2-foot square vertical sticks with random density and
/// stagger, no horizontal top/bottom panels; layer tops supply support.
fn generate_conifer(seed: u64, kind: VegetationKind, scale: f32, lod: CanopyLod) -> CanopyLayout {
    let detailed = lod == CanopyLod::Detailed;
    let tier_count = if lod == CanopyLod::Distant {
        1
    } else {
        CONIFER_TIERS
    };
    let base_y = snap((2.10 + 0.15 * (scale - 1.0)).clamp(1.80, 2.40));
    let spacing = CONIFER_TIER_SPACING;
    let mut pieces: Vec<CanopyPiece> = Vec::new();
    for tier in 0..tier_count {
        let radius = conifer_radius(tier, CONIFER_TIERS);
        let floor_top = base_y + tier as f32 * spacing;
        let tier_key = 9000u64.wrapping_add(tier as u64 * 7919);

        // Short vertical sticks around the square perimeter (one ring at
        // current tuning); far LOD keeps one coarse ring for performance.
        let ring_layers = if detailed { CONIFER_RING_LAYERS } else { 1 };
        let stick_size = if detailed {
            CONIFER_STICK_SIZE
        } else {
            BAR_SIZE
        };
        let stick_spacing = if detailed {
            CONIFER_STICK_SPACING
        } else {
            CONIFER_STICK_SPACING * 2.0
        };
        let keep_chance = if detailed {
            CONIFER_STICK_KEEP_CHANCE
        } else {
            1.0
        };
        let stick_half_y = CONIFER_STICK_HEIGHT * 0.5;
        let stick_center_y = floor_top - spacing * 0.5;
        for ring in 0..ring_layers {
            let ring_radius = (radius - ring as f32 * CONIFER_RING_GAP).max(stick_size * 0.5);
            let perimeter = 8.0 * ring_radius;
            let slots = (perimeter / stick_spacing).round().max(4.0) as usize;
            let ring_key = tier_key.wrapping_add(ring as u64 * 50_000);
            for slot in 0..slots {
                let keep =
                    slot == 0 || rand_unit(seed, ring_key, 1000 + slot as u64) <= keep_chance;
                if !keep {
                    continue;
                }
                let phase = slot as f32 + 0.5 + ring as f32 * 0.5;
                let distance = phase / slots as f32 * perimeter;
                let (x, z) = conifer_perimeter_point(ring_radius, distance);
                pieces.push(CanopyPiece {
                    kind: PieceKind::Vertical,
                    center: [x, stick_center_y, z],
                    half: [stick_size * 0.5, stick_half_y, stick_size * 0.5],
                });
            }
        }

        // Horizontal floor boards stay strictly inside the innermost stick
        // ring (their outer edge is inset from the stick inner edge).
        let innermost_radius = radius - (ring_layers - 1) as f32 * CONIFER_RING_GAP;
        let board_half = innermost_radius - stick_size;
        if board_half > MIN_VISIBLE_DIM * 0.5 {
            let width = board_half * 2.0;
            let n = (width / CUBE).ceil().max(1.0) as i32;
            let cell = width / n as f32;
            let mut cells = CellSet::new();
            for ix in 0..n {
                for iz in 0..n {
                    cells.insert((ix, iz));
                }
            }
            let hole = make_big_hole(seed, 100 + tier, &cells);
            for &(ix, iz) in &cells {
                if hole.contains(&(ix, iz)) {
                    continue;
                }
                let cx = -board_half + (ix as f32 + 0.5) * cell;
                let cz = -board_half + (iz as f32 + 0.5) * cell;
                let floor_key = 985u64
                    .wrapping_add(tier as u64 * 3001)
                    .wrapping_add((ix as u64).wrapping_mul(41))
                    .wrapping_add((iz as u64).wrapping_mul(181));
                push_floor_panels(
                    seed,
                    floor_key,
                    cx,
                    cz,
                    cell,
                    cell,
                    floor_top,
                    detailed,
                    platform_thickness(kind),
                    &mut pieces,
                );
            }
        }
    }
    let supports = pieces
        .iter()
        .filter(|piece| piece.kind == PieceKind::Horizontal)
        .map(|piece| CanopySupport {
            x: piece.center[0],
            z: piece.center[2],
            hx: piece.half[0],
            hz: piece.half[2],
            top: piece.center[1] + piece.half[1],
        })
        .collect();
    let trunk_top = base_y + (CONIFER_TIERS as f32 - 1.0) * spacing;
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports,
            trunk_top,
        },
        lod,
    )
}

fn generate_palm(seed: u64, kind: VegetationKind, scale: f32, lod: CanopyLod) -> CanopyLayout {
    let base_top = snap((2.25 + 0.15 * (scale - 1.0)).clamp(2.0, 2.6));
    let tiers = 2 + (rand_unit(seed, 77, 1) * 2.0).floor() as usize; // 2 or 3
    let tier_count = if lod == CanopyLod::Distant {
        1.min(tiers)
    } else {
        tiers
    };
    let tier_gap = 1.05;
    let length = ARM_LENGTH * 2.0;
    let width = ARM_LENGTH * 0.5;
    let hole = snap((0.22 * scale.clamp(0.85, 1.25) + 0.15).max(0.30));
    let mut pieces = Vec::new();
    let mut supports = Vec::new();
    for tier in 0..tier_count {
        let top = snap(base_top + tier as f32 * tier_gap);
        let phase = if rand_unit(seed, 80 + tier as u64, 1) > 0.5 {
            0usize
        } else {
            1usize
        };
        for arm in 0..4usize {
            let (dx, dz) = cardinal((arm + phase) % 4);
            let long_axis_x = dx != 0.0;
            let reach = hole + length * 0.5 + 0.20 + 0.15 * tier as f32;
            let lateral = snap(rand_signed(seed, 100 + tier as u64 * 10 + arm as u64, 1) * 0.25);
            let cx = snap(dx * reach + if dx == 0.0 { lateral } else { 0.0 });
            let cz = snap(dz * reach + if dz == 0.0 { lateral } else { 0.0 });
            let rect = Rect {
                cx,
                cz,
                hx: if long_axis_x {
                    length * 0.5
                } else {
                    width * 0.5
                },
                hz: if long_axis_x {
                    width * 0.5
                } else {
                    length * 0.5
                },
            };
            let piece = horizontal(rect, top);
            supports.push(CanopySupport {
                x: rect.cx,
                z: rect.cz,
                hx: rect.hx,
                hz: rect.hz,
                top,
            });
            pieces.push(piece);
        }
    }
    let trunk_top = pieces
        .iter()
        .map(|piece| piece.center[1] + piece.half[1])
        .fold(2.0, f32::max)
        + 0.45;
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports,
            trunk_top,
        },
        lod,
    )
}

/// Reed block mode: a cluster of thin square stalks with small block seed
/// heads and a few horizontal leaf planks; no collision.
fn generate_reeds_block(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
) -> CanopyLayout {
    let mut pieces = Vec::new();
    let stalks = 6 + (rand_unit(seed, 1, 1) * 4.0).floor() as usize;
    let mut max_y = 0.4f32;
    for index in 0..stalks {
        let i = index as u64;
        let angle = std::f32::consts::TAU * index as f32 / stalks as f32
            + rand_signed(seed, 10 + i, 1) * 0.55;
        let radius = (0.04 + 0.16 * rand_unit(seed, 20 + i, 1)) * scale;
        let x = angle.cos() * radius;
        let z = angle.sin() * radius;
        let height = (0.95 + 0.75 * rand_unit(seed, 30 + i, 1)) * scale;
        let width = (0.025 + 0.02 * rand_unit(seed, 40 + i, 1)) * scale;
        pieces.push(CanopyPiece {
            kind: PieceKind::Vertical,
            center: [x, height * 0.5, z],
            half: [width * 0.5, height * 0.5, width * 0.5],
        });
        let head_height = (0.10 + 0.08 * rand_unit(seed, 50 + i, 1)) * scale;
        pieces.push(CanopyPiece {
            kind: PieceKind::Vertical,
            center: [x, height + head_height * 0.5, z],
            half: [width * 0.62, head_height * 0.5, width * 0.62],
        });
        if rand_unit(seed, 60 + i, 1) > 0.35 {
            let (dx, dz) = cardinal((index + (rand_unit(seed, 70 + i, 1) * 4.0) as usize) % 4);
            let length = (0.18 + 0.16 * rand_unit(seed, 80 + i, 1)) * scale;
            let leaf_y = (height * 0.58).max(0.2 * scale);
            pieces.push(CanopyPiece {
                kind: PieceKind::Horizontal,
                center: [x + dx * length * 0.5, leaf_y, z + dz * length * 0.5],
                half: [
                    if dx != 0.0 {
                        length * 0.5
                    } else {
                        0.04 * scale
                    },
                    0.02 * scale,
                    if dz != 0.0 {
                        length * 0.5
                    } else {
                        0.04 * scale
                    },
                ],
            });
        }
        max_y = max_y.max(height + head_height);
    }
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports: Vec::new(),
            trunk_top: max_y,
        },
        lod,
    )
}

/// Fern block mode: low radial fronds made of stepped flat planks.
fn generate_fern_block(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
) -> CanopyLayout {
    let mut pieces = Vec::new();
    let fronds = 5 + (rand_unit(seed, 101, 1) * 4.0).floor() as usize;
    let mut max_y = 0.2f32;
    let stem = (0.16 + 0.08 * rand_unit(seed, 102, 1)) * scale;
    pieces.push(CanopyPiece {
        kind: PieceKind::Vertical,
        center: [0.0, stem * 0.5, 0.0],
        half: [0.035 * scale, stem * 0.5, 0.035 * scale],
    });
    for frond in 0..fronds {
        let i = frond as u64;
        let (dx, dz) = cardinal(frond + (rand_unit(seed, 110 + i, 1) * 4.0) as usize);
        let base_y = (0.18 + 0.10 * rand_unit(seed, 120 + i, 1)) * scale;
        let length = (0.20 + 0.14 * rand_unit(seed, 130 + i, 1)) * scale;
        let width = 0.085 * scale;
        for segment in 0..2 {
            let s = segment as f32;
            let seg_len = length * if segment == 0 { 0.55 } else { 0.45 };
            let center_dist = length * if segment == 0 { 0.28 } else { 0.78 };
            let y = (base_y + 0.06 * scale) - s * 0.10 * scale;
            pieces.push(CanopyPiece {
                kind: PieceKind::Horizontal,
                center: [
                    dx * (center_dist + seg_len * 0.5),
                    y.max(0.03 * scale),
                    dz * (center_dist + seg_len * 0.5),
                ],
                half: [
                    if dx != 0.0 {
                        seg_len * 0.5
                    } else {
                        width * 0.5
                    },
                    0.025 * scale,
                    if dz != 0.0 {
                        seg_len * 0.5
                    } else {
                        width * 0.5
                    },
                ],
            });
            max_y = max_y.max(y + 0.05 * scale);
        }
    }
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports: Vec::new(),
            trunk_top: max_y.max(0.3 * scale),
        },
        lod,
    )
}

/// Flower block mode: square stem blocks plus a small cube head and block
/// petals around it.
fn generate_flower_block(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
) -> CanopyLayout {
    let mut pieces = Vec::new();
    let height = (0.52 + 0.28 * rand_unit(seed, 201, 1)) * scale;
    let stem_w = (0.035 + 0.015 * rand_unit(seed, 202, 1)) * scale;
    let segments = if lod == CanopyLod::Detailed { 2 } else { 1 };
    for segment in 0..segments {
        let seg_h = height / segments as f32;
        pieces.push(CanopyPiece {
            kind: PieceKind::Vertical,
            center: [
                rand_signed(seed, 210 + segment as u64, 1) * 0.015 * scale,
                seg_h * (segment as f32 + 0.5),
                rand_signed(seed, 220 + segment as u64, 1) * 0.015 * scale,
            ],
            half: [stem_w * 0.5, seg_h * 0.5, stem_w * 0.5],
        });
    }
    let head_y = height;
    let head = 0.085 * scale;
    pieces.push(CanopyPiece {
        kind: PieceKind::Vertical,
        center: [0.0, head_y, 0.0],
        half: [head * 0.5, head * 0.5, head * 0.5],
    });
    let petals = if lod == CanopyLod::Detailed { 6 } else { 4 };
    let petal_size = 0.07 * scale;
    let reach = 0.10 * scale;
    for petal in 0..petals {
        let (dx, dz) = if petals == 4 {
            cardinal(petal)
        } else {
            let angle = std::f32::consts::TAU * petal as f32 / petals as f32;
            (angle.cos(), angle.sin())
        };
        pieces.push(CanopyPiece {
            kind: PieceKind::Horizontal,
            center: [dx * reach, head_y + 0.01 * scale, dz * reach],
            half: [petal_size * 0.5, petal_size * 0.35, petal_size * 0.5],
        });
    }
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports: Vec::new(),
            trunk_top: head_y + head,
        },
        lod,
    )
}

/// Grass/tall grass block mode: convert the 1-inch pillar cluster into shared
/// canopy pieces so seasonal and winter materials apply uniformly.
fn generate_grass_block(
    seed: u64,
    kind: VegetationKind,
    scale: f32,
    lod: CanopyLod,
) -> CanopyLayout {
    let cluster_seed = seed ^ 0x6772_6173_7300;
    let cluster = if kind == VegetationKind::TallGrass {
        GrassCluster::generate_tall(cluster_seed)
    } else {
        GrassCluster::generate(cluster_seed)
    };
    let pieces: Vec<CanopyPiece> = cluster
        .pieces()
        .into_iter()
        .map(|(center, half)| CanopyPiece {
            kind: PieceKind::Vertical,
            center: [center[0] * scale, center[1] * scale, center[2] * scale],
            half: [half[0] * scale, half[1] * scale, half[2] * scale],
        })
        .collect();
    simplify_layout(
        CanopyLayout {
            kind,
            pieces,
            supports: Vec::new(),
            trunk_top: cluster.max_height() * scale,
        },
        lod,
    )
}

impl CanopyLayout {
    pub(crate) fn build_meshes(&self, sun: Vec3) -> CanopyMeshes {
        let sun = sun.try_normalize().unwrap_or(Vec3::Y);
        let mut lit = FlatMesh::default();
        let mut shadow = FlatMesh::default();
        let mut lit_floor = FlatMesh::default();
        let mut shadow_floor = FlatMesh::default();
        let mut outline = FlatMesh::default();
        let mut outline_floor = FlatMesh::default();
        let mut edge_lines: Vec<[f32; 3]> = Vec::new();
        for piece in &self.pieces {
            let center = Vec3::from_array(piece.center);
            let half = Vec3::from_array(piece.half);
            let is_floor = piece.kind == PieceKind::Horizontal;
            let single = half.x.abs() < 1e-4 || half.y.abs() < 1e-4 || half.z.abs() < 1e-4;
            if single {
                if is_floor {
                    push_single_face(&mut lit_floor, &mut shadow_floor, center, half, sun);
                } else {
                    push_single_face(&mut lit, &mut shadow, center, half, sun);
                }
                push_single_face_edge_lines(&mut edge_lines, center, half);
                continue;
            }
            if is_floor {
                push_box_faces(&mut lit_floor, &mut shadow_floor, center, half, sun);
            } else {
                push_box_faces(&mut lit, &mut shadow, center, half, sun);
            }
            // Keep outlines visible on tiny pieces (1-inch grass pillars,
            // thin conifer sticks) instead of clamping them to a few mm.
            let margin = OUTLINE_MARGIN.min(half.min_element() * 0.8);
            if is_floor {
                push_box_faces(
                    &mut FlatMesh::default(),
                    &mut outline_floor,
                    center,
                    half + Vec3::splat(margin),
                    Vec3::ZERO,
                );
            } else {
                push_box_faces(
                    &mut FlatMesh::default(),
                    &mut outline,
                    center,
                    half + Vec3::splat(margin),
                    Vec3::ZERO,
                );
            }
            push_box_edge_lines(&mut edge_lines, center, half);
        }
        let mut winter_leaf = lit.clone();
        winter_leaf.append(shadow.clone());
        let mut winter_floor = lit_floor.clone();
        winter_floor.append(shadow_floor.clone());
        CanopyMeshes {
            lit: lit.into_bevy(),
            shadow: shadow.into_bevy(),
            lit_floor: lit_floor.into_bevy(),
            shadow_floor: shadow_floor.into_bevy(),
            outline: outline.into_bevy(),
            outline_floor: outline_floor.into_bevy(),
            winter_leaf: winter_leaf.into_bevy(),
            winter_floor: winter_floor.into_bevy(),
            contour: FlatMesh::default().into_bevy(),
            contour_floor: FlatMesh::default().into_bevy(),
            edges: edge_lines_mesh(&edge_lines),
        }
    }

    pub(crate) fn platforms(&self, origin: Vec3) -> Vec<CanopyPlatform> {
        self.supports
            .iter()
            .map(|support| CanopyPlatform {
                center: [origin.x + support.x, origin.z + support.z],
                half: [support.hx, support.hz],
                top: origin.y + support.top,
                thickness: 0.15,
            })
            .collect()
    }

    /// Thickened omni horizontal blocks are solid cover/obstacles (full
    /// collision boxes), distinct from the thin one-way floor platforms.
    pub(crate) fn solid_boxes(&self, origin: Vec3) -> Vec<CollisionBox> {
        let base = platform_thickness(self.kind);
        self.pieces
            .iter()
            .filter(|piece| {
                piece.kind == PieceKind::Horizontal && piece.half[1] * 2.0 - base > 0.05
            })
            .map(|piece| CollisionBox {
                center: [origin.x + piece.center[0], origin.z + piece.center[2]],
                half: [piece.half[0], piece.half[2]],
                rotation: 0.0,
                bottom: origin.y + piece.center[1] - piece.half[1],
                top: origin.y + piece.center[1] + piece.half[1],
            })
            .collect()
    }

    /// Vertical bars only occlude sight; kept for a future line-of-sight query.
    pub(crate) fn boards(&self, _origin: Vec3) -> Vec<CanopyBoard> {
        Vec::new()
    }
}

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

/// Zero-thickness leaf plane: one quad on the plane whose half extent is zero.
fn push_single_face(
    lit: &mut FlatMesh,
    shadow: &mut FlatMesh,
    center: Vec3,
    half: Vec3,
    sun: Vec3,
) {
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;
    let (normal, a, b, c, d) = if half.y.abs() < 1e-4 {
        (
            Vec3::Y,
            Vec3::new(x0, center.y, z0),
            Vec3::new(x1, center.y, z0),
            Vec3::new(x1, center.y, z1),
            Vec3::new(x0, center.y, z1),
        )
    } else if half.x.abs() < 1e-4 {
        (
            Vec3::X,
            Vec3::new(center.x, y0, z0),
            Vec3::new(center.x, y0, z1),
            Vec3::new(center.x, y1, z1),
            Vec3::new(center.x, y1, z0),
        )
    } else {
        (
            Vec3::Z,
            Vec3::new(x0, y0, center.z),
            Vec3::new(x1, y0, center.z),
            Vec3::new(x1, y1, center.z),
            Vec3::new(x0, y1, center.z),
        )
    };
    let target = if sun != Vec3::ZERO && normal.dot(sun) > 0.0 {
        &mut *lit
    } else {
        &mut *shadow
    };
    target.triangle(a, b, c, normal);
    target.triangle(a, c, d, normal);
}

/// Four line pairs around a zero-thickness leaf plane, used for leafless
/// winter LOD borders.
fn push_single_face_edge_lines(lines: &mut Vec<[f32; 3]>, center: Vec3, half: Vec3) {
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;
    let corners: Vec<[f32; 3]> = if half.y.abs() < 1e-4 {
        vec![
            [x0, center.y, z0],
            [x1, center.y, z0],
            [x1, center.y, z1],
            [x0, center.y, z1],
        ]
    } else if half.x.abs() < 1e-4 {
        vec![
            [center.x, y0, z0],
            [center.x, y0, z1],
            [center.x, y1, z1],
            [center.x, y1, z0],
        ]
    } else {
        vec![
            [x0, y0, center.z],
            [x1, y0, center.z],
            [x1, y1, center.z],
            [x0, y1, center.z],
        ]
    };
    for index in 0..4 {
        lines.push(corners[index]);
        lines.push(corners[(index + 1) % 4]);
    }
}

/// Twelve thin line pairs along a box's edges, used for leafless winter trees.
fn push_box_edge_lines(lines: &mut Vec<[f32; 3]>, center: Vec3, half: Vec3) {
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;
    for (y, z) in [(y0, z0), (y0, z1), (y1, z0), (y1, z1)] {
        lines.push([x0, y, z]);
        lines.push([x1, y, z]);
    }
    for (x, z) in [(x0, z0), (x0, z1), (x1, z0), (x1, z1)] {
        lines.push([x, y0, z]);
        lines.push([x, y1, z]);
    }
    for (x, y) in [(x0, y0), (x0, y1), (x1, y0), (x1, y1)] {
        lines.push([x, y, z0]);
        lines.push([x, y, z1]);
    }
}

fn edge_lines_mesh(lines: &[[f32; 3]]) -> BevyMesh {
    let mut mesh = BevyMesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default());
    if !lines.is_empty() {
        let count = lines.len();
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_POSITION,
            VertexAttributeValues::Float32x3(lines.to_vec()),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_NORMAL,
            VertexAttributeValues::Float32x3(vec![[0.0, 1.0, 0.0]; count]),
        );
        mesh.insert_attribute(
            BevyMesh::ATTRIBUTE_UV_0,
            VertexAttributeValues::Float32x2(vec![[0.0, 0.0]; count]),
        );
    }
    mesh
}

pub(crate) struct LudifexCanopyPlugin;

impl Plugin for LudifexCanopyPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy::pbr::MaterialPlugin::<WinterDepthMaterial>::default())
            .init_resource::<CanopySun>()
            .init_resource::<CanopyRuntime>()
            .insert_resource(CanopySeason::from_env())
            .insert_resource(Weather::from_env())
            .add_systems(Update, (check_canopy_sunlight, apply_canopy_season));
    }
}

/// Centred unit cube (edge length 1 at the origin), shared by flying trunks
/// and canopy debris cubes.
pub(crate) fn unit_cube_mesh() -> BevyMesh {
    let mut mesh = FlatMesh::default();
    let h = 0.5f32;
    let x0 = -h;
    let x1 = h;
    let y0 = -h;
    let y1 = h;
    let z0 = -h;
    let z1 = h;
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
        mesh.triangle(a, b, c, normal);
        mesh.triangle(a, c, d, normal);
    }
    mesh.into_bevy()
}

/// Octagonal timber trunk prism reaching from the ground into the canopy.
/// `width` is the across-vertices diameter and matches the square collision
/// box's width closely.
pub(crate) fn octagonal_trunk_mesh(width: f32, height: f32) -> BevyMesh {
    let mut mesh = FlatMesh::default();
    let radius = width * 0.5;
    let sides = 8usize;
    let ring_point = |index: usize, y: f32| {
        let angle = index as f32 / sides as f32 * std::f32::consts::TAU;
        Vec3::new(angle.cos() * radius, y, angle.sin() * radius)
    };
    for side in 0..sides {
        let next = (side + 1) % sides;
        let a = ring_point(side, 0.0);
        let b = ring_point(next, 0.0);
        let c = ring_point(next, height);
        let d = ring_point(side, height);
        let normal = (a + b).normalize_or_zero();
        mesh.triangle(a, b, c, normal);
        mesh.triangle(a, c, d, normal);
    }
    let top_center = Vec3::new(0.0, height, 0.0);
    for side in 0..sides {
        let next = (side + 1) % sides;
        mesh.triangle(
            top_center,
            ring_point(side, height),
            ring_point(next, height),
            Vec3::Y,
        );
    }
    let bottom_center = Vec3::ZERO;
    for side in 0..sides {
        let next = (side + 1) % sides;
        mesh.triangle(
            bottom_center,
            ring_point(next, 0.0),
            ring_point(side, 0.0),
            Vec3::NEG_Y,
        );
    }
    mesh.into_bevy()
}

pub(crate) fn spawn_canopy(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &CanopyMaterials,
    layout: CanopyLayout,
    origin: Vec3,
    season: CanopySeason,
    weather: Weather,
) -> Entity {
    let sun = CanopySun::default().normalized();
    let built = layout.build_meshes(sun);
    let (bounds_center, bounds_half) = {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for piece in &layout.pieces {
            let center = Vec3::from_array(piece.center);
            let half = Vec3::from_array(piece.half);
            min = min.min(center - half);
            max = max.max(center + half);
        }
        if min.x.is_finite() && max.x.is_finite() {
            ((min + max) * 0.5, (max - min) * 0.5 + Vec3::splat(0.04))
        } else {
            (Vec3::ZERO, Vec3::ZERO)
        }
    };
    let empty = |mesh: &BevyMesh| mesh.attribute(BevyMesh::ATTRIBUTE_POSITION).is_none();
    let lit_empty = empty(&built.lit);
    let shadow_empty = empty(&built.shadow);
    let lit_floor_empty = empty(&built.lit_floor);
    let shadow_floor_empty = empty(&built.shadow_floor);
    let outline_empty = empty(&built.outline);
    let outline_floor_empty = empty(&built.outline_floor);
    let contour_empty = empty(&built.contour);
    let contour_floor_empty = empty(&built.contour_floor);
    let winter_leaf_empty = empty(&built.winter_leaf);
    let winter_floor_empty = empty(&built.winter_floor);
    let edges_empty = empty(&built.edges);
    let lit_mesh = if lit_empty {
        Handle::default()
    } else {
        meshes.add(built.lit)
    };
    let shadow_mesh = if shadow_empty {
        Handle::default()
    } else {
        meshes.add(built.shadow)
    };
    let lit_floor_mesh = if lit_floor_empty {
        Handle::default()
    } else {
        meshes.add(built.lit_floor)
    };
    let shadow_floor_mesh = if shadow_floor_empty {
        Handle::default()
    } else {
        meshes.add(built.shadow_floor)
    };
    let outline_mesh = if outline_empty {
        Handle::default()
    } else {
        meshes.add(built.outline)
    };
    let outline_floor_mesh = if outline_floor_empty {
        Handle::default()
    } else {
        meshes.add(built.outline_floor)
    };
    let contour_mesh = if contour_empty {
        Handle::default()
    } else {
        meshes.add(built.contour)
    };
    let contour_floor_mesh = if contour_floor_empty {
        Handle::default()
    } else {
        meshes.add(built.contour_floor)
    };
    let winter_leaf_mesh = if winter_leaf_empty {
        Handle::default()
    } else {
        meshes.add(built.winter_leaf)
    };
    let winter_floor_mesh = if winter_floor_empty {
        Handle::default()
    } else {
        meshes.add(built.winter_floor)
    };
    let edges_mesh = if edges_empty {
        Handle::default()
    } else {
        meshes.add(built.edges)
    };
    let lit_material = materials
        .lit
        .get(&(season, layout.kind))
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    let shadow_material = materials
        .shadow
        .get(&(season, layout.kind))
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    // Visibility comes from the shared season/weather policy.
    let look = canopy_look(season, weather, layout.kind);
    let vis = |shown: bool| {
        if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    let leaf_visible = vis(look.leaf_faces);
    let leaf_outline_visible = vis(look.leaf_outline);
    let leaf_haze_visible = vis(look.leaf_haze);
    let leaf_contour_visible = vis(look.leaf_contour);
    let floor_visible = vis(look.floor_faces);
    let floor_outline_visible = vis(look.floor_outline);
    let floor_haze_visible = vis(look.floor_haze);
    let floor_outline_depth_visible = vis(look.floor_haze);
    let floor_contour_visible = vis(look.floor_contour);
    let outline_material = if look.leaf_haze {
        materials.outline_winter.clone()
    } else {
        materials.outline.clone()
    };
    let floor_outline_material = if look.floor_haze {
        materials.outline_winter.clone()
    } else {
        materials.outline.clone()
    };
    let lit_floor_material = if look.snow_floor {
        materials.floor_snow.clone()
    } else {
        lit_material.clone()
    };
    let shadow_floor_material = if look.snow_floor {
        materials.floor_snow.clone()
    } else {
        shadow_material.clone()
    };
    let root = commands
        .spawn((
            Transform::from_translation(origin),
            Visibility::Inherited,
            crate::occlusion::OccluderBounds {
                center: bounds_center,
                half: bounds_half,
            },
        ))
        .id();
    let spawn_child = |commands: &mut Commands,
                       handle: Handle<BevyMesh>,
                       is_empty: bool,
                       material: Handle<StandardMaterial>,
                       visibility: Visibility|
     -> Entity {
        if is_empty {
            commands.spawn((visibility,)).id()
        } else {
            commands
                .spawn((Mesh3d(handle), MeshMaterial3d(material), visibility))
                .id()
        }
    };
    let outline_child = spawn_child(
        commands,
        outline_mesh.clone(),
        outline_empty,
        outline_material,
        leaf_outline_visible,
    );
    let outline_floor_child = spawn_child(
        commands,
        outline_floor_mesh.clone(),
        outline_floor_empty,
        floor_outline_material,
        floor_outline_visible,
    );
    let contour_child = spawn_child(
        commands,
        contour_mesh,
        contour_empty,
        materials.contour.clone(),
        leaf_contour_visible,
    );
    let winter_leaf_child = if winter_leaf_empty {
        commands.spawn((leaf_haze_visible,)).id()
    } else {
        commands
            .spawn((
                Mesh3d(winter_leaf_mesh.clone()),
                MeshMaterial3d(materials.winter_leaf.clone()),
                leaf_haze_visible,
            ))
            .id()
    };
    let winter_floor_child = if winter_floor_empty {
        commands.spawn((floor_haze_visible,)).id()
    } else {
        commands
            .spawn((
                Mesh3d(winter_floor_mesh.clone()),
                MeshMaterial3d(materials.winter_leaf.clone()),
                floor_haze_visible,
            ))
            .id()
    };
    let winter_leaf_depth_child = if winter_leaf_empty {
        commands.spawn((leaf_haze_visible,)).id()
    } else {
        commands
            .spawn((
                Mesh3d(winter_leaf_mesh.clone()),
                MeshMaterial3d(materials.winter_depth.clone()),
                leaf_haze_visible,
            ))
            .id()
    };
    let winter_floor_depth_child = if winter_floor_empty {
        commands.spawn((floor_outline_depth_visible,)).id()
    } else {
        commands
            .spawn((
                Mesh3d(winter_floor_mesh.clone()),
                MeshMaterial3d(materials.winter_depth.clone()),
                floor_outline_depth_visible,
            ))
            .id()
    };
    let contour_floor_child = spawn_child(
        commands,
        contour_floor_mesh,
        contour_floor_empty,
        materials.contour.clone(),
        floor_contour_visible,
    );
    let shadow_child = spawn_child(
        commands,
        shadow_mesh.clone(),
        shadow_empty,
        shadow_material.clone(),
        leaf_visible,
    );
    let lit_child = spawn_child(
        commands,
        lit_mesh.clone(),
        lit_empty,
        lit_material.clone(),
        leaf_visible,
    );
    let shadow_floor_child = spawn_child(
        commands,
        shadow_floor_mesh.clone(),
        shadow_floor_empty,
        shadow_floor_material,
        floor_visible,
    );
    let lit_floor_child = spawn_child(
        commands,
        lit_floor_mesh.clone(),
        lit_floor_empty,
        lit_floor_material,
        floor_visible,
    );
    let edges_child = spawn_child(
        commands,
        edges_mesh,
        edges_empty,
        materials.edges.clone(),
        Visibility::Hidden,
    );
    commands.entity(root).add_children(&[
        outline_child,
        outline_floor_child,
        winter_leaf_child,
        winter_floor_child,
        winter_leaf_depth_child,
        winter_floor_depth_child,
        contour_child,
        contour_floor_child,
        shadow_child,
        lit_child,
        lit_floor_child,
        shadow_floor_child,
        edges_child,
    ]);
    commands.entity(root).insert(CanopyVisual {
        layout,
        lit_mesh,
        shadow_mesh,
        lit_floor_mesh,
        shadow_floor_mesh,
        outline_child,
        outline_floor_child,
        winter_leaf_child,
        winter_floor_child,
        winter_leaf_depth_child,
        winter_floor_depth_child,
        contour_child,
        contour_floor_child,
        shadow_child,
        lit_child,
        lit_floor_child,
        shadow_floor_child,
        edges_child,
    });
    root
}

fn apply_canopy_season(
    season: Res<CanopySeason>,
    weather: Res<Weather>,
    materials: Option<Res<CanopyMaterials>>,
    visuals: Query<&CanopyVisual>,
    mut visibility_nodes: Query<&mut Visibility>,
    mut material_nodes: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    if !season.is_changed() && !weather.is_changed() {
        return;
    }
    let Some(materials) = materials else {
        return;
    };
    let vis = |shown: bool| {
        if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for visual in &visuals {
        let look = canopy_look(*season, *weather, visual.layout.kind);
        let set_vis = |nodes: &mut Query<&mut Visibility>, entity: Entity, shown: bool| {
            if let Ok(mut visibility) = nodes.get_mut(entity) {
                *visibility = vis(shown);
            }
        };
        set_vis(
            &mut visibility_nodes,
            visual.outline_child,
            look.leaf_outline,
        );
        set_vis(
            &mut visibility_nodes,
            visual.outline_floor_child,
            look.floor_outline,
        );
        set_vis(
            &mut visibility_nodes,
            visual.winter_leaf_child,
            look.leaf_haze,
        );
        set_vis(
            &mut visibility_nodes,
            visual.winter_floor_child,
            look.floor_haze,
        );
        set_vis(
            &mut visibility_nodes,
            visual.winter_leaf_depth_child,
            look.leaf_haze,
        );
        set_vis(
            &mut visibility_nodes,
            visual.winter_floor_depth_child,
            look.floor_haze,
        );
        set_vis(
            &mut visibility_nodes,
            visual.contour_child,
            look.leaf_contour,
        );
        set_vis(
            &mut visibility_nodes,
            visual.contour_floor_child,
            look.floor_contour,
        );
        set_vis(&mut visibility_nodes, visual.shadow_child, look.leaf_faces);
        set_vis(&mut visibility_nodes, visual.lit_child, look.leaf_faces);
        set_vis(
            &mut visibility_nodes,
            visual.lit_floor_child,
            look.floor_faces,
        );
        set_vis(
            &mut visibility_nodes,
            visual.shadow_floor_child,
            look.floor_faces,
        );
        set_vis(&mut visibility_nodes, visual.edges_child, look.edges);

        let set_mat = |nodes: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
                       entity: Entity,
                       material: &Handle<StandardMaterial>| {
            if let Ok(mut mesh_material) = nodes.get_mut(entity) {
                mesh_material.0 = material.clone();
            }
        };
        let outline = if look.leaf_haze {
            &materials.outline_winter
        } else {
            &materials.outline
        };
        set_mat(&mut material_nodes, visual.outline_child, outline);
        let floor_outline = if look.floor_haze {
            &materials.outline_winter
        } else {
            &materials.outline
        };
        set_mat(
            &mut material_nodes,
            visual.outline_floor_child,
            floor_outline,
        );
        let lit_material = materials.lit.get(&(*season, visual.layout.kind));
        let shadow_material = materials.shadow.get(&(*season, visual.layout.kind));
        if let Some(material) = lit_material {
            set_mat(&mut material_nodes, visual.lit_child, material);
        }
        if let Some(material) = shadow_material {
            set_mat(&mut material_nodes, visual.shadow_child, material);
        }
        if look.snow_floor {
            set_mat(
                &mut material_nodes,
                visual.lit_floor_child,
                &materials.floor_snow,
            );
            set_mat(
                &mut material_nodes,
                visual.shadow_floor_child,
                &materials.floor_snow,
            );
        } else {
            if let Some(material) = lit_material {
                set_mat(&mut material_nodes, visual.lit_floor_child, material);
            }
            if let Some(material) = shadow_material {
                set_mat(&mut material_nodes, visual.shadow_floor_child, material);
            }
        }
    }
}

fn check_canopy_sunlight(
    time: Res<Time>,
    sun: Res<CanopySun>,
    mut runtime: ResMut<CanopyRuntime>,
    visuals: Query<&CanopyVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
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
    for visual in &visuals {
        let built = visual.layout.build_meshes(direction);
        if let Some(mut mesh) = meshes.get_mut(&visual.lit_mesh) {
            *mesh = built.lit;
        }
        if let Some(mut mesh) = meshes.get_mut(&visual.shadow_mesh) {
            *mesh = built.shadow;
        }
        if let Some(mut mesh) = meshes.get_mut(&visual.lit_floor_mesh) {
            *mesh = built.lit_floor;
        }
        if let Some(mut mesh) = meshes.get_mut(&visual.shadow_floor_mesh) {
            *mesh = built.shadow_floor;
        }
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

    fn connected(cells: &CellSet, step: i32) -> bool {
        let mut stack: Vec<(i32, i32)> = vec![*cells.iter().next().unwrap()];
        let mut seen = BTreeSet::new();
        seen.insert(stack[0]);
        while let Some((cx, cz)) = stack.pop() {
            for dx in [-step, 0, step] {
                for dz in [-step, 0, step] {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let next = (cx + dx, cz + dz);
                    if cells.contains(&next) && seen.insert(next) {
                        stack.push(next);
                    }
                }
            }
        }
        seen.len() == cells.len()
    }

    #[test]
    fn canopy_silhouettes_are_connected_and_stacked() {
        assert_eq!(CONIFER_TIERS, 21, "three short tiers per six-foot layer");
        for tier in 0..CONIFER_TIERS - 1 {
            assert!(
                conifer_radius(tier + 1, CONIFER_TIERS) < conifer_radius(tier, CONIFER_TIERS),
                "every upper conifer tier contracts inward"
            );
        }
        assert!(
            CONIFER_TIERS as f32 * CONIFER_TIER_SPACING > 2.5 * CONIFER_BASE_RADIUS * 2.0,
            "new conifer is tall and slim"
        );
        for seed in [1u64, 7, 42, 2026] {
            let broadleaf = broadleaf_layers(seed);
            assert!((3..=5).contains(&broadleaf.len()));
            for cells in &broadleaf {
                assert!(!cells.is_empty());
                assert!(!cells.contains(&(0, 0)));
                assert!(connected(cells, 2));
            }
        }
    }

    #[test]
    fn bsp_leaf_panels_are_asymmetric_varied_and_bounded() {
        let (key, rects) = (0u64..64)
            .find_map(|key| {
                let rects = bsp_rects(17, key, CUBE, CUBE, leaf_gap(), true);
                (rects.len() > 1).then_some((key, rects))
            })
            .expect("some seed key cuts the region into several panels");
        assert!(!rects.is_empty() && rects.len() <= BSP_MAX_PIECES);
        assert_eq!(rects, bsp_rects(17, key, CUBE, CUBE, leaf_gap(), true));
        let areas: Vec<f32> = rects.iter().map(|rect| rect.area()).collect();
        let largest = areas.iter().copied().fold(0.0, f32::max);
        let smallest = areas.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            largest > smallest * 1.4,
            "asymmetric BSP panels differ in area: {areas:?}"
        );
        for rect in &rects {
            assert!(rect.u0 >= -CUBE * 0.5 - 1e-4 && rect.u1 <= CUBE * 0.5 + 1e-4);
            assert!(rect.v0 >= -CUBE * 0.5 - 1e-4 && rect.v1 <= CUBE * 0.5 + 1e-4);
            assert!(rect.width_u() > 0.0 && rect.width_v() > 0.0);
        }
        let lod = bsp_rects(17, 900, CUBE, CUBE, leaf_gap(), false);
        assert_eq!(lod.len(), 1);
    }

    #[test]
    fn leaf_gap_tier_clearance_and_panel_bounds_are_respected() {
        assert!(
            (leaf_gap() - 0.20).abs() < 1e-4,
            "leaf gap defaults to doubled 0.20 m"
        );
        assert!(
            (MIN_VISIBLE_DIM - 0.44).abs() < 1e-4,
            "min visible board side defaults to doubled 0.44 m"
        );
        assert!(
            (BSP_MAX_PANEL_DIM - 2.10).abs() < 1e-4,
            "max visible board side defaults to doubled 2.10 m"
        );
        let gaps: Vec<f32> = (0..64u64).map(|key| region_gap(17, key)).collect();
        assert!(
            gaps.iter()
                .all(|gap| *gap >= leaf_gap() - 1e-4 && *gap <= leaf_gap() * MAX_GAP_MULTIPLIER + 1e-4),
            "region gaps stay between the base gap and its random widening"
        );
        assert!(
            gaps.iter().any(|gap| *gap > leaf_gap() * 1.5),
            "region gaps vary and widen randomly"
        );
        assert!(
            (tier_clearance() - 0.30).abs() < 1e-4,
            "vertical/horizontal clearance defaults to 1 foot"
        );
        let layout = generate_layout(19, VegetationKind::Broadleaf, 1.0);
        let base_y = snap(5.10f32.clamp(4.40, 5.80));
        let mut vertical_count = 0usize;
        for piece in &layout.pieces {
            let (w, h) = if piece.kind == PieceKind::Vertical {
                (piece.half[0].max(piece.half[2]) * 2.0, piece.half[1] * 2.0)
            } else {
                (piece.half[0] * 2.0, piece.half[2] * 2.0)
            };
            assert!(
                w.max(h) <= BSP_MAX_PANEL_DIM + 0.18,
                "board stays bounded: {w} x {h}"
            );
            let aspect = (w / h).max(h / w);
            assert!(
                aspect <= 2.5,
                "ordinary trees avoid long narrow strips: {w} x {h}"
            );
            if piece.kind == PieceKind::Vertical {
                vertical_count += 1;
                let layer = ((piece.center[1] - base_y) / LAYER_HEIGHT).round();
                let center_y = base_y + layer * LAYER_HEIGHT;
                let top = piece.center[1] + piece.half[1];
                let bottom = piece.center[1] - piece.half[1];
                assert!(
                    top <= center_y + HALF_LAYER_HEIGHT - tier_clearance() + 1e-3,
                    "vertical board leaves at least one foot below the upper floor: top {top}, layer {center_y}"
                );
                assert!(
                    bottom >= center_y - HALF_LAYER_HEIGHT + tier_clearance() - 1e-3,
                    "vertical board leaves at least one foot above the lower floor: bottom {bottom}, layer {center_y}"
                );
            }
        }
        assert!(vertical_count > 0);
    }

    #[test]
    fn floor_materials_are_opaque_in_summer_and_near_opaque_snow_in_winter() {
        let mut assets = Assets::<StandardMaterial>::default();
        let mut depth_assets = Assets::<WinterDepthMaterial>::default();
        let canopy = make_canopy_materials(&mut assets, &mut depth_assets);
        for season in [
            CanopySeason::Spring,
            CanopySeason::Summer,
            CanopySeason::Autumn,
        ] {
            for maps in [&canopy.lit, &canopy.shadow] {
                let material = assets
                    .get(&maps[&(season, VegetationKind::Broadleaf)])
                    .expect("canopy material exists");
                assert_eq!(material.alpha_mode, AlphaMode::Opaque);
                assert!(material.base_color.to_srgba().alpha >= 0.999);
            }
        }
        let snow = assets.get(&canopy.floor_snow).expect("snow floor material");
        assert_eq!(snow.alpha_mode, AlphaMode::Opaque);
        let alpha = snow.base_color.to_srgba().alpha;
        assert!(alpha >= 0.999, "snow floor is opaque white, got {alpha}");
        let winter_leaf = assets
            .get(&canopy.winter_leaf)
            .expect("winter leaf material");
        assert_eq!(winter_leaf.alpha_mode, AlphaMode::Blend);
        let alpha = winter_leaf.base_color.to_srgba().alpha;
        assert!(
            (0.09..=0.11).contains(&alpha),
            "winter leaf is white semi-transparent (alpha 0.10), got {alpha}"
        );
    }

    #[test]
    fn broadleaf_leaf_layer_has_varied_aspects_and_cross_cell_merges() {
        let broadleaf = generate_layout(19, VegetationKind::Broadleaf, 1.0);
        let vertical: Vec<&CanopyPiece> = broadleaf
            .pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Vertical)
            .collect();
        assert!(!vertical.is_empty());
        let max_aspect = vertical
            .iter()
            .map(|piece| {
                let width = piece.half[0].max(piece.half[2]) * 2.0;
                let height = piece.half[1] * 2.0;
                (height / width).max(width / height)
            })
            .fold(0.0f32, f32::max);
        assert!(
            (1.6..=2.5).contains(&max_aspect),
            "BSP produces varied but bounded aspects, max aspect {max_aspect}"
        );
        let widths: Vec<f32> = vertical
            .iter()
            .map(|piece| piece.half[0].max(piece.half[2]) * 2.0)
            .collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        let narrowest = widths.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            widest > narrowest * 1.8,
            "leaf panels have varied widths: {widest} vs {narrowest}"
        );
        let cells: CellSet = (-2..=2)
            .step_by(2)
            .flat_map(|ix| (-2..=2).step_by(2).map(move |iz| (ix, iz)))
            .collect();
        let hole = CellSet::new();
        let merged = (0..64u64).any(|layer| {
            merge_floor_cells(layer + 1, layer as usize, &cells, &hole)
                .iter()
                .any(|region| region.width_u > CUBE * 1.5 || region.width_v > CUBE * 1.5)
        });
        assert!(merged, "cross-cell floor merging triggers for some seed");
    }

    #[test]
    fn species_leaf_layers_use_their_own_piece_style() {
        // Broadleaf: previous random horizontal/vertical panels.
        let broadleaf = generate_layout(19, VegetationKind::Broadleaf, 1.0);
        assert!(broadleaf.pieces.len() > 20);
        assert!(
            broadleaf
                .pieces
                .iter()
                .any(|piece| piece.kind == PieceKind::Horizontal)
        );
        assert!(
            broadleaf
                .pieces
                .iter()
                .any(|piece| piece.kind == PieceKind::Vertical)
        );
        for piece in &broadleaf.pieces {
            let thin = piece.half[0].min(piece.half[1].min(piece.half[2]));
            assert!((thin * 2.0 - CANOPY_PLANK_THICKNESS).abs() < 1e-4);
        }
        // Conifer: vertical sticks plus discrete horizontal floor boards.
        let conifer = generate_layout(19, VegetationKind::Conifer, 1.0);
        assert!(conifer.pieces.len() > 20);
        let mut conifer_sticks = 0usize;
        for piece in &conifer.pieces {
            match piece.kind {
                PieceKind::Vertical => {
                    conifer_sticks += 1;
                    assert!((piece.half[0] * 2.0 - CONIFER_STICK_SIZE).abs() < 1e-4);
                    assert!((piece.half[2] * 2.0 - CONIFER_STICK_SIZE).abs() < 1e-4);
                    assert!(
                        (piece.half[1] * 2.0 - CONIFER_STICK_HEIGHT).abs() < 1e-4,
                        "conifer sticks are the short one-third length"
                    );
                }
                PieceKind::Horizontal => {
                    assert!((piece.half[1] * 2.0 - CONIFER_STICK_SIZE).abs() < 1e-4);
                }
            }
        }
        assert!(conifer_sticks > 20);
        // Horizontal conifer boards stay inside the tier's stick ring.
        let base_y = snap(2.10f32);
        for piece in conifer
            .pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Horizontal)
        {
            let tier = ((piece.center[1] - base_y) / CONIFER_TIER_SPACING)
                .round()
                .clamp(0.0, (CONIFER_TIERS - 1) as f32) as usize;
            let radius = conifer_radius(tier, CONIFER_TIERS);
            let extent_x = piece.center[0].abs() + piece.half[0];
            let extent_z = piece.center[2].abs() + piece.half[2];
            let board_extent = extent_x.max(extent_z);
            let innermost =
                radius - (CONIFER_RING_LAYERS - 1) as f32 * CONIFER_RING_GAP - CONIFER_STICK_SIZE;
            assert!(
                board_extent <= innermost + 1e-3,
                "conifer board extent {board_extent} must stay inside stick ring {innermost}"
            );
        }
        let coarse = generate_simple_layout(19, VegetationKind::Conifer, 1.0);
        assert!(!coarse.pieces.is_empty());
        for piece in &coarse.pieces {
            assert!(
                piece.half[0].abs() < 1e-5
                    || piece.half[1].abs() < 1e-5
                    || piece.half[2].abs() < 1e-5,
                "LOD leaf planks are zero-thickness single faces"
            );
        }
        for bar in coarse
            .pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Vertical)
        {
            assert!(bar.half[0].abs() < 1e-5);
            assert!((bar.half[2] * 2.0 - BAR_SIZE).abs() < 1e-4);
        }
        // Palm: only horizontal narrow strips across multiple tiers.
        let palm = generate_layout(11, VegetationKind::Willow, 1.0);
        assert!(palm.pieces.len() >= 8);
        assert_eq!(palm.pieces.len() % 4, 0);
        for piece in &palm.pieces {
            assert_eq!(piece.kind, PieceKind::Horizontal);
            assert!(!layout_has_vertical(&palm));
            let long = piece.half[0].max(piece.half[2]) * 2.0;
            let short = piece.half[0].min(piece.half[2]) * 2.0;
            assert!((long - 1.2).abs() < 1e-3, "length {long}");
            assert!((short - 0.3).abs() < 1e-3, "width {short}");
        }
    }

    fn layout_has_vertical(layout: &CanopyLayout) -> bool {
        layout
            .pieces
            .iter()
            .any(|piece| piece.kind == PieceKind::Vertical)
    }

    #[test]
    fn sunlight_only_classifies_face_colours_and_edges_exist() {
        let layout = generate_layout(5, VegetationKind::Broadleaf, 1.0);
        let sun = default_sun_direction();
        let a = layout.build_meshes(sun);
        let b = layout.build_meshes(-sun);
        assert!(a.lit.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(a.shadow.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(
            a.lit_floor
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some(),
            "horizontal floor boards get their own opaque mesh"
        );
        assert!(
            a.shadow_floor
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some()
        );
        assert!(
            a.outline_floor
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some(),
            "floor boards have their own outline mesh for winter clear weather"
        );
        assert!(
            a.winter_leaf
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some(),
            "winter leaf haze mesh exists"
        );
        assert!(
            a.winter_floor
                .attribute(BevyMesh::ATTRIBUTE_POSITION)
                .is_some(),
            "winter floor haze mesh exists"
        );
        assert!(a.edges.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(b.lit.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(a.outline.attribute(BevyMesh::ATTRIBUTE_POSITION).is_some());
        assert!(!layout.platforms(Vec3::ZERO).is_empty());
        assert!(layout.boards(Vec3::ZERO).is_empty());
    }

    #[test]
    fn weather_defaults_to_snow_and_parses_console_tokens() {
        assert_eq!(Weather::default(), Weather::Snow);
        assert_eq!(Weather::parse("clear"), Some(Weather::Clear));
        assert_eq!(Weather::parse("sunny"), Some(Weather::Clear));
        assert_eq!(Weather::parse("rain"), Some(Weather::Rain));
        assert_eq!(Weather::parse("snow"), Some(Weather::Snow));
        assert_eq!(Weather::parse("晴"), Some(Weather::Clear));
        assert_eq!(Weather::parse("雨"), Some(Weather::Rain));
        assert_eq!(Weather::parse("雪"), Some(Weather::Snow));
        assert_eq!(Weather::parse("hail"), None);
    }

    #[test]
    fn winter_visibility_policy_hides_vertical_leaves_and_switches_floors_by_weather() {
        let snow = canopy_look(
            CanopySeason::Winter,
            Weather::Snow,
            VegetationKind::Broadleaf,
        );
        assert!(!snow.leaf_faces && snow.leaf_outline && snow.leaf_haze && !snow.leaf_contour);
        assert!(!snow.edges && snow.snow_floor);
        assert!(snow.floor_faces && snow.floor_outline && !snow.floor_contour);

        let clear = canopy_look(
            CanopySeason::Winter,
            Weather::Clear,
            VegetationKind::Broadleaf,
        );
        assert!(!clear.leaf_faces && clear.leaf_outline && clear.leaf_haze && !clear.leaf_contour);
        assert!(!clear.edges && !clear.snow_floor);
        assert!(
            !clear.floor_faces && clear.floor_outline && clear.floor_haze && !clear.floor_contour
        );

        let rain = canopy_look(
            CanopySeason::Winter,
            Weather::Rain,
            VegetationKind::Broadleaf,
        );
        assert!(!rain.floor_faces && rain.floor_outline && rain.floor_haze && !rain.floor_contour);

        let conifer = canopy_look(CanopySeason::Winter, Weather::Snow, VegetationKind::Conifer);
        assert!(conifer.leaf_faces && conifer.leaf_outline);
        assert!(conifer.floor_faces && conifer.floor_outline);

        let summer = canopy_look(
            CanopySeason::Summer,
            Weather::Rain,
            VegetationKind::Broadleaf,
        );
        assert!(
            summer.leaf_faces && summer.leaf_outline && !summer.leaf_haze && !summer.leaf_contour
        );
        assert!(!summer.snow_floor);
        assert!(
            summer.floor_faces
                && summer.floor_outline
                && !summer.floor_haze
                && !summer.floor_contour
        );
    }

    #[test]
    fn autumn_is_yellow_and_winter_is_edge_only() {
        let (lit, shadow) = palette(CanopySeason::Autumn, VegetationKind::Broadleaf);
        assert!(lit[0] > lit[2] && lit[0] > 0.7 && shadow[0] > shadow[2]);
        assert!(shadow[0] / lit[0] > 0.7 && shadow[0] / lit[0] < 0.95);
        assert_ne!(CanopySeason::Winter, CanopySeason::Autumn);
    }

    #[test]
    fn winter_is_translucent_leafless_but_pines_stay_green() {
        let (winter_lit, _) = palette(CanopySeason::Winter, VegetationKind::Broadleaf);
        assert!(winter_lit[0] > 0.9 && winter_lit[1] > 0.9 && winter_lit[2] > 0.9);
        let conifer_summer = palette(CanopySeason::Summer, VegetationKind::Conifer);
        for season in [
            CanopySeason::Spring,
            CanopySeason::Summer,
            CanopySeason::Autumn,
            CanopySeason::Winter,
        ] {
            assert_eq!(palette(season, VegetationKind::Conifer), conifer_summer);
        }
        let (autumn, _) = palette(CanopySeason::Autumn, VegetationKind::Conifer);
        assert!(autumn[1] > autumn[0], "pine autumn stays green, not yellow");
    }

    #[test]
    fn most_broadleaf_canopies_are_high_and_the_low_grove_reaches_ground() {
        let min_y = |layout: &CanopyLayout| {
            layout
                .pieces
                .iter()
                .map(|piece| piece.center[1] - piece.half[1])
                .fold(f32::INFINITY, f32::min)
        };
        let max_y = |layout: &CanopyLayout| {
            layout
                .pieces
                .iter()
                .map(|piece| piece.center[1] + piece.half[1])
                .fold(f32::MIN, f32::max)
        };
        let high = generate_layout_profiled(11, VegetationKind::Broadleaf, 1.0, false);
        let low = generate_layout_profiled(11, VegetationKind::Broadleaf, 1.0, true);
        assert!(
            min_y(&high) > 3.0,
            "typical canopy stays high: {}",
            min_y(&high)
        );
        assert!(
            min_y(&low) < 0.4,
            "low grove canopy reaches ground: {}",
            min_y(&low)
        );
        assert!(max_y(&high) > max_y(&low));
    }

    #[test]
    fn distant_lod_keeps_only_the_first_silhouette_layer() {
        let detailed = generate_layout(21, VegetationKind::Broadleaf, 1.0);
        let simple = generate_simple_layout(21, VegetationKind::Broadleaf, 1.0);
        let distant = generate_lod_layout(21, VegetationKind::Broadleaf, 1.0, CanopyLod::Distant);
        assert!(!detailed.pieces.is_empty());
        assert!(!simple.pieces.is_empty());
        assert!(!distant.pieces.is_empty());
        assert!(distant.pieces.len() < simple.pieces.len());
        let max_y = |layout: &CanopyLayout| {
            layout
                .pieces
                .iter()
                .map(|piece| piece.center[1] + piece.half[1])
                .fold(f32::MIN, f32::max)
        };
        assert!(max_y(&distant) < max_y(&simple) - LAYER_HEIGHT);
        for kind in [
            VegetationKind::Reed,
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
            VegetationKind::Fern,
            VegetationKind::Flower,
            VegetationKind::GrassTuft,
            VegetationKind::TallGrass,
        ] {
            let layout = generate_layout(7, kind, 1.0);
            assert!(!layout.pieces.is_empty(), "block layout for {kind:?}");
            let lod = generate_lod_layout(7, kind, 1.0, CanopyLod::Simple);
            assert!(!lod.pieces.is_empty());
            for piece in &lod.pieces {
                assert!(
                    piece.half[0].abs() < 1e-5
                        || piece.half[1].abs() < 1e-5
                        || piece.half[2].abs() < 1e-5,
                    "{kind:?} LOD piece is a single zero-thickness face"
                );
            }
        }
    }

    #[test]
    fn sun_is_oblique_at_45_degrees() {
        let dir = default_sun_direction();
        let expected = std::f32::consts::FRAC_1_SQRT_2;
        assert!((dir.y - expected).abs() < 1e-3, "elevation {}", dir.y);
        let horizontal = dir.x.hypot(dir.z);
        assert!(
            (horizontal - expected).abs() < 1e-3,
            "horizontal {horizontal}"
        );
    }

    #[test]
    fn every_multi_layer_canopy_has_flat_internal_floor_boards() {
        for kind in [VegetationKind::Broadleaf, VegetationKind::Conifer] {
            for detailed in [true, false] {
                let layout = if detailed {
                    generate_layout(21, kind, 1.0)
                } else {
                    generate_simple_layout(21, kind, 1.0)
                };
                let horizontal: Vec<&CanopyPiece> = layout
                    .pieces
                    .iter()
                    .filter(|piece| piece.kind == PieceKind::Horizontal)
                    .collect();
                assert!(!horizontal.is_empty());
                for piece in &horizontal {
                    if detailed {
                        assert!(
                            (piece.half[1] * 2.0 - platform_thickness(kind)).abs() < 1e-4,
                            "detailed horizontal floor boards are thin and solid"
                        );
                    } else {
                        assert!(
                            piece.half[1].abs() < 1e-5,
                            "LOD floor boards are zero-thickness single faces"
                        );
                    }
                }
                let mut levels: Vec<i32> = horizontal
                    .iter()
                    .map(|piece| (piece.center[1] * 100.0).round() as i32)
                    .collect();
                levels.sort_unstable();
                levels.dedup();
                assert!(
                    levels.len() >= 3,
                    "{kind:?} detailed={detailed} needs horizontal floors on every layer, got {levels:?}"
                );
            }
        }
    }

    #[test]
    fn big_holes_are_clustered_and_never_remove_the_whole_layer() {
        let mut cells = CellSet::new();
        for ix in (-4..=4).step_by(2) {
            for iz in (-4..=4).step_by(2) {
                cells.insert((ix, iz));
            }
        }
        let mut found = false;
        for seed in 0..64u64 {
            let hole = make_big_hole(seed, 0, &cells);
            if hole.is_empty() {
                continue;
            }
            found = true;
            assert!(
                hole.len() >= 3,
                "big hole must span several cells: {hole:?}"
            );
            assert!(hole.len() < cells.len(), "a layer still keeps floor boards");
        }
        assert!(found, "the random rule must be able to produce big holes");
    }
    #[test]
    fn octagonal_trunk_has_eight_flat_sides_and_fits_its_width() {
        let mesh = octagonal_trunk_mesh(1.0, 2.0);
        let positions = match mesh.attribute(BevyMesh::ATTRIBUTE_POSITION).unwrap() {
            VertexAttributeValues::Float32x3(values) => values,
            _ => panic!("expected float positions"),
        };
        assert_eq!(positions.len(), 32 * 3, "8 sides + 2 caps triangulated");
        let max_radius = positions
            .iter()
            .map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt())
            .fold(0.0f32, f32::max);
        assert!(max_radius <= 0.5 + 1e-4);
        let side_normals: BTreeSet<(i32, i32)> = mesh
            .attribute(BevyMesh::ATTRIBUTE_NORMAL)
            .map(|normals| match normals {
                VertexAttributeValues::Float32x3(values) => values
                    .iter()
                    .take(8 * 2 * 3)
                    .map(|n| ((n[0] * 100.0).round() as i32, (n[2] * 100.0).round() as i32))
                    .collect(),
                _ => BTreeSet::new(),
            })
            .unwrap_or_default();
        assert_eq!(side_normals.len(), 8, "eight distinct trunk side normals");
    }
    #[test]
    fn omni_trees_drop_vertical_faces_and_add_thick_cover_blocks() {
        for kind in [
            VegetationKind::Willow,
            VegetationKind::Broadleaf,
            VegetationKind::Conifer,
        ] {
            let directional =
                generate_layout_profiled_mode(19, kind, 1.0, false, TreeDefense::Directional);
            if kind != VegetationKind::Willow {
                assert!(
                    directional
                        .pieces
                        .iter()
                        .any(|piece| piece.kind == PieceKind::Vertical)
                );
            }
            let base = platform_thickness(kind);
            let mut saw_thick = false;
            for seed in [19u64, 7, 42, 2026] {
                let omni = generate_layout_profiled_mode(seed, kind, 1.0, false, TreeDefense::Omni);
                assert!(!omni.pieces.is_empty());
                assert!(
                    omni.pieces
                        .iter()
                        .all(|piece| piece.kind == PieceKind::Horizontal),
                    "omni {kind:?} must have no vertical faces"
                );
                let thick = omni
                    .pieces
                    .iter()
                    .filter(|piece| piece.half[1] * 2.0 - base > 0.05)
                    .count();
                if thick > 0 {
                    assert_eq!(omni.solid_boxes(Vec3::ZERO).len(), thick);
                    saw_thick = true;
                }
                assert!(!omni.supports.is_empty());
            }
            assert!(saw_thick, "omni {kind:?} randomly thickens some slabs");
        }
    }
}
