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
/// Another 10x decimation of the hero GLB (2,675 triangles) for visual comparison.
pub(crate) const LIGHT_ASSET_PATH: &str = "wooden-mannequin/stylized-mannequin-rigged-light.glb";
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

/// Local transforms of the glTF scene at rest (bind pose), captured before the
/// walk clip ever runs so stationary characters can return to a still pose.
#[derive(Component)]
pub(crate) struct MannequinRestPose {
    transforms: Vec<(Entity, Transform)>,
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
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn start_mannequin_animations(
    mut commands: Commands,
    assets: Option<Res<MannequinAssets>>,
    mut players: Query<
        (Entity, &mut AnimationPlayer),
        (Added<AnimationPlayer>, Without<AnimationGraphHandle>),
    >,
    parents: Query<&ChildOf>,
    actors: Query<&CharacterActor>,
    children: Query<&Children>,
    transforms: Query<&Transform>,
) {
    let Some(assets) = assets else {
        return;
    };
    for (entity, mut player) in &mut players {
        commands
            .entity(entity)
            .insert(AnimationGraphHandle(assets.walk_graph.clone()));
        let mut rest = Vec::new();
        let mut stack = vec![entity];
        while let Some(current) = stack.pop() {
            if let Ok(transform) = transforms.get(current) {
                rest.push((current, *transform));
            }
            if let Ok(kids) = children.get(current) {
                stack.extend(kids.iter());
            }
        }
        commands
            .entity(entity)
            .insert(MannequinRestPose { transforms: rest });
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
        // Idle characters stay in the bind pose; the walk clip starts on demand.
        player.stop_all();
    }
}

/// Drives the walk clip from each character's root displacement per second:
/// stationary characters stay in the rest pose (no walking in place); moving
/// characters play the walk clip at a speed proportional to their motion.
pub(crate) fn drive_mannequin_animations(
    time: Res<Time>,
    assets: Option<Res<MannequinAssets>>,
    mut roots: Query<(&CharacterActor, &Transform, &mut MannequinMotion)>,
    mut players: Query<(&MannequinPlayer, &mut AnimationPlayer, &MannequinRestPose)>,
    mut bone_transforms: Query<&mut Transform, Without<CharacterActor>>,
) {
    let Some(assets) = assets else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0001, 0.1);
    let mut speeds: HashMap<u32, Option<f32>> = HashMap::new();
    for (actor, transform, mut motion) in &mut roots {
        let position = transform.translation;
        let moved = motion
            .last_position
            .map_or(0.0, |last| (position - last).length());
        motion.last_position = Some(position);
        let speed = moved / dt;
        let target_walk = ((speed - 0.08) / 2.5).clamp(0.0, 1.0);
        motion.walk += (target_walk - motion.walk) * (1.0 - (-dt * 9.0).exp());
        let clip_speed = if speed > 0.08 {
            Some(0.15 + motion.walk * 1.15)
        } else {
            None
        };
        speeds.insert(actor.id, clip_speed);
    }
    for (player, mut animation, rest) in &mut players {
        let Some(speed) = speeds.get(&player.actor).copied().flatten() else {
            if animation.is_playing_animation(assets.walk_node) {
                animation.stop(assets.walk_node);
            }
            for (entity, transform) in &rest.transforms {
                if let Ok(mut current) = bone_transforms.get_mut(*entity) {
                    *current = *transform;
                }
            }
            continue;
        };
        animation.play(assets.walk_node).repeat().set_speed(speed);
    }
}
