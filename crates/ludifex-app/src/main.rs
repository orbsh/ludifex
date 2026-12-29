//! The ludifex window application: a roaming camera over the default showcase
//! heightfield valley (mountains, carved rivers, rule-based vegetation), with
//! sculpt brushes for terrain, protagonist characters, the `?` help overlay and
//! the `:` command console.
//!
//! Run with `cargo run -p ludifex-app -- [seed]`.

use std::collections::HashMap;

mod lock_hud;
mod lowpoly;
mod selection;
mod ui;
mod viewport_frame;

use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::image::Image;
use bevy::mesh::Mesh as BevyMesh;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::WindowPlugin;
use ludifex_bevy::{
    CharacterInfo, ChunkVisibility, LudifexCharacters, LudifexConsole, LudifexPlayer,
    LudifexPlugin, LudifexWorld,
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

struct PlantAsset {
    trunk: Option<(Handle<BevyMesh>, Handle<StandardMaterial>)>,
    crown: Handle<BevyMesh>,
    crown_material: Handle<StandardMaterial>,
}

pub(crate) struct CharacterSpawn {
    pub id: u32,
    pub name: &'static str,
    pub protagonist: bool,
    pub position: [f32; 3],
    pub body: [f32; 3],
    pub hat: [f32; 3],
    pub yaw: f32,
    pub can_fly: bool,
}

fn main() {
    let seed = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SEED);

    App::new()
        .insert_resource(DevSeed(seed))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!(
                    "ludifex — seed {seed} | WASD walk, F roam/fly, 1-4 sculpt, LMB/RMB sculpt, ? help, : command, Esc release"
                ),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            LudifexPlugin::new(MeshBackend::new())
                .with_gpu_occlusion_culling(false)
                .with_process_logic(build_process_logic()),
            LudifexUiPlugin,
            selection::LudifexSelectionPlugin,
            lock_hud::LudifexLockHudPlugin,
            viewport_frame::LudifexViewportFramePlugin,
        ))
        .add_systems(Startup, setup_scene)
        .add_systems(
            PostUpdate,
            sync_character_rig.before(TransformSystems::Propagate),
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
) {
    // Heightfield showcase map is 8x8 chunks; cover the whole map so far
    // mountains are never distance-culled into transparent sky.
    visibility.radius_chunks = 16;
    visibility.max_distance = 1024.0;
    let map = HeightMap::dev(seed.0);
    let spawn_x = 64.0f32;
    let spawn_z = 104.0f32;
    let spawn_y = map.height_at(spawn_x, spawn_z) + 1.7;
    let vegetation = map.scatter_vegetation();
    let companion_specs = [
        (56.0f32, 98.0f32, [0.72, 0.25, 0.26], [0.35, 0.15, 0.14]),
        (72.0, 99.0, [0.72, 0.58, 0.20], [0.32, 0.26, 0.12]),
        (68.0, 111.0, [0.46, 0.30, 0.72], [0.22, 0.16, 0.34]),
    ];
    let mut spawn_list = vec![CharacterSpawn {
        id: 0,
        name: "Hero",
        protagonist: true,
        position: [spawn_x, map.height_at(spawn_x, spawn_z), spawn_z],
        body: [0.20, 0.45, 0.72],
        hat: [0.13, 0.18, 0.30],
        yaw: 0.0,
        can_fly: true,
    }];
    for (index, (x, z, body, hat)) in companion_specs.into_iter().enumerate() {
        spawn_list.push(CharacterSpawn {
            id: (index + 1) as u32,
            name: ["Mira", "Bran", "Tess"][index],
            protagonist: false,
            position: [x, map.height_at(x, z), z],
            body,
            hat,
            yaw: index as f32 * 0.7,
            can_fly: index == 2,
        });
    }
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
            speed: 6.0,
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
            FollowCamera,
            Transform::from_xyz(spawn_x, spawn_y, spawn_z),
            Tonemapping::KhronosPbrNeutral,
            DistanceFog {
                color: Color::srgb(0.62, 0.78, 0.92),
                falloff: FogFalloff::Linear {
                    start: 64.0,
                    end: 160.0,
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

    spawn_characters(&mut commands, &mut meshes, &mut materials, &spawn_list);
}

/// Low-poly stylised humans: procedural irregular flat-shaded body, arms,
/// head and hat (plus the selection indicator disk child).
fn spawn_characters(
    commands: &mut Commands,
    meshes: &mut Assets<BevyMesh>,
    materials: &mut Assets<StandardMaterial>,
    spawns: &[CharacterSpawn],
) {
    let ring_mesh = meshes.add(Cylinder::new(0.62, 0.04));
    let skin_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.68, 0.52),
        metallic: 0.0,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    let ring_material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.86, 0.28),
        emissive: Color::srgb(1.0, 0.72, 0.12).into(),
        metallic: 0.0,
        perceptual_roughness: 0.8,
        reflectance: 0.0,
        ..default()
    });
    for spawn in spawns {
        let seed = spawn.id as u64;
        let body_mesh = meshes.add(lowpoly::character_body(seed * 31 + 1));
        let head_mesh = meshes.add(lowpoly::character_head(seed * 37 + 2));
        let hat_mesh = meshes.add(lowpoly::character_hat(seed * 41 + 3));
        let arm_mesh = meshes.add(lowpoly::character_arm(seed * 43 + 4));
        let body_material = materials.add(StandardMaterial {
            base_color: Color::srgb(spawn.body[0], spawn.body[1], spawn.body[2]),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        });
        let hat_material = materials.add(StandardMaterial {
            base_color: Color::srgb(spawn.hat[0], spawn.hat[1], spawn.hat[2]),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        });
        commands
            .spawn((
                CharacterActor { id: spawn.id },
                Transform::from_xyz(spawn.position[0], spawn.position[1], spawn.position[2])
                    .with_rotation(Quat::from_rotation_y(spawn.yaw)),
                Visibility::Inherited,
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(body_mesh.clone()),
                    MeshMaterial3d(body_material.clone()),
                    Transform::from_xyz(0.0, 0.02, 0.0),
                ));
                parent.spawn((
                    Mesh3d(arm_mesh.clone()),
                    MeshMaterial3d(body_material.clone()),
                    Transform::from_xyz(-0.36, 0.72, 0.0)
                        .with_rotation(Quat::from_rotation_z(-0.22)),
                ));
                parent.spawn((
                    Mesh3d(arm_mesh.clone()),
                    MeshMaterial3d(body_material),
                    Transform::from_xyz(0.36, 0.72, 0.0).with_rotation(Quat::from_rotation_z(0.22)),
                ));
                parent.spawn((
                    Mesh3d(head_mesh.clone()),
                    MeshMaterial3d(skin_material.clone()),
                    Transform::from_xyz(0.0, 1.28, 0.0),
                ));
                parent.spawn((
                    Mesh3d(hat_mesh.clone()),
                    MeshMaterial3d(hat_material),
                    Transform::from_xyz(0.0, 1.42, 0.0),
                ));
                parent.spawn((
                    SelectionRing { id: spawn.id },
                    Mesh3d(ring_mesh.clone()),
                    MeshMaterial3d(ring_material.clone()),
                    Transform::from_xyz(0.0, 0.04, 0.0),
                    Visibility::Hidden,
                ));
            });
    }
}

/// Drives the follow camera from the logical player focus, anchors the
/// protagonist when `viewport_lock` is on, and shows selection disks.
#[allow(clippy::type_complexity)]
#[derive(SystemParam)]
struct CharacterRig<'w, 's> {
    camera_cfg: Res<'w, ludifex_bevy::LudifexCamera>,
    console: Res<'w, LudifexConsole>,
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
        anchor.0 = Vec3::new(x, map.height_at(x, z), z);
    }
    let first_person = camera_cfg.view_distance < 0.05;
    for (actor, mut transform, mut visibility) in &mut actors {
        if actor.id == 0 {
            transform.translation = anchor.0;
            transform.rotation = Quat::from_rotation_y(player.yaw);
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
