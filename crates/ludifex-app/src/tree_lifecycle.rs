//! Runtime tree felling: collision cleanup, a flying trunk on chop or direct
//! disappearance on shockwave, and a canopy burst of small cubes that drift,
//! spin and shrink away. Requests are simple data so any future melee or
//! shockwave action can queue them.

use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh as BevyMesh;
use bevy::prelude::*;
use ludifex_bevy::{CanopyPlatform, CollisionBox, LudifexConsole, LudifexObstacles};
use std::collections::BTreeMap;

use crate::canopy::{CanopyLayout, CanopyMaterials, CanopySeason, CanopyVisual};
use crate::lowpoly::{rand_signed, rand_unit};

#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct TreeCanopyRoot {
    pub index: usize,
}

#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct TreeTrunkRoot {
    pub index: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct TreeCollisionEntry {
    pub trunk: CollisionBox,
    /// Solid full-collision blocks from thickened omni canopy slabs.
    pub boxes: Vec<CollisionBox>,
    pub platforms: Vec<CanopyPlatform>,
    pub alive: bool,
}

/// Per-tree collision snapshot; rebuilding the obstacle lists from the alive
/// entries removes a felled tree's trunk and canopy platforms cleanly even
/// when other trees overlap it.
#[derive(Resource, Debug, Default, Clone)]
pub(crate) struct TreeCollisions {
    pub entries: BTreeMap<usize, TreeCollisionEntry>,
}

impl TreeCollisions {
    pub(crate) fn apply(&self, obstacles: &mut LudifexObstacles) {
        obstacles.static_boxes = self
            .entries
            .values()
            .filter(|entry| entry.alive)
            .flat_map(|entry| std::iter::once(entry.trunk).chain(entry.boxes.iter().copied()))
            .collect();
        obstacles.canopy_platforms = self
            .entries
            .values()
            .filter(|entry| entry.alive)
            .flat_map(|entry| entry.platforms.iter().copied())
            .collect();
    }
}

#[derive(Resource, Clone)]
pub(crate) struct TreeLiveAssets {
    pub cube_mesh: Handle<BevyMesh>,
    pub bark: Handle<StandardMaterial>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum TreeRequest {
    Chop {
        origin: [f32; 2],
        direction: [f32; 2],
        range: f32,
    },
    Shockwave {
        origin: [f32; 2],
        radius: f32,
    },
}

#[derive(Resource, Default)]
pub(crate) struct TreeRequests {
    pub queue: Vec<TreeRequest>,
}

impl TreeRequests {
    pub(crate) fn chop(&mut self, origin: [f32; 2], direction: [f32; 2], range: f32) {
        self.queue.push(TreeRequest::Chop {
            origin,
            direction,
            range,
        });
    }

    pub(crate) fn shockwave(&mut self, origin: [f32; 2], radius: f32) {
        self.queue.push(TreeRequest::Shockwave { origin, radius });
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DebrisCause {
    Chop { direction: Vec3 },
    Shockwave { origin: [f32; 2] },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DebrisSpawn {
    pub position: Vec3,
    pub velocity: Vec3,
    pub spin_axis: Vec3,
    pub spin_speed: f32,
    pub lifetime: f32,
    pub size: f32,
    pub shadow: bool,
}

#[derive(Component)]
struct DissolvingCube {
    velocity: Vec3,
    spin_axis: Vec3,
    spin_speed: f32,
    start_rotation: Quat,
    age: f32,
    lifetime: f32,
    base_size: f32,
}

#[derive(Component)]
struct FlyingTrunk {
    velocity: Vec3,
    angular_velocity: Vec3,
    start_rotation: Quat,
    base_scale: Vec3,
    age: f32,
    lifetime: f32,
}

/// A trunk chopped down into static timber lying on the ground.
#[derive(Component)]
pub(crate) struct GroundedLog;

enum TreeDeath {
    Chop { direction: Vec3 },
    Shockwave { origin: [f32; 2] },
}

pub(crate) struct LudifexTreeLifecyclePlugin;

impl Plugin for LudifexTreeLifecyclePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TreeRequests>()
            .init_resource::<TreeCollisions>()
            .add_systems(
                Update,
                (
                    process_tree_requests,
                    animate_tree_debris,
                    animate_flying_trunks,
                )
                    .chain(),
            );
    }
}

/// Sample the canopy volume into small cube debris. Count scales with the
/// canopy volume but is capped so one shockwave cannot flood the scene.
pub(crate) fn plan_debris(
    layout: &CanopyLayout,
    origin: Vec3,
    seed: u64,
    cause: DebrisCause,
) -> Vec<DebrisSpawn> {
    let pieces = &layout.pieces;
    if pieces.is_empty() {
        return Vec::new();
    }
    let mut weights = Vec::with_capacity(pieces.len());
    let mut total = 0.0f32;
    for piece in pieces {
        let volume = (piece.half[0] * piece.half[1] * piece.half[2] * 8.0).max(1e-4);
        weights.push(volume);
        total += volume;
    }
    let count = ((total / 0.07).round() as usize).clamp(24, 140);
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let k = index as u64;
        let target = rand_unit(seed, 900 + k, 1) * total;
        let mut cumulative = 0.0f32;
        let mut piece = pieces.last().unwrap();
        for (candidate, weight) in pieces.iter().zip(weights.iter()) {
            cumulative += *weight;
            if target <= cumulative {
                piece = candidate;
                break;
            }
        }
        let local = Vec3::new(
            piece.center[0] + rand_signed(seed, 1100 + k * 4, 1) * piece.half[0],
            piece.center[1] + rand_signed(seed, 1101 + k * 4, 1) * piece.half[1],
            piece.center[2] + rand_signed(seed, 1102 + k * 4, 1) * piece.half[2],
        );
        let position = origin + local;
        let (radial, speed, lift) = match cause {
            DebrisCause::Chop { direction } => {
                let dir = Vec3::new(direction.x, 0.0, direction.z)
                    .try_normalize()
                    .unwrap_or(Vec3::Z);
                let outward = Vec3::new(local.x, 0.0, local.z).normalize_or_zero();
                (
                    dir * 0.65 + outward * 0.35,
                    1.6 + 1.4 * rand_unit(seed, 1400 + k, 1),
                    1.0 + 1.6 * rand_unit(seed, 1401 + k, 1),
                )
            }
            DebrisCause::Shockwave { origin: shock } => {
                let dx = position.x - shock[0];
                let dz = position.z - shock[1];
                let outward = Vec3::new(dx, 0.0, dz).normalize_or_zero();
                let local_out = Vec3::new(local.x, 0.0, local.z).normalize_or_zero();
                (
                    outward * 0.7 + local_out * 0.3,
                    4.0 + 3.0 * rand_unit(seed, 1400 + k, 1),
                    2.0 + 2.2 * rand_unit(seed, 1401 + k, 1),
                )
            }
        };
        let jitter = Vec3::new(
            rand_signed(seed, 1500 + k * 3, 1),
            rand_signed(seed, 1501 + k * 3, 1),
            rand_signed(seed, 1502 + k * 3, 1),
        ) * 0.35;
        let velocity = radial.normalize_or_zero() * speed + Vec3::Y * lift + jitter;
        let spin_axis = Vec3::new(
            rand_signed(seed, 1600 + k * 3, 1),
            rand_signed(seed, 1601 + k * 3, 1),
            rand_signed(seed, 1602 + k * 3, 1),
        )
        .try_normalize()
        .unwrap_or(Vec3::X);
        out.push(DebrisSpawn {
            position,
            velocity,
            spin_axis,
            spin_speed: 2.0 + 6.0 * rand_unit(seed, 1700 + k, 1),
            lifetime: 0.9 + 0.9 * rand_unit(seed, 1701 + k, 1),
            size: 0.16 + 0.16 * rand_unit(seed, 1702 + k, 1),
            shadow: rand_unit(seed, 1703 + k, 1) > 0.62,
        });
    }
    out
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn process_tree_requests(
    mut commands: Commands,
    mut requests: ResMut<TreeRequests>,
    mut collisions: ResMut<TreeCollisions>,
    mut obstacles: ResMut<LudifexObstacles>,
    assets: Option<Res<TreeLiveAssets>>,
    materials: Option<Res<CanopyMaterials>>,
    season: Option<Res<CanopySeason>>,
    mut console: Option<ResMut<LudifexConsole>>,
    roots: Query<(Entity, &TreeCanopyRoot, &Transform, &CanopyVisual)>,
    trunks: Query<(Entity, &TreeTrunkRoot, &Transform)>,
    children: Query<&Children>,
) {
    if requests.queue.is_empty() {
        return;
    }
    let queue = std::mem::take(&mut requests.queue);
    let Some(assets) = assets else {
        return;
    };
    let Some(materials) = materials else {
        return;
    };
    let season = season.map(|season| *season).unwrap_or_default();
    let mut metas: Vec<(usize, Entity, Vec2)> = roots
        .iter()
        .filter_map(|(entity, root, transform, _)| {
            collisions
                .entries
                .get(&root.index)
                .is_some_and(|entry| entry.alive)
                .then_some((
                    root.index,
                    entity,
                    Vec2::new(transform.translation.x, transform.translation.z),
                ))
        })
        .collect();
    metas.sort_by_key(|(index, _, _)| *index);
    let mut felled = 0usize;
    for request in queue {
        match request {
            TreeRequest::Chop {
                origin,
                direction,
                range,
            } => {
                let origin2 = Vec2::from(origin);
                let target = metas
                    .iter()
                    .filter(|(_, _, point)| point.distance(origin2) <= range)
                    .min_by(|(index_a, _, point_a), (index_b, _, point_b)| {
                        point_a
                            .distance(origin2)
                            .total_cmp(&point_b.distance(origin2))
                            .then(index_a.cmp(index_b))
                    })
                    .copied();
                if let Some((index, root_entity, point)) = target {
                    let death_dir = if direction[0].abs() + direction[1].abs() > 1e-4 {
                        Vec3::new(direction[0], 0.0, direction[1])
                    } else {
                        Vec3::new(point.x - origin[0], 0.0, point.y - origin[1])
                    };
                    if fall_tree(
                        &mut commands,
                        &assets,
                        &materials,
                        season,
                        &mut collisions,
                        &roots,
                        &trunks,
                        &children,
                        root_entity,
                        index,
                        TreeDeath::Chop {
                            direction: death_dir,
                        },
                    ) {
                        felled += 1;
                    }
                }
            }
            TreeRequest::Shockwave { origin, radius } => {
                let origin2 = Vec2::from(origin);
                let targets: Vec<(usize, Entity)> = metas
                    .iter()
                    .filter(|(_, _, point)| point.distance(origin2) <= radius)
                    .map(|(index, entity, _)| (*index, *entity))
                    .collect();
                for (index, root_entity) in targets {
                    if fall_tree(
                        &mut commands,
                        &assets,
                        &materials,
                        season,
                        &mut collisions,
                        &roots,
                        &trunks,
                        &children,
                        root_entity,
                        index,
                        TreeDeath::Shockwave { origin },
                    ) {
                        felled += 1;
                    }
                }
            }
        }
    }
    if felled > 0 {
        collisions.apply(&mut obstacles);
        if let Some(console) = console.as_mut() {
            console.log(format!("trees felled: {felled}"));
            console.revision = console.revision.wrapping_add(1);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fall_tree(
    commands: &mut Commands,
    assets: &TreeLiveAssets,
    materials: &CanopyMaterials,
    season: CanopySeason,
    collisions: &mut TreeCollisions,
    roots: &Query<(Entity, &TreeCanopyRoot, &Transform, &CanopyVisual)>,
    trunks: &Query<(Entity, &TreeTrunkRoot, &Transform)>,
    children: &Query<&Children>,
    root_entity: Entity,
    index: usize,
    death: TreeDeath,
) -> bool {
    let Some(entry) = collisions.entries.get_mut(&index) else {
        return false;
    };
    if !entry.alive {
        return false;
    }
    entry.alive = false;
    let Ok((_, _, transform, visual)) = roots.get(root_entity) else {
        return true;
    };
    let origin = transform.translation;
    let layout = &visual.layout;
    let seed = 0xdfb0_0000u64 ^ (index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let cause = match death {
        TreeDeath::Chop { direction } => DebrisCause::Chop { direction },
        TreeDeath::Shockwave { origin } => DebrisCause::Shockwave { origin },
    };
    let lit = materials
        .lit
        .get(&(season, layout.kind))
        .cloned()
        .unwrap_or_else(|| materials.outline.clone());
    let shadow = materials
        .shadow
        .get(&(season, layout.kind))
        .cloned()
        .unwrap_or_else(|| lit.clone());
    for spawn in plan_debris(layout, origin, seed, cause) {
        let rotation = Quat::from_axis_angle(
            spawn.spin_axis,
            rand_unit(seed, 1800 + spawn.position.x.to_bits() as u64, 1) * std::f32::consts::TAU,
        );
        commands.spawn((
            Mesh3d(assets.cube_mesh.clone()),
            MeshMaterial3d(if spawn.shadow {
                shadow.clone()
            } else {
                lit.clone()
            }),
            Transform::from_translation(spawn.position)
                .with_rotation(rotation)
                .with_scale(Vec3::splat(spawn.size)),
            DissolvingCube {
                velocity: spawn.velocity,
                spin_axis: spawn.spin_axis,
                spin_speed: spawn.spin_speed,
                start_rotation: rotation,
                age: 0.0,
                lifetime: spawn.lifetime,
                base_size: spawn.size,
            },
            NotShadowCaster,
        ));
    }
    if let Some((trunk_entity, _, trunk_transform)) =
        trunks.iter().find(|(_, root, _)| root.index == index)
    {
        let scale = trunk_transform.scale;
        let base = trunk_transform.translation;
        let center = base + Vec3::Y * (scale.y * 0.5);
        commands.entity(trunk_entity).despawn();
        match death {
            TreeDeath::Chop { direction } => {
                // Chopping turns the trunk into timber lying on the ground.
                let dir = Vec3::new(direction.x, 0.0, direction.z)
                    .try_normalize()
                    .unwrap_or(Vec3::Z);
                let yaw = dir.x.atan2(dir.z);
                let rotation = Quat::from_rotation_y(yaw);
                let perpendicular = Vec3::new(-dir.z, 0.0, dir.x);
                let width = scale.x.max(0.12);
                let half_length = (scale.y * 0.5).max(width * 0.8);
                let ground_y = base.y + width * 0.5 + 0.02;
                for (side, along) in [(-1.0f32, -0.15f32), (1.0f32, 0.15f32)] {
                    let offset = perpendicular * (width * 0.8 * side) + dir * along;
                    commands.spawn((
                        Mesh3d(assets.cube_mesh.clone()),
                        MeshMaterial3d(assets.bark.clone()),
                        Transform::from_translation(Vec3::new(
                            base.x + offset.x,
                            ground_y,
                            base.z + offset.z,
                        ))
                        .with_rotation(rotation)
                        .with_scale(Vec3::new(width, width, half_length)),
                        GroundedLog,
                    ));
                }
            }
            TreeDeath::Shockwave { origin: shock } => {
                // A strong shockwave launches the trunk away from the blast
                // along the radial force through its centre of mass; gravity
                // then carries it on a parabolic arc.
                let radial = Vec3::new(base.x - shock[0], 0.0, base.z - shock[1]);
                let dir = radial.try_normalize().unwrap_or_else(|| {
                    let fallback_angle = (index as f32 * 2.399_963_1) % std::f32::consts::TAU;
                    Vec3::new(fallback_angle.cos(), 0.0, fallback_angle.sin())
                });
                let velocity = dir * (6.5 + 2.5 * rand_unit(seed, 2000, 1))
                    + Vec3::Y * (5.0 + 2.0 * rand_unit(seed, 2001, 1));
                let angular_velocity = Vec3::new(
                    rand_signed(seed, 2002, 1) * 7.0,
                    rand_signed(seed, 2003, 1) * 4.0,
                    rand_signed(seed, 2004, 1) * 7.0,
                );
                commands.spawn((
                    Mesh3d(assets.cube_mesh.clone()),
                    MeshMaterial3d(assets.bark.clone()),
                    Transform::from_translation(center)
                        .with_scale(Vec3::new(scale.x, scale.y, scale.z)),
                    FlyingTrunk {
                        velocity,
                        angular_velocity,
                        start_rotation: Quat::IDENTITY,
                        base_scale: Vec3::new(scale.x, scale.y, scale.z),
                        age: 0.0,
                        lifetime: 3.2,
                    },
                ));
            }
        }
    }
    despawn_tree(commands, children, root_entity);
    true
}

fn despawn_tree(commands: &mut Commands, children: &Query<&Children>, entity: Entity) {
    if let Ok(kids) = children.get(entity) {
        for child in kids.iter() {
            despawn_tree(commands, children, child);
        }
    }
    commands.entity(entity).despawn();
}

fn animate_tree_debris(
    time: Res<Time>,
    mut commands: Commands,
    mut cubes: Query<(Entity, &mut Transform, &mut DissolvingCube)>,
) {
    let dt = time.delta_secs();
    for (entity, mut transform, mut cube) in &mut cubes {
        cube.age += dt;
        if cube.age >= cube.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let progress = (cube.age / cube.lifetime).clamp(0.0, 1.0);
        cube.velocity *= (1.0 - 1.5 * dt).max(0.0);
        cube.velocity.y += 0.45 * dt;
        transform.translation += cube.velocity * dt;
        transform.rotation =
            cube.start_rotation * Quat::from_axis_angle(cube.spin_axis, cube.spin_speed * cube.age);
        let shrink = (1.0 - progress).sqrt().clamp(0.0, 1.0);
        transform.scale = Vec3::splat(cube.base_size * shrink);
    }
}

fn animate_flying_trunks(
    time: Res<Time>,
    mut commands: Commands,
    mut trunks: Query<(Entity, &mut Transform, &mut FlyingTrunk)>,
) {
    let dt = time.delta_secs();
    for (entity, mut transform, mut trunk) in &mut trunks {
        trunk.age += dt;
        if trunk.age >= trunk.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        trunk.velocity.y -= 9.8 * dt;
        transform.translation += trunk.velocity * dt;
        let spin = trunk.angular_velocity.length();
        if spin > 1e-4 {
            transform.rotation = trunk.start_rotation
                * Quat::from_axis_angle(trunk.angular_velocity / spin, spin * trunk.age);
        }
        let fade_window = 0.35;
        if trunk.age > trunk.lifetime - fade_window {
            let k = ((trunk.lifetime - trunk.age) / fade_window).clamp(0.0, 1.0);
            transform.scale = trunk.base_scale * k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canopy::{CanopyPiece, PieceKind};
    use ludifex_world::VegetationKind;

    fn sample_layout() -> CanopyLayout {
        CanopyLayout {
            kind: VegetationKind::Broadleaf,
            pieces: vec![
                CanopyPiece {
                    kind: PieceKind::Horizontal,
                    center: [0.0, 4.4, 0.0],
                    half: [0.6, 0.075, 0.6],
                },
                CanopyPiece {
                    kind: PieceKind::Vertical,
                    center: [1.2, 4.8, 0.0],
                    half: [0.075, 0.75, 0.6],
                },
            ],
            supports: Vec::new(),
            trunk_top: 5.0,
        }
    }

    #[test]
    fn debris_burst_is_deterministic_bounded_and_inside_the_canopy() {
        let layout = sample_layout();
        let origin = Vec3::new(10.0, 2.0, -3.0);
        let cause = DebrisCause::Shockwave {
            origin: [10.0, -3.0],
        };
        let burst = plan_debris(&layout, origin, 42, cause);
        assert!(burst.len() >= 24 && burst.len() <= 140);
        assert_eq!(burst, plan_debris(&layout, origin, 42, cause));
        for cube in &burst {
            assert!(cube.size > 0.15 && cube.size < 0.33);
            assert!(cube.lifetime >= 0.9 && cube.lifetime <= 1.8);
            let dy = cube.position.y - origin.y;
            assert!(dy > 3.5 && dy < 6.0, "inside canopy height: {dy}");
            assert!(cube.position.x - origin.x >= -0.7);
            assert!(cube.velocity.length() > 1.0);
            assert!(cube.spin_axis.length().is_finite());
        }
        let chop = plan_debris(
            &layout,
            origin,
            42,
            DebrisCause::Chop { direction: Vec3::X },
        );
        assert_ne!(burst, chop);
    }

    fn test_canopy_materials() -> CanopyMaterials {
        CanopyMaterials {
            outline: Handle::default(),
            outline_winter: Handle::default(),
            winter_depth: Handle::default(),
            winter_leaf: Handle::default(),
            floor_snow: Handle::default(),
            contour: Handle::default(),
            edges: Handle::default(),
            lit: std::collections::HashMap::new(),
            shadow: std::collections::HashMap::new(),
            faded_outline: Handle::default(),
            faded_edges: Handle::default(),
            faded_lit: std::collections::HashMap::new(),
            faded_shadow: std::collections::HashMap::new(),
        }
    }

    fn tree_app(request: TreeRequest) -> App {
        let mut app = App::new();
        app.add_systems(Update, process_tree_requests);
        app.init_resource::<TreeCollisions>();
        app.init_resource::<LudifexObstacles>();
        app.insert_resource(TreeRequests {
            queue: vec![request],
        });
        app.insert_resource(TreeLiveAssets {
            cube_mesh: Handle::default(),
            bark: Handle::default(),
        });
        app.insert_resource(CanopySeason::Summer);
        app.insert_resource(test_canopy_materials());
        let layout = sample_layout();
        let child = app.world_mut().spawn(()).id();
        let root = app
            .world_mut()
            .spawn((
                TreeCanopyRoot { index: 0 },
                Transform::from_xyz(1.0, 0.0, 0.0),
                CanopyVisual {
                    layout,
                    lit_mesh: Handle::default(),
                    shadow_mesh: Handle::default(),
                    lit_floor_mesh: Handle::default(),
                    shadow_floor_mesh: Handle::default(),
                    outline_child: child,
                    outline_floor_child: child,
                    winter_leaf_child: child,
                    winter_floor_child: child,
                    winter_leaf_depth_child: child,
                    winter_floor_depth_child: child,
                    contour_child: child,
                    contour_floor_child: child,
                    shadow_child: child,
                    lit_child: child,
                    lit_floor_child: child,
                    shadow_floor_child: child,
                    edges_child: child,
                },
            ))
            .id();
        app.world_mut().entity_mut(root).add_children(&[child]);
        app.world_mut().spawn((
            TreeTrunkRoot { index: 0 },
            Transform::from_xyz(1.0, 0.0, 0.0).with_scale(Vec3::new(0.4, 5.0, 0.4)),
        ));
        app.world_mut()
            .resource_mut::<TreeCollisions>()
            .entries
            .insert(
                0,
                TreeCollisionEntry {
                    trunk: CollisionBox {
                        center: [1.0, 0.0],
                        half: [0.2, 0.2],
                        rotation: 0.0,
                        bottom: 0.0,
                        top: 5.0,
                    },
                    boxes: Vec::new(),
                    platforms: vec![CanopyPlatform {
                        center: [1.0, 0.0],
                        half: [0.6, 0.6],
                        top: 4.0,
                        thickness: 0.15,
                    }],
                    alive: true,
                },
            );
        app
    }

    #[test]
    fn shockwave_fells_a_tree_and_bursts_cube_debris() {
        let mut app = tree_app(TreeRequest::Shockwave {
            origin: [0.0, 0.0],
            radius: 5.0,
        });
        app.update();
        assert!(!app.world().resource::<TreeCollisions>().entries[&0].alive);
        assert!(
            app.world()
                .resource::<LudifexObstacles>()
                .static_boxes
                .is_empty()
        );
        assert!(
            app.world()
                .resource::<LudifexObstacles>()
                .canopy_platforms
                .is_empty()
        );
        let cubes = app
            .world_mut()
            .query::<&DissolvingCube>()
            .iter(app.world())
            .count();
        assert!(cubes >= 24, "debris cubes spawned: {cubes}");
        let flying = app
            .world_mut()
            .query::<&FlyingTrunk>()
            .iter(app.world())
            .count();
        assert_eq!(flying, 1, "shockwave launches the trunk on a parabola");
        let logs = app
            .world_mut()
            .query::<&GroundedLog>()
            .iter(app.world())
            .count();
        assert_eq!(logs, 0);
    }

    #[test]
    fn chop_fells_the_nearest_tree_and_drops_wood_logs() {
        let mut app = tree_app(TreeRequest::Chop {
            origin: [0.0, 0.0],
            direction: [1.0, 0.0],
            range: 4.0,
        });
        app.update();
        assert!(!app.world().resource::<TreeCollisions>().entries[&0].alive);
        assert!(
            app.world()
                .resource::<LudifexObstacles>()
                .static_boxes
                .is_empty()
        );
        let flying = app
            .world_mut()
            .query::<&FlyingTrunk>()
            .iter(app.world())
            .count();
        assert_eq!(flying, 0, "chopping does not launch the trunk");
        let logs = app
            .world_mut()
            .query::<&GroundedLog>()
            .iter(app.world())
            .count();
        assert_eq!(logs, 2, "chopping leaves timber logs on the ground");
    }

    #[test]
    fn collision_rebuild_drops_only_felled_trees() {
        let box_a = CollisionBox {
            center: [1.0, 2.0],
            half: [0.2, 0.2],
            rotation: 0.0,
            bottom: 0.0,
            top: 3.0,
        };
        let box_b = CollisionBox {
            center: [5.0, 2.0],
            half: [0.2, 0.2],
            rotation: 0.0,
            bottom: 0.0,
            top: 3.0,
        };
        let platform = CanopyPlatform {
            center: [1.0, 2.0],
            half: [0.9, 0.9],
            top: 4.0,
            thickness: 0.15,
        };
        let cover = CollisionBox {
            center: [1.0, 2.0],
            half: [0.5, 0.5],
            rotation: 0.0,
            bottom: 3.0,
            top: 3.6,
        };
        let live_cover = CollisionBox {
            center: [5.0, 2.0],
            half: [0.4, 0.4],
            rotation: 0.0,
            bottom: 3.0,
            top: 3.5,
        };
        let collisions = TreeCollisions {
            entries: BTreeMap::from([
                (
                    0,
                    TreeCollisionEntry {
                        trunk: box_a,
                        boxes: vec![cover],
                        platforms: vec![platform],
                        alive: false,
                    },
                ),
                (
                    1,
                    TreeCollisionEntry {
                        trunk: box_b,
                        boxes: vec![live_cover],
                        platforms: Vec::new(),
                        alive: true,
                    },
                ),
            ]),
        };
        let mut obstacles = LudifexObstacles::default();
        obstacles.static_boxes.push(box_a);
        obstacles.canopy_platforms.push(platform);
        collisions.apply(&mut obstacles);
        assert_eq!(obstacles.static_boxes, vec![box_b, live_cover]);
        assert!(obstacles.canopy_platforms.is_empty());
    }
}
