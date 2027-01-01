//! The world: the operator forest, the material inventory, the recipe table
//! and the offers that references resolve against.

use std::collections::{BTreeMap, BTreeSet};

use ludifex_kernel::Mesh;
use ludifex_op::{Instance, NodeId, Op, OpError};
use thiserror::Error;

use crate::authority::{WriteDomain, WriteDomainId};
use crate::chunk::{
    ChunkDelta, ChunkId, ChunkState, ColliderSink, Placement, ReferenceStrength, Resolution,
};
use crate::command::Command;
use crate::conduit::{Affordance, Offer, Reference, TargetId};
use crate::envelope::{ClientId, Envelope};
use crate::heightmap::{HeightMap, SculptMode};
use crate::reaction::{Modifier, Reaction, ReactionTable, Verdict};
use crate::root::{BlueprintId, MaterialId, Recipe, SpawnRefusal};
use crate::scope::{ModuleName, Scope, ScopeId, Tag, Tags};
use crate::tree::{Anchor, Forest, Transform, Tree, TreeId, TreeKind, TreeMode};
use crate::voxel::VoxelChunk;

/// Why a command was refused.
#[derive(Debug, Error, PartialEq)]
pub enum WorldError {
    #[error("tree {0:?} does not exist")]
    UnknownTree(TreeId),
    #[error("tree {0:?} is not an item tree")]
    NotAnItemTree(TreeId),
    #[error("tree {0:?} is not an author-mode tree")]
    NotAuthorMode(TreeId),
    #[error("scope {0:?} does not exist")]
    UnknownScope(ScopeId),
    #[error("client {issuer:?} does not own tree {tree:?}")]
    NotYourWriteDomain { issuer: ClientId, tree: TreeId },
    #[error("module {module} is not in scope at this point")]
    ModuleNotInScope { module: ModuleName },
    #[error("action {action} is denied by scope tag {scope_tag}")]
    ReactionDenied { action: Tag, scope_tag: Tag },
    #[error("target {0:?} has no offer")]
    UnknownTarget(TargetId),
    #[error("target {target:?} does not offer {affordance:?}")]
    AffordanceMissing {
        target: TargetId,
        affordance: Affordance,
    },
    #[error("target {0:?} names no node")]
    TargetHasNoNode(TargetId),
    #[error("target {0:?} cannot be sampled")]
    UnsampledTarget(TargetId),
    #[error("chunk {0:?} has no voxel content")]
    UnknownVoxelChunk(ChunkId),
    #[error("voxel {at:?} is outside chunk {chunk:?}")]
    VoxelOutOfBounds { chunk: ChunkId, at: [i32; 3] },
    #[error("the world has no heightfield map")]
    NoHeightmap,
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
#[derive(Debug, Clone)]
pub struct World {
    forest: Forest,
    offers: BTreeMap<TargetId, Offer>,
    recipes: BTreeMap<BlueprintId, Recipe>,
    materials: BTreeMap<MaterialId, f64>,
    world_tree: TreeId,
    next_tree: u64,
    chunks: BTreeMap<ChunkId, ChunkState>,
    voxels: BTreeMap<ChunkId, VoxelChunk>,
    heightmap: Option<HeightMap>,
    dirty: BTreeSet<ChunkId>,
    placements: BTreeMap<(TreeId, NodeId), Placement>,
    journal: Vec<Envelope>,
    scopes: BTreeMap<ScopeId, Scope>,
    next_scope: u64,
    reaction_table: ReactionTable,
    write_domains: BTreeMap<WriteDomainId, WriteDomain>,
    next_write_domain: u64,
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
            voxels: BTreeMap::new(),
            heightmap: None,
            dirty: BTreeSet::new(),
            placements: BTreeMap::new(),
            journal: Vec::new(),
            scopes: BTreeMap::new(),
            next_scope: 0,
            reaction_table: ReactionTable::default(),
            write_domains: BTreeMap::new(),
            next_write_domain: 0,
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
    /// One scope by id.
    pub fn scope(&self, id: ScopeId) -> Option<&Scope> {
        self.scopes.get(&id)
    }

    /// The scopes whose volume contains `point`, in scope-id order.
    pub fn scopes_at(&self, point: [f64; 3]) -> Vec<ScopeId> {
        self.scopes
            .iter()
            .filter(|(_, scope)| scope.volume.contains(point))
            .map(|(id, _)| *id)
            .collect()
    }

    /// The union of the tags of every scope covering `point`.
    pub fn tags_at(&self, point: [f64; 3]) -> Tags {
        let mut tags = Tags::new();
        for id in self.scopes_at(point) {
            if let Some(scope) = self.scopes.get(&id) {
                tags.extend(scope.tags.iter().cloned());
            }
        }
        tags
    }

    /// Loads the reaction table (content data, like recipes and offers).
    pub fn set_reaction_table(&mut self, table: ReactionTable) {
        self.reaction_table = table;
    }

    pub fn reaction_table(&self) -> &ReactionTable {
        &self.reaction_table
    }

    /// Grants a write domain: one owner and the trees it may mutate.
    pub fn grant_write(&mut self, domain: WriteDomain) -> WriteDomainId {
        let id = WriteDomainId(self.next_write_domain);
        self.next_write_domain += 1;
        self.write_domains.insert(id, domain);
        id
    }

    pub fn write_domain(&self, id: WriteDomainId) -> Option<&WriteDomain> {
        self.write_domains.get(&id)
    }

    pub(crate) fn owns_tree(&self, issuer: ClientId, tree: TreeId) -> bool {
        self.write_domains
            .values()
            .any(|domain| domain.owner == issuer && domain.trees.contains(&tree))
    }

    pub(crate) fn add_scope(&mut self, scope: Scope) -> ScopeId {
        let id = ScopeId(self.next_scope);
        self.next_scope += 1;
        self.scopes.insert(id, scope);
        id
    }

    pub(crate) fn move_scope(&mut self, id: ScopeId, offset: [f64; 3]) -> Result<(), WorldError> {
        let scope = self
            .scopes
            .get_mut(&id)
            .ok_or(WorldError::UnknownScope(id))?;
        scope.volume = scope.volume.translated(offset);
        Ok(())
    }

    pub(crate) fn remove_scope(&mut self, id: ScopeId) -> Result<(), WorldError> {
        self.scopes
            .remove(&id)
            .map(|_| ())
            .ok_or(WorldError::UnknownScope(id))
    }

    /// The authority check for an action at a point: the module set of every
    /// scope covering the point (a non-empty list must contain `module`), then
    /// the reaction table over the surviving scope tags. Veto-first: any
    /// matching `Deny` refuses; otherwise `Modify` rows stack in table order.
    pub(crate) fn authorize_action(
        &self,
        at: [f64; 3],
        action_tags: &Tags,
        module: &ModuleName,
    ) -> Result<Verdict, WorldError> {
        let covering: Vec<&Scope> = self
            .scopes_at(at)
            .into_iter()
            .filter_map(|id| self.scopes.get(&id))
            .collect();
        for scope in &covering {
            if !scope.modules.is_empty() && !scope.modules.contains(module) {
                return Err(WorldError::ModuleNotInScope {
                    module: module.clone(),
                });
            }
        }
        let mut effective = Tags::new();
        for scope in &covering {
            effective.extend(scope.tags.iter().cloned());
        }
        let mut suppressed: Vec<Tag> = Vec::new();
        for rule in &self.reaction_table.rows {
            if let Reaction::Suppress { tag } = &rule.reaction
                && action_tags.contains(&rule.action)
                && effective.contains(&rule.source)
            {
                suppressed.push(tag.clone());
            }
        }
        for tag in &suppressed {
            effective.remove(tag);
        }
        let mut modifiers: Vec<Modifier> = Vec::new();
        for rule in &self.reaction_table.rows {
            if !action_tags.contains(&rule.action) || !effective.contains(&rule.source) {
                continue;
            }
            match &rule.reaction {
                Reaction::Allow => {}
                Reaction::Deny => {
                    return Err(WorldError::ReactionDenied {
                        action: rule.action.clone(),
                        scope_tag: rule.source.clone(),
                    });
                }
                Reaction::Modify { stat, delta } => modifiers.push(Modifier {
                    stat: stat.clone(),
                    delta: *delta,
                }),
                Reaction::Suppress { .. } => {}
            }
        }
        Ok(Verdict { modifiers })
    }

    pub fn chunk_state(&self, chunk: ChunkId) -> Option<&ChunkState> {
        self.chunks.get(&chunk)
    }

    /// Every command applied so far, in order. Folding a chunk never touches it.
    pub fn journal(&self) -> &[Envelope] {
        &self.journal
    }

    /// Replays saved envelopes through the same authority and command path.
    /// Used to rebuild a world from the okm store journal.
    pub fn replay(
        &mut self,
        envelopes: impl IntoIterator<Item = Envelope>,
    ) -> Result<usize, WorldError> {
        let mut count = 0;
        for envelope in envelopes {
            crate::authority::apply_from(self, envelope.issuer, envelope.command)?;
            count += 1;
        }
        Ok(count)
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

    pub(crate) fn journal_push(&mut self, issuer: ClientId, command: Command) {
        self.journal.push(Envelope { issuer, command });
    }

    /// Chunks marked dirty since the last collider/mesh rebuild pass.
    pub fn dirty_chunks(&self) -> Vec<ChunkId> {
        self.dirty.iter().copied().collect()
    }

    /// Installs the mesh heightfield map and marks every covered chunk dirty.
    pub fn set_heightmap(&mut self, map: HeightMap) {
        for chunk in map.chunk_ids() {
            self.dirty.insert(chunk);
        }
        self.heightmap = Some(map);
    }

    /// Drops dirty marks for heightmap-covered chunks without voxel content;
    /// streamed terrain meshes/colliders are rebuilt by the async terrain path.
    pub fn discard_heightmap_dirty_chunks(&mut self) {
        let Some(map) = self.heightmap.as_ref() else {
            return;
        };
        let remove: Vec<ChunkId> = self
            .dirty
            .iter()
            .copied()
            .filter(|chunk| map.contains_chunk(*chunk) && !self.voxels.contains_key(chunk))
            .collect();
        for chunk in remove {
            self.dirty.remove(&chunk);
        }
    }

    pub fn heightmap(&self) -> Option<&HeightMap> {
        self.heightmap.as_ref()
    }

    /// Sculpts the heightfield, marking touched chunks dirty for mesh/collider
    /// rebuilds. Does not write the journal itself (the command bus does).
    pub fn sculpt_terrain(
        &mut self,
        center: [f32; 2],
        radius: f32,
        strength: f32,
        mode: SculptMode,
    ) -> Result<Vec<ChunkId>, WorldError> {
        let Some(map) = self.heightmap.as_mut() else {
            return Err(WorldError::NoHeightmap);
        };
        let chunks = map.sculpt(center, radius, strength, mode);
        for &chunk in &chunks {
            self.dirty.insert(chunk);
        }
        Ok(chunks)
    }

    /// Stores a chunk's voxel content and marks the chunk dirty for mesh and
    /// collider rebuilds. Does not write the journal.
    pub fn set_chunk_voxels(&mut self, chunk: ChunkId, voxels: VoxelChunk) {
        self.voxels.insert(chunk, voxels);
        self.dirty.insert(chunk);
    }

    pub fn chunk_voxels(&self, chunk: ChunkId) -> Option<&VoxelChunk> {
        self.voxels.get(&chunk)
    }

    /// All chunks with voxel content, in chunk-id order.
    pub fn voxel_chunks(&self) -> impl Iterator<Item = (ChunkId, &VoxelChunk)> + '_ {
        self.voxels.iter().map(|(id, voxels)| (*id, voxels))
    }

    /// Unloads a chunk's voxel content; chunk deltas and the journal remain.
    pub fn unload_chunk(&mut self, chunk: ChunkId) -> bool {
        self.dirty.remove(&chunk);
        self.voxels.remove(&chunk).is_some()
    }

    /// Rebuilds colliders for the chunks whose delta list changed since the
    /// last call. Each dirty chunk asks `mesh_of` for its mesh once; clean
    /// chunks never reach the sink.
    pub fn rebuild_dirty(
        &mut self,
        sink: &mut impl ColliderSink,
        mesh_of: impl FnMut(ChunkId) -> Mesh,
    ) -> Vec<ChunkId> {
        self.rebuild_dirty_if(sink, mesh_of, |_| true)
    }

    /// Like [`World::rebuild_dirty`], but only chunks accepted by `include`
    /// are handed to the sink; the refused chunks stay dirty for a later pass.
    pub fn rebuild_dirty_if(
        &mut self,
        sink: &mut impl ColliderSink,
        mut mesh_of: impl FnMut(ChunkId) -> Mesh,
        mut include: impl FnMut(ChunkId) -> bool,
    ) -> Vec<ChunkId> {
        let dirty: Vec<ChunkId> = std::mem::take(&mut self.dirty).into_iter().collect();
        let mut rebuilt = Vec::new();
        for chunk in dirty {
            if include(chunk) {
                let mesh = mesh_of(chunk);
                sink.rebuild(chunk, &mesh);
                rebuilt.push(chunk);
            } else {
                self.dirty.insert(chunk);
            }
        }
        rebuilt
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
