//! The command bus: the only mutation path into the forest. A snapshot is
//! `&World`; `apply` (and the two placement helpers that call it) are the only
//! entries that append, edit or remove nodes.

use ludifex_op::{BoolOp, Decor, Instance, NodeId, Op, OpError, Primitive};

use crate::chunk::{ChunkDelta, Placement, ReferenceStrength};
use crate::conduit::{Affordance, Reference, TargetId};
use crate::heightmap::SculptMode;
use crate::reaction::Verdict;
use crate::root::{RootOrigin, spawn_root};
use crate::scope::{ModuleName, Scope, ScopeId, Tags};
use crate::tree::{Anchor, Transform, TreeId, TreeKind};
use crate::world::{PublishReport, World, WorldError};

/// A cut volume: an axis-aligned box in the target's local frame.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Region {
    pub size: [f64; 3],
}

/// The decoration kinds a Decorate command can attach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DecorationKind {
    Material,
    Foliage,
    Light,
}

impl From<DecorationKind> for Decor {
    fn from(kind: DecorationKind) -> Self {
        match kind {
            DecorationKind::Material => Decor::Material,
            DecorationKind::Foliage => Decor::Foliage,
            DecorationKind::Light => Decor::Light,
        }
    }
}

/// One command on the bus. `Attach` carries the item tree id so the placement
/// edge (phase 5.4) can ride the same path.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    SpawnRoot {
        tree: TreeId,
        origin: RootOrigin,
        op: Op,
    },
    EditNode {
        tree: TreeId,
        node: NodeId,
        op: Op,
    },
    CutRegion {
        tree: TreeId,
        target: TargetId,
        region: Region,
    },
    Attach {
        tree: TreeId,
        item: TreeId,
        target: TargetId,
        anchor: String,
        transform: Transform,
        strength: ReferenceStrength,
    },
    Detach {
        tree: TreeId,
        node: NodeId,
    },
    Decorate {
        tree: TreeId,
        target: TargetId,
        anchor: String,
        kind: DecorationKind,
    },
    PublishAnchors {
        tree: TreeId,
        anchors: Vec<Anchor>,
    },
    AddScope {
        scope: Scope,
    },
    MoveScope {
        scope: ScopeId,
        offset: [f64; 3],
    },
    RemoveScope {
        scope: ScopeId,
    },
    /// A stand-in for module commands until gameplay modules land: checked by
    /// the authority check at `at`, mutates nothing.
    Act {
        at: [f64; 3],
        tags: Tags,
        module: ModuleName,
    },
    /// Digs or places one voxel in an already loaded terrain chunk.
    SetVoxel {
        chunk: crate::chunk::ChunkId,
        at: [i32; 3],
        solid: bool,
    },
    /// Sculpts the heightfield terrain with a brush.
    SculptTerrain {
        center: [f64; 2],
        radius: f64,
        strength: f32,
        mode: SculptMode,
    },
}

/// What an applied command produced.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandOutcome {
    Root(NodeId),
    Edited(NodeId),
    Cut(NodeId),
    Attached(NodeId),
    Detached(NodeId),
    Decorated(NodeId),
    Published(PublishReport),
    ScopeAdded(ScopeId),
    ScopeMoved(ScopeId),
    ScopeRemoved(ScopeId),
    Acted(Verdict),
    VoxelSet(crate::chunk::ChunkId),
    TerrainSculpted(Vec<crate::chunk::ChunkId>),
}

/// Applies a command as the local issuer and records it in the journal. Every
/// check that can refuse a reference runs before the DAG is touched.
pub fn apply(world: &mut World, cmd: Command) -> Result<CommandOutcome, WorldError> {
    crate::authority::apply_from(world, crate::envelope::ClientId::LOCAL, cmd)
}

/// Applies a command on behalf of an issuer, recording the issuer with the
/// journal row. The caller has already run the write-domain check.
pub(crate) fn apply_as(
    world: &mut World,
    issuer: crate::envelope::ClientId,
    cmd: Command,
) -> Result<CommandOutcome, WorldError> {
    let recorded = cmd.clone();
    let outcome = run(world, cmd)?;
    world.journal_push(issuer, recorded);
    Ok(outcome)
}

fn run(world: &mut World, cmd: Command) -> Result<CommandOutcome, WorldError> {
    match cmd {
        Command::SpawnRoot { tree, origin, op } => {
            let node = spawn_root(world, tree, origin, op)?;
            Ok(CommandOutcome::Root(node))
        }
        Command::EditNode { tree, node, op } => {
            let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
            tree.dag.edit(node, op)?;
            Ok(CommandOutcome::Edited(node))
        }
        Command::CutRegion {
            tree,
            target,
            region,
        } => {
            world.check_reference(&Reference {
                target,
                affordance: Affordance::Cuttable,
            })?;
            let (parent, chunk) = {
                let offer = world
                    .offer_at(target)
                    .ok_or(WorldError::UnknownTarget(target))?;
                let (parent, _) = offer
                    .kind
                    .named_node()
                    .ok_or(WorldError::TargetHasNoNode(target))?;
                (parent, offer.chunk)
            };
            let cut = {
                let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
                let cutter = tree
                    .dag
                    .append(Op::Primitive(Primitive::Box { size: region.size }))?;
                tree.dag.append(Op::Boolean {
                    op: BoolOp::Cut,
                    a: parent,
                    b: cutter,
                })?
            };
            world.record(chunk, ChunkDelta { tree, node: cut });
            Ok(CommandOutcome::Cut(cut))
        }
        Command::Attach {
            tree,
            item,
            target,
            anchor,
            transform,
            strength,
        } => {
            world.check_reference(&Reference {
                target,
                affordance: Affordance::Attachable,
            })?;
            let item_tree = world.tree(item).ok_or(WorldError::UnknownTree(item))?;
            if item_tree.kind() != TreeKind::Item {
                return Err(WorldError::NotAnItemTree(item));
            }
            let chunk = world
                .offer_at(target)
                .ok_or(WorldError::UnknownTarget(target))?
                .chunk;
            let node = {
                let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
                tree.dag.append(Op::Instance(Instance {
                    blueprint: item.0,
                    anchor: anchor.clone(),
                    translation: transform.translation,
                    rotation: transform.rotation,
                }))?
            };
            world.remember_placement(
                tree,
                node,
                Placement {
                    target,
                    anchor,
                    local: transform,
                    current: transform,
                    strength,
                    chunk,
                },
            );
            world.record(chunk, ChunkDelta { tree, node });
            Ok(CommandOutcome::Attached(node))
        }
        Command::Detach { tree, node } => {
            {
                let tree_ref = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
                match tree_ref.dag.node(node) {
                    None => return Err(WorldError::Op(OpError::MissingNode(node))),
                    Some(existing) if !existing.op().is_instance() => {
                        return Err(WorldError::NotAnInstance(node));
                    }
                    Some(_) => {}
                }
                tree_ref.dag.remove(node)?;
            }
            if let Some(placement) = world.forget_placement(tree, node) {
                world.record(placement.chunk, ChunkDelta { tree, node });
            }
            Ok(CommandOutcome::Detached(node))
        }
        Command::PublishAnchors { tree, anchors } => {
            let report = world.publish(tree, anchors)?;
            Ok(CommandOutcome::Published(report))
        }
        Command::AddScope { scope } => {
            let id = world.add_scope(scope);
            Ok(CommandOutcome::ScopeAdded(id))
        }
        Command::MoveScope { scope, offset } => {
            world.move_scope(scope, offset)?;
            Ok(CommandOutcome::ScopeMoved(scope))
        }
        Command::RemoveScope { scope } => {
            world.remove_scope(scope)?;
            Ok(CommandOutcome::ScopeRemoved(scope))
        }
        Command::Act { at, tags, module } => {
            let verdict = world.authorize_action(at, &tags, &module)?;
            Ok(CommandOutcome::Acted(verdict))
        }
        Command::SetVoxel { chunk, at, solid } => {
            let mut voxels = world
                .chunk_voxels(chunk)
                .ok_or(WorldError::UnknownVoxelChunk(chunk))?
                .clone();
            let (x, y, z) = (at[0], at[1], at[2]);
            if x < 0 || y < 0 || z < 0 {
                return Err(WorldError::VoxelOutOfBounds { chunk, at });
            }
            let (x, y, z) = (x as usize, y as usize, z as usize);
            if x >= voxels.dims[0] || y >= voxels.dims[1] || z >= voxels.dims[2] {
                return Err(WorldError::VoxelOutOfBounds { chunk, at });
            }
            voxels.set(x, y, z, solid);
            world.set_chunk_voxels(chunk, voxels);
            Ok(CommandOutcome::VoxelSet(chunk))
        }
        Command::SculptTerrain {
            center,
            radius,
            strength,
            mode,
        } => {
            let chunks = world.sculpt_terrain(
                [center[0] as f32, center[1] as f32],
                radius as f32,
                strength,
                mode,
            )?;
            Ok(CommandOutcome::TerrainSculpted(chunks))
        }
        Command::Decorate {
            tree,
            target,
            anchor,
            kind,
        } => {
            world.check_reference(&Reference {
                target,
                affordance: Affordance::Attachable,
            })?;
            let chunk = {
                let offer = world
                    .offer_at(target)
                    .ok_or(WorldError::UnknownTarget(target))?;
                let names_anchor = offer
                    .kind
                    .named_node()
                    .is_some_and(|(_, name)| name == anchor);
                if !names_anchor {
                    return Err(WorldError::UnknownAnchor { target, anchor });
                }
                offer.chunk
            };
            let node = {
                let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
                tree.dag.append(Op::Decor(kind.into()))?
            };
            world.record(chunk, ChunkDelta { tree, node });
            Ok(CommandOutcome::Decorated(node))
        }
    }
}

/// Places one instance of an item tree on a target anchor: appends one instance
/// node to the world tree.
pub fn place_item(
    world: &mut World,
    item: TreeId,
    at: TargetId,
    anchor: String,
    transform: Transform,
) -> Result<NodeId, WorldError> {
    let tree = world.world_tree();
    match apply(
        world,
        Command::Attach {
            tree,
            item,
            target: at,
            anchor,
            transform,
            strength: ReferenceStrength::Strong,
        },
    )? {
        CommandOutcome::Attached(node) => Ok(node),
        other => unreachable!("Attach yields Attached, got {other:?}"),
    }
}

/// Removes an instance node from a tree; the item tree stays intact.
pub fn detach(world: &mut World, tree: TreeId, node: NodeId) -> Result<(), WorldError> {
    apply(world, Command::Detach { tree, node }).map(|_| ())
}
