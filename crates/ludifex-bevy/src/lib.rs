//! Bevy plugin: components, async evaluation, mesh and collider swap.
//!
//! `LudifexPlugin` owns a [`LudifexWorld`] resource. An [`LudifexEdit`] message
//! applies its command through the world's command bus, evaluates the named
//! node on `AsyncComputeTaskPool` and, when the task finishes, swaps `Mesh3d` +
//! `MeshMaterial3d` on the matching [`LudifexNode`] entity, then rebuilds the
//! trimesh collider of every chunk the edit dirtied. A decoration node spawns a
//! child entity on its anchor transform and carries no collider.

use std::sync::{Arc, Mutex};

use avian3d::prelude::Collider;
use bevy::asset::RenderAssetUsages;
use bevy::log::warn;
use bevy::mesh::{Indices, Mesh as BevyMesh, Mesh3d, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, TaskPool, block_on};
use ludifex_eval::{EvalOutput, Evaluator};
use ludifex_kernel::{GeometryBackend, Mesh as KernelMesh};
use ludifex_op::{NodeId, Op};
use ludifex_world::{ChunkId, ColliderSink, Command, TreeId, World, apply};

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

/// One edit: apply `command` to the world, then evaluate `node` of `tree`.
#[derive(Message, Debug, Clone)]
pub struct LudifexEdit {
    pub command: Command,
    pub tree: TreeId,
    pub node: NodeId,
}

#[derive(Resource)]
struct SharedEvaluator<B: GeometryBackend + Send + Sync + 'static> {
    evaluator: Arc<Mutex<Evaluator<B>>>,
    tolerance: f64,
}

#[derive(Component)]
struct PendingEvaluation {
    task: Option<Task<Result<KernelMesh, String>>>,
}

/// The Bevy plugin over a geometry backend.
pub struct LudifexPlugin<B: GeometryBackend + Clone + Send + Sync + 'static> {
    backend: B,
    tolerance: f64,
}

impl<B: GeometryBackend + Clone + Send + Sync + 'static> LudifexPlugin<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            tolerance: 0.01,
        }
    }

    pub fn with_tolerance(mut self, tolerance: f64) -> Self {
        self.tolerance = tolerance;
        self
    }
}

impl<B: GeometryBackend + Clone + Send + Sync + 'static> Plugin for LudifexPlugin<B> {
    fn build(&self, app: &mut App) {
        ludifex_ext::configure_kernel_schedule(app);
        app.add_message::<LudifexEdit>()
            .init_resource::<LudifexWorld>()
            .init_resource::<Assets<BevyMesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(SharedEvaluator {
                evaluator: Arc::new(Mutex::new(Evaluator::new(self.backend.clone(), 256))),
                tolerance: self.tolerance,
            })
            .add_systems(Update, (apply_edits::<B>, poll_evaluations).chain());
    }
}

fn apply_edits<B: GeometryBackend + Send + Sync + 'static>(
    mut edits: MessageReader<LudifexEdit>,
    mut world: ResMut<LudifexWorld>,
    shared: Res<SharedEvaluator<B>>,
    nodes: Query<(Entity, &LudifexNode)>,
    mut commands: Commands,
) {
    for edit in edits.read() {
        if let Err(error) = apply(&mut world.0, edit.command.clone()) {
            warn!(%error, "ludifex edit refused");
            continue;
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
        let evaluator = Arc::clone(&shared.evaluator);
        let tolerance = shared.tolerance;
        let root = edit.node;
        let task = AsyncComputeTaskPool::get_or_init(TaskPool::default).spawn(async move {
            let mut evaluator = evaluator.lock().expect("evaluator lock");
            let output = evaluator.eval(&dag, root).map_err(|e| e.to_string())?;
            match output {
                EvalOutput::Shape(shape) => evaluator
                    .backend()
                    .tessellate(&shape, tolerance)
                    .map_err(|e| e.to_string()),
                EvalOutput::Profile(_) => Err("a section profile has no mesh".to_string()),
                EvalOutput::Decor(_) => Err("a decoration has no mesh".to_string()),
                EvalOutput::Instance(_) => Err("an instance has no mesh".to_string()),
            }
        });
        let entity = existing.unwrap_or_else(|| {
            commands
                .spawn(LudifexNode {
                    tree: edit.tree,
                    node: edit.node,
                })
                .id()
        });
        commands
            .entity(entity)
            .insert(PendingEvaluation { task: Some(task) });
    }
}

fn poll_evaluations(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut PendingEvaluation)>,
    mut meshes: ResMut<Assets<BevyMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut world: ResMut<LudifexWorld>,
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
        let result = block_on(task);
        commands.entity(entity).remove::<PendingEvaluation>();
        match result {
            Ok(mesh) => {
                let handle = meshes.add(to_bevy_mesh(&mesh));
                let material = materials.add(StandardMaterial::default());
                commands
                    .entity(entity)
                    .insert((Mesh3d(handle), MeshMaterial3d(material)));
                let mut rebuilt = RebuiltChunks::default();
                let mesh_for_chunks = mesh.clone();
                world
                    .0
                    .rebuild_dirty(&mut rebuilt, |_| mesh_for_chunks.clone());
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
