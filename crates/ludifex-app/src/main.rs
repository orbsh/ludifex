//! The ludifex window application: a fly camera over deterministic voxel
//! terrain with left/right click dig and place.
//!
//! Run with `cargo run -p ludifex-app --release -- [seed]`.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, WindowPlugin};
use ludifex_bevy::{LudifexPlayer, LudifexPlugin};
use ludifex_kernel::MeshBackend;
use ludifex_world::TerrainGenerator;

const DEFAULT_SEED: u64 = 2026;

fn main() {
    let seed = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SEED);
    let terrain = TerrainGenerator::new(seed);
    let spawn_height = terrain.height_at(8, 24) as f32;

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!("ludifex — seed {seed} | WASD move, Space/Shift up/down, mouse look, LMB dig, RMB place, Esc release cursor"),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(
            LudifexPlugin::new(MeshBackend::new())
                .with_terrain(terrain)
                .with_gpu_occlusion_culling(true),
        )
        .add_systems(Startup, (grab_cursor, setup_scene(spawn_height)))
        .add_systems(Update, toggle_cursor_lock)
        .run();
}

fn grab_cursor(mut cursor: Single<&mut CursorOptions>) {
    cursor.grab_mode = CursorGrabMode::Locked;
    cursor.visible = false;
}

fn toggle_cursor_lock(keys: Res<ButtonInput<KeyCode>>, mut cursor: Single<&mut CursorOptions>) {
    if keys.just_pressed(KeyCode::Escape) {
        let locked = cursor.grab_mode != CursorGrabMode::None;
        cursor.grab_mode = if locked {
            CursorGrabMode::None
        } else {
            CursorGrabMode::Locked
        };
        cursor.visible = locked;
    }
}

fn setup_scene(spawn_height: f32) -> impl Fn(Commands) {
    move |mut commands: Commands| {
        commands.spawn((
            Camera3d::default(),
            Transform::from_xyz(8.0, spawn_height + 10.0, 24.0),
            LudifexPlayer {
                yaw: 0.0,
                pitch: -0.35,
                speed: 12.0,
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
            Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.9, 0.6, 0.0)),
        ));
        commands.insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.72, 0.82, 1.0),
            brightness: 120.0,
            ..default()
        });
        commands.insert_resource(ClearColor(Color::srgb(0.50, 0.74, 0.94)));
    }
}
