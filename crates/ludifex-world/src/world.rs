//! The world: the operator forest, the material inventory, the recipe table
//! and the offers that references resolve against.

use std::collections::{BTreeMap, BTreeSet};

use ludifex_kernel::Mesh;
use ludifex_op::{Instance, NodeId, Op, OpError};
use thiserror::Error;

use crate::chunk::{
    ChunkDelta, ChunkId, ChunkState, ColliderSink, Placement, ReferenceStrength, Resolution,
};
use crate::command::Command;
use crate::conduit::{Affordance, Offer, Reference, TargetId};
use crate::envelope::{ClientId, Envelope};
use crate::root::{BlueprintId, MaterialId, Recipe, SpawnRefusal};
use crate::tree::{Anchor, Forest, Transform, Tree, TreeId, TreeKind, TreeMode};

/// Why a command was refused.
#[derive(Debug, Error, PartialEq)]
pub enum WorldError {
    #[error("tree {0:?} does not exist")]
    UnknownTree(TreeId),
    #[error("tree {0:?} is not an item tree")]
    NotAnItemTree(TreeId),
    #[error("tree {0:?} is not an author-mode tree")]
    NotAuthorMode(TreeId),
    #[error("target {0:?} has no offer")]
    UnknownTarget(TargetId),
    #[error("target {target:?} does not offer {affordance:?}")]
    AffordanceMissing {
        target: TargetId,
        affordance: Affordance,
    },
    #[error("target {0:?} names no node")]
    TargetHasNoNode(TargetId),
    #[error("target {target:?} has no anchor named {anchor:?}")]
    UnknownAnchor { target: TargetId, anchor: String },
    #[error("node {0:?} is not an instance")]
    NotAnInstance(ludifex_op::NodeId),
    #[error(transparent)]
    Op(#[from] OpError),
    #[error(transparent)]
    Refused(#[from] SpawnRefusal),
}

/// Why an instance was dropped by a publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Degradation {
    /// The instance's anchor no longer exists on the republished tree.
    AnchorRemoved {
        tree: TreeId,
        node: ludifex_op::NodeId,
        anchor: String,
    },
}

/// What a publish did to the instances that reference the tree: kept by anchor
/// name and dropped with a degradation record.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PublishReport {
    pub kept: Vec<ludifex_op::NodeId>,
    pub dropped: Vec<Degradation>,
}

/// The world: one forest, one material inventory, the recipe table and the
/// offers. Fields stay private; snapshots are `&World` and `apply` is the only
/// way to change a tree's DAG.
#[derive(Debug)]
pub struct World {
    forest: Forest,
    offers: BTreeMap<TargetId, Offer>,
    recipes: BTreeMap<BlueprintId, Recipe>,
    materials: BTreeMap<MaterialId, f64>,
    world_tree: TreeId,
    next_tree: u64,
    chunks: BTreeMap<ChunkId, ChunkState>,
    dirty: BTreeSet<ChunkId>,
    placements: BTreeMap<(TreeId, NodeId), Placement>,
    journal: Vec<Envelope>,
}

impl World {
    /// A world with its one runtime world tree and nothing else.
    pub fn new() -> Self {
        let world_tree = TreeId(0);
        let mut forest = Forest::new();
        forest.insert(world_tree, Tree::new(TreeKind::World, TreeMode::Runtime));
        Self {
            forest,
            offers: BTreeMap::new(),
            recipes: BTreeMap::new(),
            materials: BTreeMap::new(),
            world_tree,
            next_tree: 1,
            chunks: BTreeMap::new(),
            dirty: BTreeSet::new(),
            placements: BTreeMap::new(),
            journal: Vec::new(),
        }
    }

    pub fn world_tree(&self) -> TreeId {
        self.world_tree
    }

    /// Adds an empty tree. Used by setup and authoring; node mutations still go
    /// through `apply`.
    pub fn create_tree(&mut self, kind: TreeKind, mode: TreeMode) -> TreeId {
        let id = TreeId(self.next_tree);
        self.next_tree += 1;
        self.forest.insert(id, Tree::new(kind, mode));
        id
    }

    pub fn forest(&self) -> &Forest {
        &self.forest
    }

    pub fn tree(&self, id: TreeId) -> Option<&Tree> {
        self.forest.get(id)
    }

    pub(crate) fn tree_mut(&mut self, id: TreeId) -> Option<&mut Tree> {
        self.forest.trees.get_mut(&id)
    }

    /// Adds materials to the inventory.
    pub fn stock(&mut self, material: MaterialId, amount: f64) {
        *self.materials.entry(material).or_insert(0.0) += amount;
    }

    pub fn material(&self, material: MaterialId) -> f64 {
        self.materials.get(&material).copied().unwrap_or(0.0)
    }

    pub(crate) fn spend(&mut self, material: MaterialId, amount: f64) {
        let left = self.material(material) - amount;
        self.materials.insert(material, left);
    }

    pub fn define_recipe(&mut self, blueprint: BlueprintId, recipe: Recipe) {
        self.recipes.insert(blueprint, recipe);
    }

    pub(crate) fn recipe(&self, blueprint: BlueprintId) -> Option<Recipe> {
        self.recipes.get(&blueprint).copied()
    }

    /// Registers what a target grants, replacing any previous offer for it.
    pub fn offer(&mut self, offer: Offer) {
        self.offers.insert(offer.target, offer);
    }

    pub fn offer_at(&self, target: TargetId) -> Option<&Offer> {
        self.offers.get(&target)
    }

    /// The chunk state of a chunk, if anything ever touched it.
    pub fn chunk_state(&self, chunk: ChunkId) -> Option<&ChunkState> {
        self.chunks.get(&chunk)
    }

    /// Every command applied so far, in order. Folding a chunk never touches it.
    pub fn journal(&self) -> &[Envelope] {
        &self.journal
    }

    /// The reference record of a placed instance.
    pub fn placement(&self, tree: TreeId, node: NodeId) -> Option<&Placement> {
        self.placements.get(&(tree, node))
    }

    /// Records one delta in a chunk's list and marks the chunk dirty; the list
    /// folds into the chunk's checkpoint at `FOLD_AFTER`.
    pub(crate) fn record(&mut self, chunk: ChunkId, delta: ChunkDelta) {
        self.chunks.entry(chunk).or_default().record(delta);
        self.dirty.insert(chunk);
    }

    pub(crate) fn remember_placement(&mut self, tree: TreeId, node: NodeId, placement: Placement) {
        self.placements.insert((tree, node), placement);
    }

    pub(crate) fn forget_placement(&mut self, tree: TreeId, node: NodeId) -> Option<Placement> {
        self.placements.remove(&(tree, node))
    }

    pub(crate) fn journal_push(&mut self, command: Command) {
        self.journal.push(Envelope {
            issuer: ClientId::LOCAL,
            command,
        });
    }

    /// Rebuilds colliders for the chunks whose delta list changed since the
    /// last call. Each dirty chunk asks `mesh_of` for its mesh once; clean
    /// chunks never reach the sink.
    pub fn rebuild_dirty(
        &mut self,
        sink: &mut impl ColliderSink,
        mut mesh_of: impl FnMut(ChunkId) -> Mesh,
    ) -> Vec<ChunkId> {
        let dirty: Vec<ChunkId> = std::mem::take(&mut self.dirty).into_iter().collect();
        for &chunk in &dirty {
            let mesh = mesh_of(chunk);
            sink.rebuild(chunk, &mesh);
        }
        dirty
    }

    /// Resolves every placement that references `target` after the target's
    /// anchor moved to `anchor_position`. A weak reference resamples its
    /// transform (anchor position plus the local offset) without touching the
    /// DAG or the chunk; a strong reference rewrites the instance node (its
    /// hash and its ancestors' hashes change) and records a chunk delta.
    pub fn resolve_reference(
        &mut self,
        target: TargetId,
        anchor_position: [f64; 3],
    ) -> Result<Vec<(TreeId, NodeId, Resolution)>, WorldError> {
        let affected: Vec<(TreeId, NodeId)> = self
            .placements
            .iter()
            .filter(|(_, placement)| placement.target == target)
            .map(|(key, _)| *key)
            .collect();
        let mut resolutions = Vec::new();
        for (tree, node) in affected {
            let Some(placement) = self.placements.get(&(tree, node)).cloned() else {
                continue;
            };
            let translation = [
                anchor_position[0] + placement.local.translation[0],
                anchor_position[1] + placement.local.translation[1],
                anchor_position[2] + placement.local.translation[2],
            ];
            let current = Transform {
                translation,
                rotation: placement.local.rotation,
            };
            match placement.strength {
                ReferenceStrength::Weak => {
                    if let Some(entry) = self.placements.get_mut(&(tree, node)) {
                        entry.current = current;
                    }
                    resolutions.push((tree, node, Resolution::Resampled));
                }
                ReferenceStrength::Strong => {
                    {
                        let tree_ref = self.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
                        let Some(existing) = tree_ref.dag.node(node) else {
                            return Err(WorldError::Op(OpError::MissingNode(node)));
                        };
                        let Op::Instance(instance) = existing.op() else {
                            return Err(WorldError::NotAnInstance(node));
                        };
                        let rewritten = Instance {
                            blueprint: instance.blueprint,
                            anchor: instance.anchor.clone(),
                            translation,
                            rotation: current.rotation,
                        };
                        tree_ref.dag.edit(node, Op::Instance(rewritten))?;
                    }
                    if let Some(entry) = self.placements.get_mut(&(tree, node)) {
                        entry.current = current;
                    }
                    self.record(placement.chunk, ChunkDelta { tree, node });
                    resolutions.push((tree, node, Resolution::Invalidated));
                }
            }
        }
        Ok(resolutions)
    }

    /// Replaces an item tree's anchors with a published set: the tree becomes
    /// (or stays) `Import`-origin; every instance referencing this blueprint is
    /// kept when its anchor name survived and dropped (with a degradation
    /// record) when it disappeared.
    pub(crate) fn publish(
        &mut self,
        tree: TreeId,
        anchors: Vec<Anchor>,
    ) -> Result<PublishReport, WorldError> {
        let (kind, mode) = {
            let entry = self.tree(tree).ok_or(WorldError::UnknownTree(tree))?;
            (entry.kind(), entry.mode())
        };
        if kind != TreeKind::Item {
            return Err(WorldError::NotAnItemTree(tree));
        }
        if mode != TreeMode::Author {
            return Err(WorldError::NotAuthorMode(tree));
        }
        let mut referenced: Vec<(TreeId, NodeId, String)> = Vec::new();
        for (tree_id, entry) in self.forest.iter() {
            for (node_id, node) in entry.dag().nodes() {
                if let Op::Instance(instance) = node.op()
                    && instance.blueprint == tree.0
                {
                    referenced.push((*tree_id, node_id, instance.anchor.clone()));
                }
            }
        }
        let known: BTreeSet<String> = anchors.iter().map(|a| a.name.clone()).collect();
        {
            let entry = self.tree_mut(tree).ok_or(WorldError::UnknownTree(tree))?;
            entry.anchors = anchors.into_iter().map(|a| (a.name.clone(), a)).collect();
            entry.origin = Some(crate::root::RootOrigin::Import);
        }
        let mut report = PublishReport::default();
        let mut removals: Vec<(TreeId, NodeId)> = Vec::new();
        for (tree_id, node_id, anchor) in referenced {
            if known.contains(&anchor) {
                report.kept.push(node_id);
            } else {
                report.dropped.push(Degradation::AnchorRemoved {
                    tree: tree_id,
                    node: node_id,
                    anchor,
                });
                removals.push((tree_id, node_id));
            }
        }
        for (tree_id, node_id) in removals {
            let placement = self.placements.remove(&(tree_id, node_id));
            {
                let entry = self
                    .tree_mut(tree_id)
                    .ok_or(WorldError::UnknownTree(tree_id))?;
                entry.dag.remove(node_id)?;
            }
            if let Some(placement) = placement {
                self.record(
                    placement.chunk,
                    ChunkDelta {
                        tree: tree_id,
                        node: node_id,
                    },
                );
            }
        }
        Ok(report)
    }

    /// Refuses a reference whose target does not offer its affordance, before
    /// any evaluation happens.
    pub fn check_reference(&self, reference: &Reference) -> Result<(), WorldError> {
        let offer = self
            .offers
            .get(&reference.target)
            .ok_or(WorldError::UnknownTarget(reference.target))?;
        if !offer.affords.contains(reference.affordance) {
            return Err(WorldError::AffordanceMissing {
                target: reference.target,
                affordance: reference.affordance,
            });
        }
        Ok(())
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}
