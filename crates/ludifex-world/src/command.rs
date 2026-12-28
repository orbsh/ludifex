//! The command bus: the only mutation path into the forest. A snapshot is
//! `&World`; `apply` (and the two placement helpers that call it) are the only
//! entries that append, edit or remove nodes.

use ludifex_op::{BoolOp, Decor, Instance, NodeId, Op, OpError, Primitive};

use crate::conduit::{Affordance, Reference, TargetId};
use crate::root::{RootOrigin, spawn_root};
use crate::tree::{Transform, TreeId, TreeKind};
use crate::world::{World, WorldError};

/// A cut volume: an axis-aligned box in the target's local frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub size: [f64; 3],
}

/// The decoration kinds a Decorate command can attach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq)]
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
}

/// What an applied command produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandOutcome {
    Root(NodeId),
    Edited(NodeId),
    Cut(NodeId),
    Attached(NodeId),
    Detached(NodeId),
    Decorated(NodeId),
}

/// Applies a command. Every check that can refuse a reference runs before the
/// DAG is touched.
pub fn apply(world: &mut World, cmd: Command) -> Result<CommandOutcome, WorldError> {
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
            let offer = world
                .offer_at(target)
                .ok_or(WorldError::UnknownTarget(target))?;
            let (parent, _) = offer
                .kind
                .named_node()
                .ok_or(WorldError::TargetHasNoNode(target))?;
            let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
            let cutter = tree
                .dag
                .append(Op::Primitive(Primitive::Box { size: region.size }))?;
            let cut = tree.dag.append(Op::Boolean {
                op: BoolOp::Cut,
                a: parent,
                b: cutter,
            })?;
            Ok(CommandOutcome::Cut(cut))
        }
        Command::Attach {
            tree,
            item,
            target,
            anchor,
            transform,
        } => {
            world.check_reference(&Reference {
                target,
                affordance: Affordance::Attachable,
            })?;
            let item_tree = world.tree(item).ok_or(WorldError::UnknownTree(item))?;
            if item_tree.kind() != TreeKind::Item {
                return Err(WorldError::NotAnItemTree(item));
            }
            let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
            let node = tree.dag.append(Op::Instance(Instance {
                blueprint: item.0,
                anchor,
                translation: transform.translation,
                rotation: transform.rotation,
            }))?;
            Ok(CommandOutcome::Attached(node))
        }
        Command::Detach { tree, node } => {
            let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
            match tree.dag.node(node) {
                None => return Err(WorldError::Op(OpError::MissingNode(node))),
                Some(existing) if !existing.op().is_instance() => {
                    return Err(WorldError::NotAnInstance(node));
                }
                Some(_) => {}
            }
            tree.dag.remove(node)?;
            Ok(CommandOutcome::Detached(node))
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
            let tree = world.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
            let node = tree.dag.append(Op::Decor(kind.into()))?;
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
