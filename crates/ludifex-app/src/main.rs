//! The ludifex window application: a roaming camera over the default showcase
//! heightfield valley (mountains, carved rivers, rule-based vegetation), with
//! sculpt brushes for terrain, protagonist characters, the `?` help overlay and
//! the `:` command console.
//!
//! Run with `cargo run -p ludifex-app -- [seed]`.

use std::collections::HashMap;

mod build;
mod creature;
mod cursor;
mod humanoid;
mod lock_hud;
mod lowpoly;
mod mannequin;
mod nameplate;
mod screen_lines;
mod selection;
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
use ludifex_bevy::{
    CharacterInfo, ChunkVisibility, CollisionCylinder, CollisionRing, LudifexCharacters,
    LudifexConsole, LudifexObstacles, LudifexPlayer, LudifexPlugin, LudifexWorld, MoveAction,
    PlayerLocomotion,
};
use ludifex_kernel::MeshBackend;
use ludifex_logic::{ChildSpec, ProcessLogicHost};
use ludifex_world::{HeightMap, VegetationKind};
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
struct ProtagonistAnchor(Vec3);

/// Single mesh entity carrying the selected-character ground rings.
#[derive(Resource)]
struct CharacterRingVisual {
    entity: Entity,
    handle: Option<Handle<BevyMesh>>,
}

struct PlantAsset {
    trunk: Option<(Handle<BevyMesh>, Handle<StandardMaterial>)>,
    crown: Handle<BevyMesh>,
    crown_material: Handle<StandardMaterial>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum CharacterModel {
    /// Downloaded CC0 rigged wooden mannequin GLB (protagonist during dev).
    MannequinGlb,
    /// Algorithm-generated symmetric ordinary human.
    Humanoid,
    /// Algorithm-generated symmetric wooden artist's mannequin (comparison).
    WoodenMannequin,
    /// Algorithm-generated quadruped deer (same spec generator as the models).
    Deer,
    /// Humanoid with a flared skirt (female stand-in until gender exists).
    Skirted,
    /// kernelCAD CC0 posable mannequin GLB (548-triangle reference).
    KernelCadMannequin,
    /// 3dassets.dev CC0 low-poly wooden artist figure GLB (838 triangles).
    ThreeDAssetsMannequin,
    /// mint.gg CC0 wooden artist mannequin GLB (19,436 triangles).
    MintMannequin,
    /// Hero GLB decimated another 10x (2,675 triangles), comparison tier.
    HeroLightMannequin,
}

impl CharacterModel {
    fn nameplate_height(&self) -> f32 {
        match self {
            Self::Deer => 1.35,
            _ => 2.05,
        }
    }
}

pub(crate) struct CharacterSpawn {
    pub id: u32,
    pub name: &'static str,
    pub protagonist: bool,
    pub model: CharacterModel,
    pub position: [f32; 3],
    pub yaw: f32,
    pub can_fly: bool,
}

fn main() {
    let seed = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SEED);

    let asset_root = format!("{}/../../assets", env!("CARGO_MANIFEST_DIR"));
    App::new()
        .insert_resource(DevSeed(seed))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: format!(
                            "ludifex — seed {seed} | WASD walk, F roam/fly, B build, Ctrl-B terrain edit, ? help, : command, Esc release"
                        ),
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
            lock_hud::LudifexLockHudPlugin,
            viewport_frame::LudifexViewportFramePlugin,
            cursor::LudifexCursorPlugin,
            nameplate::LudifexNameplatePlugin,
        ))
        .add_systems(Startup, setup_scene)
        .add_systems(
            PostUpdate,
            (
                sync_character_rig,
                sync_character_rings,
                mannequin::start_mannequin_animations,
                mannequin::drive_mannequin_animations,
            )
                .chain()
                .before(TransformSystems::Propagate),
        )
        .run();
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
    mut images: ResMut<Assets<Image>>,
    mut visibility: ResMut<ChunkVisibility>,
    asset_server: Res<AssetServer>,
    mut animation_graphs: ResMut<Assets<AnimationGraph>>,
) {
    // Heightfield showcase map is 8x8 chunks; cover the whole map so far
    // mountains are never distance-culled into transparent sky.
    visibility.radius_chunks = 16;
    visibility.max_distance = 1024.0;
    let map = HeightMap::dev(seed.0);
    let center_x = 64.0f32;
    let center_z = 64.0f32;
    let clearing_radius = 13.0f32;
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
    let vegetation: Vec<_> = map
        .scatter_vegetation()
        .into_iter()
        .filter(|instance| {
            let dx = instance.position[0] - center_x;
            let dz = instance.position[2] - center_z;
            dx * dx + dz * dz > clearing_radius * clearing_radius
        })
        .collect();
    let face_center = |x: f32, z: f32| -> f32 {
        let dx = center_x - x;
        let dz = center_z - z;
        (-dx).atan2(-dz)
    };
    let skirt_pos = (center_x + 3.0, center_z - 1.5);
    let kernelcad_pos = (center_x + 4.9, center_z - 1.5);
    let hero_light_pos = (center_x - 4.5, center_z - 1.5);
    let three_d_assets_pos = (center_x + 6.8, center_z - 1.5);
    let mint_pos = (center_x + 8.7, center_z - 1.5);
    let doe_pos = (center_x - 2.6, center_z + 2.2);
    let buck_pos = (center_x + 2.0, center_z + 3.2);
    let spawn_list = vec![
        CharacterSpawn {
            id: 0,
            name: "Hero 26.8k",
            protagonist: true,
            model: CharacterModel::MannequinGlb,
            position: [spawn_x, map.height_at(spawn_x, spawn_z), spawn_z],
            yaw: 0.0,
            can_fly: true,
        },
        CharacterSpawn {
            id: 1,
            name: "Ours 1,784",
            protagonist: false,
            model: CharacterModel::WoodenMannequin,
            position: [
                skirt_pos.0,
                map.height_at(skirt_pos.0, skirt_pos.1),
                skirt_pos.1,
            ],
            yaw: face_center(skirt_pos.0, skirt_pos.1),
            can_fly: false,
        },
        CharacterSpawn {
            id: 4,
            name: "KernelCAD 548",
            protagonist: false,
            model: CharacterModel::KernelCadMannequin,
            position: [
                kernelcad_pos.0,
                map.height_at(kernelcad_pos.0, kernelcad_pos.1),
                kernelcad_pos.1,
            ],
            yaw: face_center(kernelcad_pos.0, kernelcad_pos.1),
            can_fly: false,
        },
        CharacterSpawn {
            id: 5,
            name: "3dassets 838",
            protagonist: false,
            model: CharacterModel::ThreeDAssetsMannequin,
            position: [
                three_d_assets_pos.0,
                map.height_at(three_d_assets_pos.0, three_d_assets_pos.1),
                three_d_assets_pos.1,
            ],
            yaw: face_center(three_d_assets_pos.0, three_d_assets_pos.1),
            can_fly: false,
        },
        CharacterSpawn {
            id: 6,
            name: "Mint 19,436",
            protagonist: false,
            model: CharacterModel::MintMannequin,
            position: [
                mint_pos.0,
                map.height_at(mint_pos.0, mint_pos.1),
                mint_pos.1,
            ],
            yaw: face_center(mint_pos.0, mint_pos.1),
            can_fly: false,
        },
        CharacterSpawn {
            id: 7,
            name: "Hero 2.7k",
            protagonist: false,
            model: CharacterModel::HeroLightMannequin,
            position: [
                hero_light_pos.0,
                map.height_at(hero_light_pos.0, hero_light_pos.1),
                hero_light_pos.1,
            ],
            yaw: face_center(hero_light_pos.0, hero_light_pos.1),
            can_fly: false,
        },
        CharacterSpawn {
            id: 2,
            name: "Doe",
            protagonist: false,
            model: CharacterModel::Deer,
            position: [doe_pos.0, map.height_at(doe_pos.0, doe_pos.1), doe_pos.1],
            yaw: 0.6,
            can_fly: false,
        },
        CharacterSpawn {
            id: 3,
            name: "Buck",
            protagonist: false,
            model: CharacterModel::Deer,
            position: [
                buck_pos.0,
                map.height_at(buck_pos.0, buck_pos.1),
                buck_pos.1,
            ],
            yaw: 2.1,
            can_fly: false,
        },
    ];
    let flat_y = map.height_at(center_x, center_z);
    let mut obstacles = LudifexObstacles::default();
    // Fence ring blocks crossing outside/inside while below its top.
    obstacles.rings.push(CollisionRing {
        center: [center_x, center_z],
        radius: fence_radius,
        half_thickness: 0.14,
        bottom: flat_y,
        top: flat_y + 1.35,
    });
    // Characters and deer are vertical cylinders so nothing can pass through
    // them. The protagonist is the walker, not an obstacle to itself.
    for spawn in spawn_list.iter().filter(|spawn| !spawn.protagonist) {
        let (radius, height) = match spawn.model {
            CharacterModel::Deer => (0.55f32, 1.15f32),
            _ => (0.34, 1.75),
        };
        obstacles.cylinders.push(CollisionCylinder {
            center: [spawn.position[0], spawn.position[2]],
            radius,
            bottom: spawn.position[1],
            top: spawn.position[1] + height,
        });
    }
    // Trees collide through their trunks (branches will also collide once they
    // exist); leaves/crowns deliberately have no collision volume.
    for instance in &vegetation {
        let base_radius = match instance.kind {
            VegetationKind::Willow => 0.22f32,
            VegetationKind::Broadleaf => 0.26,
            VegetationKind::Conifer => 0.20,
            _ => continue,
        };
        let radius = (base_radius * instance.scale).max(0.14);
        obstacles.cylinders.push(CollisionCylinder {
            center: [instance.position[0], instance.position[2]],
            radius,
            bottom: instance.position[1],
            top: instance.position[1] + 3.5 * instance.scale,
        });
    }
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

    // Logical player focus (no camera component): drive_player moves it.
    let initial_anchor = spawn_list[0].position.into();
    commands.insert_resource(ProtagonistAnchor(initial_anchor));
    commands.spawn((
        Transform::from_xyz(spawn_x, spawn_y, spawn_z),
        LudifexPlayer {
            yaw: 0.0,
            pitch: -0.12,
            speed: 3.2,
        },
    ));
    // The 3D scene renders to an offscreen image that the viewport frame
    // draws; the 2D UI camera composites the frame, overlays and background.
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
            Transform::from_xyz(spawn_x, spawn_y, spawn_z),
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
            illuminance: 6_500.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.78, 0.55, 0.0)),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.72, 0.82, 1.0),
        brightness: 120.0,
        ..default()
    });
    commands.insert_resource(ClearColor(Color::srgb(0.50, 0.74, 0.94)));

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
    commands.spawn((Mesh3d(fence_handle), MeshMaterial3d(fence_mat)));
    let bark_mat = mat(&mut materials, 0.33, 0.23, 0.14);
    let stem_mat = mat(&mut materials, 0.23, 0.45, 0.20);
    let reed_mat = mat(&mut materials, 0.52, 0.64, 0.26);
    let willow_mat = mat(&mut materials, 0.42, 0.63, 0.32);
    let broadleaf_mat = mat(&mut materials, 0.22, 0.52, 0.22);
    let conifer_mat = mat(&mut materials, 0.12, 0.36, 0.21);
    let fern_mat = mat(&mut materials, 0.19, 0.47, 0.25);
    let flower_mat = mat(&mut materials, 0.86, 0.72, 0.30);
    let grass_mat = mat(&mut materials, 0.34, 0.60, 0.25);
    let kinds = [
        VegetationKind::Reed,
        VegetationKind::Willow,
        VegetationKind::Broadleaf,
        VegetationKind::Conifer,
        VegetationKind::Fern,
        VegetationKind::Flower,
        VegetationKind::GrassTuft,
    ];
    let mut plant_assets: HashMap<VegetationKind, Vec<PlantAsset>> = HashMap::new();
    for kind in kinds {
        let crown_material = match kind {
            VegetationKind::Reed => reed_mat.clone(),
            VegetationKind::Willow => willow_mat.clone(),
            VegetationKind::Broadleaf => broadleaf_mat.clone(),
            VegetationKind::Conifer => conifer_mat.clone(),
            VegetationKind::Fern => fern_mat.clone(),
            VegetationKind::Flower => flower_mat.clone(),
            VegetationKind::GrassTuft => grass_mat.clone(),
        };
        let trunk_material = if kind == VegetationKind::Flower {
            stem_mat.clone()
        } else {
            bark_mat.clone()
        };
        let variants = lowpoly::plant_variants(kind)
            .into_iter()
            .map(|model| PlantAsset {
                trunk: model
                    .trunk
                    .map(|mesh| (meshes.add(mesh), trunk_material.clone())),
                crown: meshes.add(model.crown),
                crown_material: crown_material.clone(),
            })
            .collect();
        plant_assets.insert(kind, variants);
    }

    for instance in vegetation {
        let Some(variants) = plant_assets.get(&instance.kind) else {
            continue;
        };
        let hash = instance.position[0].to_bits()
            ^ instance.position[2].to_bits().rotate_left(11)
            ^ instance.rotation.to_bits().rotate_right(7);
        let asset = &variants[hash as usize % variants.len()];
        let transform = Transform::from_xyz(
            instance.position[0],
            instance.position[1] + 0.02,
            instance.position[2],
        )
        .with_rotation(Quat::from_rotation_y(instance.rotation))
        .with_scale(Vec3::splat(instance.scale));
        if let Some((trunk_mesh, trunk_material)) = &asset.trunk {
            commands.spawn((
                Mesh3d(trunk_mesh.clone()),
                MeshMaterial3d(trunk_material.clone()),
                transform,
            ));
        }
        commands.spawn((
            Mesh3d(asset.crown.clone()),
            MeshMaterial3d(asset.crown_material.clone()),
            transform,
        ));
    }

    let mannequin_assets = mannequin::MannequinAssets::load(&asset_server, &mut animation_graphs);
    commands.insert_resource(mannequin_assets.clone());
    let face_budget = std::env::var("LUDIFEX_FACE_BUDGET")
        .ok()
        .and_then(|value| value.parse::<usize>().ok());
    let kernelcad_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::KERNELCAD_ASSET_PATH));
    let three_d_assets_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::THREE_DASSETS_ASSET_PATH));
    let mint_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::MINT_ASSET_PATH));
    let hero_light_scene =
        asset_server.load(GltfAssetLabel::Scene(0).from_asset(mannequin::LIGHT_ASSET_PATH));
    spawn_characters(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mannequin_assets,
        ReferenceScenes {
            kernelcad: kernelcad_scene,
            three_d_assets: three_d_assets_scene,
            mint: mint_scene,
            hero_light: hero_light_scene,
        },
        &spawn_list,
        face_budget,
    );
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
            MeshMaterial3d(ring_material),
            NotShadowCaster,
            Visibility::Hidden,
        ))
        .id();
    commands.insert_resource(CharacterRingVisual {
        entity: ring_entity,
        handle: None,
    });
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
    actors: Query<(&CharacterActor, &Transform)>,
    mut visual: ResMut<CharacterRingVisual>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut commands: Commands,
) {
    let mut segments = Vec::new();
    let hide = camera_cfg.view_distance < 0.05 || console.selected_characters.is_empty();
    if !hide
        && let Some(map) = world.0.heightmap()
        && let Some((transform, projection, target)) = cameras.iter().next()
    {
        let segments_per_ring = 40;
        let radius = 0.62;
        for (actor, actor_transform) in &actors {
            if !console.selected_characters.contains(&actor.id) {
                continue;
            }
            let center = actor_transform.translation;
            let mut previous: Option<Vec3> = None;
            for index in 0..=segments_per_ring {
                let angle = index as f32 / segments_per_ring as f32 * std::f32::consts::TAU;
                let x = center.x + angle.cos() * radius;
                let z = center.z + angle.sin() * radius;
                let point = Vec3::new(x, map.height_at(x, z) + 0.06, z);
                if let Some(last) = previous {
                    segments.push((last, point));
                }
                previous = Some(point);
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
                Color::srgb(1.0, 0.95, 0.1),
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

/// Flattens a clearing around `center`: fully level inside `radius - 3`, then
/// smoothly blends back into the surrounding hills up to `radius`.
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
    map.version += 1;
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
fn build_fence_ring(map: &HeightMap, center: [f32; 2], radius: f32, posts: usize) -> BevyMesh {
    let mut mesh = lowpoly::FlatMesh::default();
    let point = |angle: f32| -> (f32, f32) {
        (
            center[0] + angle.cos() * radius,
            center[1] + angle.sin() * radius,
        )
    };
    let post_height = 1.3f32;
    for index in 0..posts {
        let angle = index as f32 / posts as f32 * std::f32::consts::TAU;
        let (x, z) = point(angle);
        let ground = map.height_at(x, z);
        push_box(
            &mut mesh,
            Vec3::new(x, ground + post_height * 0.5, z),
            Vec3::new(0.09, post_height * 0.5, 0.09),
            angle,
        );
        let next_angle = (index + 1) as f32 / posts as f32 * std::f32::consts::TAU;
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
    mesh.into_bevy()
}

/// The protagonist loads the rigged CC0 glTF mannequin; companions use the
/// algorithm-generated humanoid; the comparison character "Ash" uses the
/// algorithm-generated wooden mannequin. Every character gets a selection disk.
struct ReferenceScenes {
    kernelcad: Handle<WorldAsset>,
    three_d_assets: Handle<WorldAsset>,
    mint: Handle<WorldAsset>,
    hero_light: Handle<WorldAsset>,
}

#[allow(clippy::too_many_arguments)]
fn spawn_characters(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    mannequin_assets: &mannequin::MannequinAssets,
    reference_scenes: ReferenceScenes,
    spawns: &[CharacterSpawn],
    face_budget: Option<usize>,
) {
    for spawn in spawns {
        let generated_parts = match spawn.model {
            CharacterModel::MannequinGlb => Vec::new(),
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
            CharacterModel::KernelCadMannequin
            | CharacterModel::ThreeDAssetsMannequin
            | CharacterModel::MintMannequin
            | CharacterModel::HeroLightMannequin => Vec::new(),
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
        actor_command.with_children(|parent| match spawn.model {
            CharacterModel::MannequinGlb => {
                mannequin::spawn_mannequin(parent, mannequin_assets);
            }
            CharacterModel::KernelCadMannequin => {
                mannequin::spawn_static_scene(parent, reference_scenes.kernelcad.clone(), 1.0, 0.0);
            }
            CharacterModel::ThreeDAssetsMannequin => {
                // Authored 0.304 m tall; scale to the scene's 1.8 m human scale.
                mannequin::spawn_static_scene(
                    parent,
                    reference_scenes.three_d_assets.clone(),
                    5.92,
                    0.0,
                );
            }
            CharacterModel::MintMannequin => {
                // Origin sits at mid-height on its stepped base; lift to ground.
                mannequin::spawn_static_scene(parent, reference_scenes.mint.clone(), 1.0, 0.958);
            }
            CharacterModel::HeroLightMannequin => {
                mannequin::spawn_static_scene(
                    parent,
                    reference_scenes.hero_light.clone(),
                    1.0,
                    0.0,
                );
            }
            _ => {
                for (mesh, material) in generated_parts {
                    parent.spawn((Mesh3d(mesh), MeshMaterial3d(material)));
                }
            }
        });
        nameplate::spawn_nameplate(commands, actor_entity, spawn.name);
    }
}

/// Drives the follow camera from the logical player focus, anchors the
/// protagonist when `viewport_lock` is on, and shows selection disks.
#[allow(clippy::type_complexity)]
#[derive(SystemParam)]
struct CharacterRig<'w, 's> {
    camera_cfg: Res<'w, ludifex_bevy::LudifexCamera>,
    console: Res<'w, LudifexConsole>,
    locomotion: Option<Res<'w, PlayerLocomotion>>,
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

fn sync_character_rig(rig: CharacterRig) {
    let CharacterRig {
        camera_cfg,
        console,
        locomotion,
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
    let forward = player_transform.rotation * Vec3::NEG_Z;
    for mut camera_transform in &mut cameras {
        camera_transform.translation =
            player_transform.translation - forward * camera_cfg.view_distance;
        camera_transform.rotation = player_transform.rotation;
    }
    let Some(map) = world.0.heightmap() else {
        return;
    };
    if camera_cfg.viewport_lock {
        let x = player_transform.translation.x;
        let z = player_transform.translation.z;
        let feet_y = locomotion
            .as_ref()
            .map(|locomotion| locomotion.feet_y)
            .unwrap_or_else(|| map.height_at(x, z));
        anchor.0 = Vec3::new(x, feet_y, z);
    }
    let first_person = camera_cfg.view_distance < 0.05;
    let body_scale = locomotion
        .as_ref()
        .map(|locomotion| match locomotion.action {
            MoveAction::Crouch => 0.72,
            MoveAction::Slide => 0.55,
            MoveAction::Crawl => 0.45,
            _ => 1.0,
        })
        .unwrap_or(1.0);
    for (actor, mut transform, mut visibility) in &mut actors {
        if actor.id == 0 {
            transform.translation = anchor.0;
            transform.rotation = Quat::from_rotation_y(player.yaw);
            transform.scale = Vec3::new(1.0, body_scale, 1.0);
            *visibility = if first_person {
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

#[cfg(test)]
mod tests {
    use super::*;
    use ludifex_bevy::{LudifexCamera, LudifexCharacters};
    use ludifex_world::World as TerrainWorld;

    #[test]
    fn rig_locks_camera_to_protagonist_and_switches_to_free_viewport() {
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
                    yaw: 0.5,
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
        let player_transform = app.world().get::<Transform>(player).unwrap();
        let forward = player_transform.rotation * Vec3::NEG_Z;
        let camera_transform = app.world().get::<Transform>(camera).unwrap();
        assert!(
            (camera_transform.translation - (player_transform.translation - forward * 4.5))
                .length()
                < 1e-3
        );
        let actor_transform = app.world().get::<Transform>(actor).unwrap();
        assert!((actor_transform.translation - Vec3::new(20.0, 10.0, 30.0)).length() < 1e-3);
        assert_eq!(
            app.world().get::<Visibility>(ring).unwrap(),
            &Visibility::Inherited
        );

        app.world_mut()
            .resource_mut::<LudifexCamera>()
            .viewport_lock = false;
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = Vec3::new(40.0, 11.7, 60.0);
        app.update();
        let actor_transform = app.world().get::<Transform>(actor).unwrap();
        assert!(
            (actor_transform.translation - Vec3::new(20.0, 10.0, 30.0)).length() < 1e-3,
            "free viewport leaves the protagonist in place"
        );
    }
}
