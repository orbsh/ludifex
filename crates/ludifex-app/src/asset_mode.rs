//! Scene-wide asset management main mode (only from god mode).
//!
//! Semi-transparent library panel with categories (characters, low-poly
//! animals, extensions). A Blender-style 3D cursor is placed on the ground;
//! choosing an asset calls a BotW-like amiibo drop: an egg shell falls from the
//! sky onto the cursor, shatters on landing and reveals the asset (the shell is
//! the visual form of fall-damage immunity).

use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh as BevyMesh;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;
use ludifex_bevy::{
    CollisionCylinder, LudifexConsole, LudifexModes, LudifexObstacles, LudifexWorld, MainMode,
};

use crate::animals::LOW_POLY_ANIMALS;
use crate::nameplate::{Nameplate, spawn_nameplate};
use crate::viewport_frame::{ViewportFrame, ray_from_screen};

const PANEL_WIDTH: f32 = 340.0;
const DROP_HEIGHT: f32 = 8.0;
const DROP_GRAVITY: f32 = 30.0;
const SCENE_YAW: f32 = std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssetCategory {
    Characters,
    Animals,
    Extensions,
}

#[derive(Debug, Clone)]
pub(crate) enum AssetKind {
    Scene {
        path: String,
        scale: f32,
        radius: f32,
        height: f32,
        nameplate_height: f32,
    },
    Extension {
        detail: String,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct AssetEntry {
    pub category: AssetCategory,
    pub label: String,
    pub kind: AssetKind,
}

#[derive(Resource, Debug, Clone)]
pub(crate) struct AssetCatalog {
    pub entries: Vec<AssetEntry>,
    pub tab: AssetCategory,
}

impl Default for AssetCatalog {
    fn default() -> Self {
        let mut entries = vec![
            AssetEntry {
                category: AssetCategory::Characters,
                label: "Hero 26.8k".to_string(),
                kind: AssetKind::Scene {
                    path: "wooden-mannequin/stylized-mannequin-rigged.glb".to_string(),
                    scale: 1.0,
                    radius: 0.34,
                    height: 1.75,
                    nameplate_height: 2.05,
                },
            },
            AssetEntry {
                category: AssetCategory::Characters,
                label: "Hero 2.7k".to_string(),
                kind: AssetKind::Scene {
                    path: "wooden-mannequin/stylized-mannequin-rigged-light.glb".to_string(),
                    scale: 1.0,
                    radius: 0.34,
                    height: 1.75,
                    nameplate_height: 2.05,
                },
            },
            AssetEntry {
                category: AssetCategory::Characters,
                label: "Stag 27k".to_string(),
                kind: AssetKind::Scene {
                    path: "red-deer-stag/red-deer-stag-high.glb".to_string(),
                    scale: 1.0,
                    radius: 0.65,
                    height: 2.0,
                    nameplate_height: 2.6,
                },
            },
            AssetEntry {
                category: AssetCategory::Characters,
                label: "Stag 2.7k".to_string(),
                kind: AssetKind::Scene {
                    path: "red-deer-stag/red-deer-stag-light.glb".to_string(),
                    scale: 1.0,
                    radius: 0.65,
                    height: 2.0,
                    nameplate_height: 2.6,
                },
            },
        ];
        for spec in LOW_POLY_ANIMALS {
            entries.push(AssetEntry {
                category: AssetCategory::Animals,
                label: format!("{} {}", spec.name, spec.tris),
                kind: AssetKind::Scene {
                    path: format!("low-poly-animals/low-poly-{}.glb", spec.slug),
                    scale: spec.scale,
                    radius: 0.45,
                    height: 1.2,
                    nameplate_height: 2.0,
                },
            });
        }
        let child_note = if std::env::var("LUDIFEX_CHILD_EXT").is_ok() {
            "stdio child host configured via LUDIFEX_CHILD_EXT"
        } else {
            "stdio child host — set LUDIFEX_CHILD_EXT to install"
        };
        for (label, detail) in [
            ("Wasm logic host", "sandboxed, fuel-limited, active"),
            ("Induction child host", child_note),
            ("Kernel extensions", "geometry / physics / render backends"),
            (
                "Content packs",
                "schema-bound data, identity/version/recall contract",
            ),
        ] {
            entries.push(AssetEntry {
                category: AssetCategory::Extensions,
                label: label.to_string(),
                kind: AssetKind::Extension {
                    detail: detail.to_string(),
                },
            });
        }
        Self {
            entries,
            tab: AssetCategory::Characters,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct AssetDropQueue {
    pending: Vec<usize>,
}

#[derive(Resource, Default)]
pub(crate) struct AssetCursor {
    pub position: Option<[f32; 2]>,
}

#[derive(Resource)]
struct AssetVisuals {
    egg_mesh: Handle<BevyMesh>,
    egg_material: Handle<StandardMaterial>,
}

#[derive(Component)]
struct AssetPanelRoot;

#[derive(Component)]
struct AssetSection(AssetCategory);

#[derive(Component)]
struct AssetTabButton(AssetCategory);

#[derive(Component)]
struct AssetCursorRoot;

#[derive(Component)]
struct DropPod {
    target: Vec3,
    scene: Handle<WorldAsset>,
    scale: f32,
    radius: f32,
    height: f32,
    nameplate_height: f32,
    name: String,
    elapsed: f32,
    start_y: f32,
}

#[derive(Component)]
struct EggShard {
    velocity: Vec3,
    spin: Vec3,
    life: f32,
}

pub(crate) struct LudifexAssetModePlugin;

impl Plugin for LudifexAssetModePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AssetCatalog>()
            .init_resource::<AssetDropQueue>()
            .init_resource::<AssetCursor>()
            .add_systems(Startup, (setup_asset_mode, spawn_asset_panel).chain())
            .add_systems(
                Update,
                (
                    sync_asset_panel,
                    handle_asset_ground_click,
                    process_drop_queue,
                    update_drop_pods,
                    update_egg_shards,
                    sync_asset_cursor,
                )
                    .chain(),
            );
    }
}

fn setup_asset_mode(
    mut commands: Commands,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let egg_mesh = meshes.add(Sphere::new(0.5));
    let egg_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.93, 0.82),
        emissive: LinearRgba::rgb(0.18, 0.16, 0.10),
        perceptual_roughness: 0.72,
        reflectance: 0.05,
        ..default()
    });
    let cursor_material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.36, 0.20),
        emissive: LinearRgba::rgb(0.9, 0.28, 0.10),
        unlit: true,
        ..default()
    });
    let bar_x = meshes.add(Cuboid::new(0.80, 0.025, 0.025));
    let bar_y = meshes.add(Cuboid::new(0.025, 0.80, 0.025));
    let bar_z = meshes.add(Cuboid::new(0.025, 0.025, 0.80));
    let dot = meshes.add(Sphere::new(0.07));
    commands.spawn((
        AssetCursorRoot,
        Transform::default(),
        Visibility::Hidden,
        children![
            (
                Mesh3d(bar_x),
                MeshMaterial3d(cursor_material.clone()),
                NotShadowCaster,
            ),
            (
                Mesh3d(bar_y),
                MeshMaterial3d(cursor_material.clone()),
                NotShadowCaster,
            ),
            (
                Mesh3d(bar_z),
                MeshMaterial3d(cursor_material.clone()),
                NotShadowCaster,
            ),
            (
                Mesh3d(dot),
                MeshMaterial3d(cursor_material),
                NotShadowCaster
            ),
        ],
    ));
    commands.insert_resource(AssetVisuals {
        egg_mesh,
        egg_material,
    });
}

fn spawn_asset_button(parent: &mut ChildSpawnerCommands, label: &str, width: f32, index: usize) {
    parent
        .spawn((
            Button,
            Hovered::default(),
            Node {
                width: px(width),
                padding: UiRect::axes(px(7), px(4)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.10, 0.15, 0.22, 0.92)),
            BorderColor::all(Color::srgba(0.44, 0.62, 0.82, 0.55)),
            children![(
                Text::new(label.to_string()),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.96, 1.0)),
            )],
        ))
        .observe(
            move |_activate: On<Activate>, mut queue: ResMut<AssetDropQueue>| {
                queue.pending.push(index);
            },
        );
}

fn spawn_tab_button(parent: &mut ChildSpawnerCommands, category: AssetCategory) {
    let label = match category {
        AssetCategory::Characters => "Characters",
        AssetCategory::Animals => "Animals",
        AssetCategory::Extensions => "Extensions",
    };
    parent
        .spawn((
            Button,
            Hovered::default(),
            AssetTabButton(category),
            Node {
                padding: UiRect::axes(px(9), px(4)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.12, 0.18, 0.26, 0.92)),
            BorderColor::all(Color::srgba(0.44, 0.62, 0.82, 0.55)),
            children![(
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.96, 1.0)),
            )],
        ))
        .observe(
            move |_activate: On<Activate>, mut catalog: ResMut<AssetCatalog>| {
                catalog.tab = category;
            },
        );
}

fn spawn_asset_panel(mut commands: Commands, catalog: Res<AssetCatalog>) {
    let entries: Vec<AssetEntry> = catalog.entries.clone();
    commands
        .spawn((
            AssetPanelRoot,
            Node {
                position_type: PositionType::Absolute,
                right: px(18),
                top: px(56),
                width: px(PANEL_WIDTH),
                max_height: percent(76),
                padding: UiRect::all(px(12)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(8)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.07, 0.11, 0.64)),
            BorderColor::all(Color::srgba(0.42, 0.60, 0.82, 0.55)),
            GlobalZIndex(68),
            Visibility::Hidden,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("ASSET MANAGEMENT · GOD"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.88, 0.45)),
            ));
            panel.spawn((
                Text::new("LMB ground = place drop cursor; click asset = amiibo drop (egg shell breaks on landing)"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.80, 0.92)),
            ));
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(6),
                    ..default()
                })
                .with_children(|tabs| {
                    spawn_tab_button(tabs, AssetCategory::Characters);
                    spawn_tab_button(tabs, AssetCategory::Animals);
                    spawn_tab_button(tabs, AssetCategory::Extensions);
                });
            for category in [
                AssetCategory::Characters,
                AssetCategory::Animals,
                AssetCategory::Extensions,
            ] {
                panel
                    .spawn((
                        AssetSection(category),
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: px(5),
                            row_gap: px(5),
                            width: percent(100),
                            ..default()
                        },
                        Visibility::Inherited,
                    ))
                    .with_children(|section| {
                        for (index, entry) in entries.iter().enumerate() {
                            if entry.category != category {
                                continue;
                            }
                            match &entry.kind {
                                AssetKind::Scene { .. } => {
                                    let width = if category == AssetCategory::Characters {
                                        PANEL_WIDTH - 26.0
                                    } else {
                                        154.0
                                    };
                                    spawn_asset_button(section, &entry.label, width, index);
                                }
                                AssetKind::Extension { detail } => {
                                    section.spawn((
                                        Node {
                                            width: percent(100),
                                            flex_direction: FlexDirection::Column,
                                            row_gap: px(1),
                                            padding: UiRect::axes(px(6), px(3)),
                                            border_radius: BorderRadius::all(px(4)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgba(0.08, 0.13, 0.19, 0.65)),
                                        children![
                                            (
                                                Text::new(entry.label.clone()),
                                                TextFont {
                                                    font_size: FontSize::Px(11.5),
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(0.92, 0.96, 1.0)),
                                            ),
                                            (
                                                Text::new(detail.clone()),
                                                TextFont {
                                                    font_size: FontSize::Px(10.0),
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(0.62, 0.76, 0.90)),
                                            ),
                                        ],
                                    ));
                                }
                            }
                        }
                    });
            }
        });
}

#[allow(clippy::type_complexity)]
fn sync_asset_panel(
    modes: Res<LudifexModes>,
    console: Res<LudifexConsole>,
    catalog: Res<AssetCatalog>,
    mut roots: Query<&mut Visibility, (With<AssetPanelRoot>, Without<AssetSection>)>,
    mut sections: Query<(&AssetSection, &mut Visibility), Without<AssetPanelRoot>>,
    mut tabs: Query<(&AssetTabButton, &mut BackgroundColor)>,
) {
    let open = modes.main == MainMode::Assets && !console.open && !console.help_open;
    for mut visibility in &mut roots {
        *visibility = if open {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (section, mut visibility) in &mut sections {
        *visibility = if section.0 == catalog.tab {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (tab, mut background) in &mut tabs {
        background.0 = if tab.0 == catalog.tab {
            Color::srgba(0.20, 0.32, 0.46, 0.96)
        } else {
            Color::srgba(0.12, 0.18, 0.26, 0.92)
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_asset_ground_click(
    modes: Res<LudifexModes>,
    console: Res<LudifexConsole>,
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    frames: Res<ViewportFrame>,
    cameras: Query<(&Camera, &GlobalTransform), With<crate::FollowCamera>>,
    world: Res<LudifexWorld>,
    mut cursor: ResMut<AssetCursor>,
) {
    if modes.main != MainMode::Assets || console.open || console.help_open {
        return;
    }
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let Some(window) = windows.iter().next() else {
        return;
    };
    let Some(screen) = window.cursor_position() else {
        return;
    };
    // Ignore clicks over the right-side asset panel.
    if screen.x > window.width() - PANEL_WIDTH - 28.0 {
        return;
    }
    let Some((camera, transform)) = cameras.iter().next() else {
        return;
    };
    let Some((origin, direction)) = ray_from_screen(&frames, camera, transform, screen) else {
        return;
    };
    let Some(map) = world.0.heightmap() else {
        return;
    };
    if let Some(hit) = map.raycast(origin.to_array(), direction.to_array(), 400.0) {
        cursor.position = Some([hit[0], hit[2]]);
    }
}

fn ensure_cursor(cursor: &mut AssetCursor, world: &LudifexWorld) {
    if cursor.position.is_none()
        && let Some(map) = world.0.heightmap()
    {
        let extent = map.cells as f32 * map.cell_size;
        cursor.position = Some([extent * 0.5, extent * 0.5]);
    }
}

#[allow(clippy::too_many_arguments)]
fn process_drop_queue(
    mut commands: Commands,
    modes: Res<LudifexModes>,
    mut queue: ResMut<AssetDropQueue>,
    catalog: Res<AssetCatalog>,
    mut cursor: ResMut<AssetCursor>,
    world: Res<LudifexWorld>,
    asset_server: Res<AssetServer>,
    visuals: Res<AssetVisuals>,
) {
    if modes.main != MainMode::Assets {
        queue.pending.clear();
        return;
    }
    ensure_cursor(&mut cursor, &world);
    let Some(position) = cursor.position else {
        queue.pending.clear();
        return;
    };
    let Some(map) = world.0.heightmap() else {
        queue.pending.clear();
        return;
    };
    let ground_y = map.height_at(position[0], position[1]);
    for index in queue.pending.drain(..) {
        let Some(entry) = catalog.entries.get(index) else {
            continue;
        };
        let AssetKind::Scene {
            path,
            scale,
            radius,
            height,
            nameplate_height,
        } = &entry.kind
        else {
            continue;
        };
        let scene = asset_server.load(GltfAssetLabel::Scene(0).from_asset(path.clone()));
        let shell_scale = (radius.max(0.4) * 1.5).clamp(0.45, 1.1);
        commands.spawn((
            DropPod {
                target: Vec3::new(position[0], ground_y, position[1]),
                scene,
                scale: *scale,
                radius: *radius,
                height: *height,
                nameplate_height: *nameplate_height,
                name: entry.label.clone(),
                elapsed: 0.0,
                start_y: ground_y + DROP_HEIGHT,
            },
            Transform::from_xyz(position[0], ground_y + DROP_HEIGHT, position[1]),
            Visibility::Inherited,
            children![(
                Mesh3d(visuals.egg_mesh.clone()),
                MeshMaterial3d(visuals.egg_material.clone()),
                Transform::from_scale(Vec3::new(shell_scale, shell_scale * 1.32, shell_scale)),
            )],
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn update_drop_pods(
    time: Res<Time>,
    mut commands: Commands,
    mut pods: Query<(Entity, &mut DropPod, &mut Transform)>,
    mut obstacles: ResMut<LudifexObstacles>,
    visuals: Res<AssetVisuals>,
) {
    let dt = time.delta_secs().clamp(0.0001, 0.1);
    for (entity, mut pod, mut transform) in &mut pods {
        pod.elapsed += dt;
        let fall = 0.5 * DROP_GRAVITY * pod.elapsed * pod.elapsed;
        if fall < DROP_HEIGHT {
            transform.translation.y = pod.start_y - fall;
            transform.rotate_y(dt * 1.8);
            continue;
        }
        let target = pod.target;
        let scene = pod.scene.clone();
        let scale = pod.scale;
        let radius = pod.radius;
        let height = pod.height;
        let nameplate_height = pod.nameplate_height;
        let name = pod.name.clone();
        commands.entity(entity).despawn();

        let root = commands
            .spawn((
                WorldAssetRoot(scene),
                Transform::from_xyz(target.x, target.y, target.z)
                    .with_rotation(Quat::from_rotation_y(SCENE_YAW))
                    .with_scale(Vec3::splat(scale)),
                Visibility::Inherited,
                Nameplate {
                    height: nameplate_height,
                },
            ))
            .id();
        spawn_nameplate(&mut commands, root, &name);
        obstacles.cylinders.push(CollisionCylinder {
            center: [target.x, target.z],
            radius: radius * scale.max(0.35),
            bottom: target.y,
            top: target.y + height,
        });
        // Shatter the egg shell into brief shards.
        let origin = target + Vec3::Y * 0.4;
        for index in 0..12 {
            let angle = index as f32 * std::f32::consts::TAU / 12.0;
            let speed = 1.6 + (index % 3) as f32 * 0.6;
            commands.spawn((
                Mesh3d(visuals.egg_mesh.clone()),
                MeshMaterial3d(visuals.egg_material.clone()),
                Transform::from_translation(origin).with_scale(Vec3::splat(0.14)),
                EggShard {
                    velocity: Vec3::new(
                        angle.cos() * speed,
                        2.2 + (index % 4) as f32 * 0.4,
                        angle.sin() * speed,
                    ),
                    spin: Vec3::new(angle.sin() * 7.0, 4.0, angle.cos() * 7.0),
                    life: 0.7,
                },
            ));
        }
    }
}

fn update_egg_shards(
    time: Res<Time>,
    mut commands: Commands,
    mut shards: Query<(Entity, &mut EggShard, &mut Transform)>,
) {
    let dt = time.delta_secs().clamp(0.0001, 0.1);
    for (entity, mut shard, mut transform) in &mut shards {
        shard.life -= dt;
        if shard.life <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        shard.velocity.y -= 12.0 * dt;
        transform.translation += shard.velocity * dt;
        transform.rotate_local_x(shard.spin.x * dt);
        transform.rotate_local_y(shard.spin.y * dt);
        transform.rotate_local_z(shard.spin.z * dt);
        transform.scale = Vec3::splat((0.14 * shard.life / 0.7).max(0.02));
    }
}

fn sync_asset_cursor(
    modes: Res<LudifexModes>,
    console: Res<LudifexConsole>,
    cursor: Res<AssetCursor>,
    world: Res<LudifexWorld>,
    mut roots: Query<(&mut Transform, &mut Visibility), With<AssetCursorRoot>>,
) {
    let active = modes.main == MainMode::Assets && !console.open && !console.help_open;
    let Some(position) = cursor.position else {
        for (_transform, mut visibility) in &mut roots {
            *visibility = Visibility::Hidden;
        }
        return;
    };
    let ground_y = world
        .0
        .heightmap()
        .map(|map| map.height_at(position[0], position[1]))
        .unwrap_or(0.0);
    for (mut transform, mut visibility) in &mut roots {
        *visibility = if active {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        transform.translation = Vec3::new(position[0], ground_y + 0.04, position[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_expected_categories_and_entries() {
        let catalog = AssetCatalog::default();
        let characters = catalog
            .entries
            .iter()
            .filter(|entry| entry.category == AssetCategory::Characters)
            .count();
        let animals = catalog
            .entries
            .iter()
            .filter(|entry| entry.category == AssetCategory::Animals)
            .count();
        let extensions = catalog
            .entries
            .iter()
            .filter(|entry| entry.category == AssetCategory::Extensions)
            .count();
        assert_eq!(characters, 4);
        assert_eq!(animals, LOW_POLY_ANIMALS.len());
        assert!(extensions >= 4);
        assert!(catalog.entries.iter().all(|entry| match &entry.kind {
            AssetKind::Scene { .. } | AssetKind::Extension { .. } => true,
        }));
    }
}
