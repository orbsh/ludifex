//! The world: the operator forest, the material inventory, the recipe table
//! and the offers that references resolve against.

use std::collections::BTreeMap;

use ludifex_op::OpError;
use thiserror::Error;

use crate::conduit::{Affordance, Offer, Reference, TargetId};
use crate::root::{BlueprintId, MaterialId, Recipe, SpawnRefusal};
use crate::tree::{Forest, Tree, TreeId, TreeKind, TreeMode};

/// Why a command was refused.
#[derive(Debug, Error, PartialEq)]
pub enum WorldError {
    #[error("tree {0:?} does not exist")]
    UnknownTree(TreeId),
    #[error("tree {0:?} is not an item tree")]
    NotAnItemTree(TreeId),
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
