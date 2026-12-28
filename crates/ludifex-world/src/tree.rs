//! The forest: trees (the world tree and item trees), their kind and mode, and
//! the transform an instance sits with relative to its anchor.

use std::collections::BTreeMap;

use ludifex_op::Dag;

use crate::root::RootOrigin;

/// Identifier of one tree in the forest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TreeId(pub u64);

/// Whether a tree is the world tree or an item (workshop) tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    World,
    Item,
}

/// Whether a tree is the running world or the authoring environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeMode {
    Runtime,
    Author,
}

/// Where and how an instance sits relative to its anchor: translation in world
/// units and a rotation quaternion `[x, y, z, w]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub translation: [f64; 3],
    pub rotation: [f64; 4],
}

impl Transform {
    pub const fn at(translation: [f64; 3]) -> Self {
        Self {
            translation,
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }
}

/// One tree: its kind and mode, its operator DAG and the origin of its root.
#[derive(Debug)]
pub struct Tree {
    pub(crate) kind: TreeKind,
    pub(crate) mode: TreeMode,
    pub(crate) dag: Dag,
    pub(crate) origin: Option<RootOrigin>,
}

impl Tree {
    pub(crate) fn new(kind: TreeKind, mode: TreeMode) -> Self {
        Self {
            kind,
            mode,
            dag: Dag::new(),
            origin: None,
        }
    }

    pub fn kind(&self) -> TreeKind {
        self.kind
    }

    pub fn mode(&self) -> TreeMode {
        self.mode
    }

    pub fn dag(&self) -> &Dag {
        &self.dag
    }

    pub fn origin(&self) -> Option<RootOrigin> {
        self.origin
    }
}

/// Every tree of a world, keyed by id.
#[derive(Debug, Default)]
pub struct Forest {
    pub(crate) trees: BTreeMap<TreeId, Tree>,
}

impl Forest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: TreeId) -> Option<&Tree> {
        self.trees.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&TreeId, &Tree)> {
        self.trees.iter()
    }

    pub fn len(&self) -> usize {
        self.trees.len()
    }

    pub fn is_empty(&self) -> bool {
        self.trees.is_empty()
    }

    pub(crate) fn insert(&mut self, id: TreeId, tree: Tree) {
        self.trees.insert(id, tree);
    }
}
