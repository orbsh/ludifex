//! Wooden artist's mannequin characters loaded from a CC0 rigged glTF asset.
//!
//! Asset source: Grab3D "Wooden Mannequin" (rigged sibling, CC0 1.0) —
//! `assets/wooden-mannequin/stylized-mannequin-rigged.glb`. The file ships
//! pale ash wood with subtle grain, walnut ball joints, brass pins, a
//! faceless oval head, and looping `walk` / `run` skeleton animations. Each
//! character reuses the glTF scene as a child of its `CharacterActor` root;
//! the `walk` clip speed follows the root's movement each frame.

use std::collections::HashMap;

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;

use crate::CharacterActor;

pub(crate) const ASSET_PATH: &str = "wooden-mannequin/stylized-mannequin-rigged.glb";
/// CC0 reference mannequin from kernelCAD (548 triangles, 14 GLB nodes).
pub(crate) const KERNELCAD_ASSET_PATH: &str = "kernelcad-mannequin/mannequin.glb";
/// CC0 low-poly wooden artist's figure from 3dassets.dev (838 triangles,
/// authored 0.304 m tall including its stand).
pub(crate) const THREE_DASSETS_ASSET_PATH: &str = "3dassets-mannequin/mannequin.glb";
/// CC0 wooden artist mannequin from mint.gg (19,436 triangles, 1.5 MB).
pub(crate) const MINT_ASSET_PATH: &str = "mint-mannequin/mannequin.glb";
const WALK_ANIMATION_INDEX: usize = 1;
/// glTF characters face +Z; Bevy's forward is -Z.
const SCENE_YAW: f32 = std::f32::consts::PI;

#[derive(Resource, Clone)]
pub(crate) struct MannequinAssets {
    pub scene: Handle<WorldAsset>,
    pub walk_graph: Handle<AnimationGraph>,
    pub walk_node: AnimationNodeIndex,
}

impl MannequinAssets {
    pub fn load(asset_server: &AssetServer, animation_graphs: &mut Assets<AnimationGraph>) -> Self {
        let scene = asset_server.load(GltfAssetLabel::Scene(0).from_asset(ASSET_PATH));
        let walk_clip = asset_server
            .load(GltfAssetLabel::Animation(WALK_ANIMATION_INDEX).from_asset(ASSET_PATH));
        let (walk_graph, walk_node) = AnimationGraph::from_clip(walk_clip);
        let walk_graph = animation_graphs.add(walk_graph);
        Self {
            scene,
            walk_graph,
            walk_node,
        }
    }
}

/// Per-character motion state used to modulate the walk animation speed.
#[derive(Component)]
pub(crate) struct MannequinMotion {
    last_position: Option<Vec3>,
    walk: f32,
}

impl Default for MannequinMotion {
    fn default() -> Self {
        Self {
            last_position: None,
            walk: 0.0,
        }
    }
}

/// Links a glTF `AnimationPlayer` entity back to its `CharacterActor` id.
#[derive(Component)]
pub(crate) struct MannequinPlayer {
    pub actor: u32,
}

/// Spawns the glTF mannequin scene under a character root. The scene is turned
/// to face the character's forward (-Z).
pub(crate) fn spawn_mannequin(root: &mut ChildSpawnerCommands, assets: &MannequinAssets) {
    root.spawn((
        WorldAssetRoot(assets.scene.clone()),
        Transform::from_rotation(Quat::from_rotation_y(SCENE_YAW)),
    ));
}

/// Spawns a static glTF scene with the same glTF-to-Bevy yaw convention.
/// `scale` and `y_offset` normalize reference assets to the scene's height
/// and ground plane.
pub(crate) fn spawn_static_scene(
    root: &mut ChildSpawnerCommands,
    scene: Handle<WorldAsset>,
    scale: f32,
    y_offset: f32,
) {
    root.spawn((
        WorldAssetRoot(scene),
        Transform::from_xyz(0.0, y_offset, 0.0)
            .with_rotation(Quat::from_rotation_y(SCENE_YAW))
            .with_scale(Vec3::splat(scale)),
    ));
}

/// Starts the looping walk clip on each newly spawned glTF character and tags
/// its player with the owning actor id.
#[allow(clippy::type_complexity)]
pub(crate) fn start_mannequin_animations(
    mut commands: Commands,
    assets: Option<Res<MannequinAssets>>,
    mut players: Query<
        (Entity, &mut AnimationPlayer),
        (Added<AnimationPlayer>, Without<AnimationGraphHandle>),
    >,
    parents: Query<&ChildOf>,
    actors: Query<&CharacterActor>,
) {
    let Some(assets) = assets else {
        return;
    };
    for (entity, mut player) in &mut players {
        commands
            .entity(entity)
            .insert(AnimationGraphHandle(assets.walk_graph.clone()));
        let mut current = entity;
        for _ in 0..16 {
            if let Ok(actor) = actors.get(current) {
                commands
                    .entity(entity)
                    .insert(MannequinPlayer { actor: actor.id });
                break;
            }
            let Ok(child_of) = parents.get(current) else {
                break;
            };
            current = child_of.parent();
        }
        player.play(assets.walk_node).repeat().set_speed(0.15);
    }
}

/// Modulates each character's walk clip speed from its root displacement per
/// second: a slow shuffle at rest and a full walk while moving.
pub(crate) fn drive_mannequin_animations(
    time: Res<Time>,
    assets: Option<Res<MannequinAssets>>,
    mut roots: Query<(&CharacterActor, &Transform, &mut MannequinMotion)>,
    mut players: Query<(&MannequinPlayer, &mut AnimationPlayer)>,
) {
    let Some(assets) = assets else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0001, 0.1);
    let mut speeds: HashMap<u32, f32> = HashMap::new();
    for (actor, transform, mut motion) in &mut roots {
        let position = transform.translation;
        let moved = motion
            .last_position
            .map_or(0.0, |last| (position - last).length());
        motion.last_position = Some(position);
        let speed = moved / dt;
        let target_walk = ((speed - 0.05) / 2.5).clamp(0.0, 1.0);
        motion.walk += (target_walk - motion.walk) * (1.0 - (-dt * 9.0).exp());
        speeds.insert(actor.id, 0.15 + motion.walk * 1.15);
    }
    for (player, mut animation) in &mut players {
        if let Some(speed) = speeds.get(&player.actor) {
            animation.play(assets.walk_node).repeat().set_speed(*speed);
        }
    }
}
