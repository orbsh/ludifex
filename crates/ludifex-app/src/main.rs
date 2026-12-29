//! The ludifex window application: a roaming camera over the default showcase
//! heightfield valley (mountains, carved rivers, rule-based vegetation), with
//! sculpt brushes for terrain, the `?` help overlay and the `:` command console.
//!
//! Run with `cargo run -p ludifex-app -- [seed]`.

mod ui;

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::mesh::Mesh as BevyMesh;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::window::WindowPlugin;
use ludifex_bevy::{LudifexPlayer, LudifexPlugin, LudifexWorld};
use ludifex_kernel::MeshBackend;
use ludifex_logic::{ChildSpec, ProcessLogicHost};
use ludifex_world::{HeightMap, VegetationKind};
use ui::LudifexUiPlugin;

const DEFAULT_SEED: u64 = 2026;

#[derive(Resource, Clone, Copy)]
struct DevSeed(u64);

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
                .with_gpu_occlusion_culling(true)
                .with_process_logic(build_process_logic()),
            LudifexUiPlugin,
        ))
        .add_systems(Startup, setup_scene)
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

fn setup_scene(
    seed: Res<DevSeed>,
    mut commands: Commands,
    mut world: ResMut<LudifexWorld>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let map = HeightMap::dev(seed.0);
    let spawn_x = 64.0f32;
    let spawn_z = 104.0f32;
    let spawn_y = map.height_at(spawn_x, spawn_z) + 1.7;
    let vegetation = map.scatter_vegetation();
    world.0.set_heightmap(map);

    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        Transform::from_xyz(spawn_x, spawn_y, spawn_z),
        LudifexPlayer {
            yaw: 0.0,
            pitch: -0.12,
            speed: 6.0,
        },
        Tonemapping::KhronosPbrNeutral,
        DistanceFog {
            color: Color::srgb(0.62, 0.78, 0.92),
            falloff: FogFalloff::Linear {
                start: 64.0,
                end: 160.0,
            },
            ..default()
        },
    ));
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

    // Low-poly stylised vegetation meshes and per-kind materials.
    let reed_mesh = meshes.add(Cone::new(0.13, 1.15));
    let willow_mesh = meshes.add(Sphere::new(1.15).mesh().ico(2).unwrap());
    let broadleaf_mesh = meshes.add(Sphere::new(1.05).mesh().ico(2).unwrap());
    let conifer_mesh = meshes.add(Cone::new(0.85, 2.7));
    let fern_mesh = meshes.add(Cone::new(0.55, 0.65));
    let flower_mesh = meshes.add(Sphere::new(0.18).mesh().ico(1).unwrap());
    let grass_mesh = meshes.add(Cone::new(0.20, 0.48));

    let mat = |materials: &mut Assets<StandardMaterial>, r: f32, g: f32, b: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })
    };
    let reed_mat = mat(&mut materials, 0.52, 0.64, 0.26);
    let willow_mat = mat(&mut materials, 0.42, 0.63, 0.32);
    let broadleaf_mat = mat(&mut materials, 0.22, 0.52, 0.22);
    let conifer_mat = mat(&mut materials, 0.12, 0.36, 0.21);
    let fern_mat = mat(&mut materials, 0.19, 0.47, 0.25);
    let flower_mat = mat(&mut materials, 0.86, 0.72, 0.30);
    let grass_mat = mat(&mut materials, 0.34, 0.60, 0.25);

    for instance in vegetation {
        let (mesh, material, y_offset) = match instance.kind {
            VegetationKind::Reed => (reed_mesh.clone(), reed_mat.clone(), 0.58),
            VegetationKind::Willow => (willow_mesh.clone(), willow_mat.clone(), 1.5),
            VegetationKind::Broadleaf => (broadleaf_mesh.clone(), broadleaf_mat.clone(), 1.45),
            VegetationKind::Conifer => (conifer_mesh.clone(), conifer_mat.clone(), 1.35),
            VegetationKind::Fern => (fern_mesh.clone(), fern_mat.clone(), 0.3),
            VegetationKind::Flower => (flower_mesh.clone(), flower_mat.clone(), 0.2),
            VegetationKind::GrassTuft => (grass_mesh.clone(), grass_mat.clone(), 0.24),
        };
        let height_scale = match instance.kind {
            VegetationKind::Reed => instance.scale * 1.5,
            VegetationKind::Willow => instance.scale * 1.15,
            VegetationKind::Broadleaf => instance.scale,
            VegetationKind::Conifer => instance.scale * 1.1,
            VegetationKind::Fern => instance.scale * 0.6,
            VegetationKind::Flower => instance.scale * 0.8,
            VegetationKind::GrassTuft => instance.scale * 0.7,
        };
        let y = instance.position[1] + y_offset * height_scale;
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_xyz(instance.position[0], y, instance.position[2])
                .with_rotation(Quat::from_rotation_y(instance.rotation))
                .with_scale(Vec3::new(instance.scale, height_scale, instance.scale)),
        ));
    }
}
