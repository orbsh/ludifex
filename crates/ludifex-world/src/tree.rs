//! The forest: trees (the world tree and item trees), their kind and mode, and
//! the transform an instance sits with relative to its anchor.

use std::collections::BTreeMap;

use ludifex_op::Dag;

use crate::root::RootOrigin;

/// Identifier of one tree in the forest.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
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

/// A named socket on a tree: where an instance anchored to it sits.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Anchor {
    pub name: String,
    pub transform: Transform,
}

impl Anchor {
    pub fn at(name: impl Into<String>, translation: [f64; 3]) -> Self {
        Self {
            name: name.into(),
            transform: Transform::at(translation),
        }
    }

    pub fn with_rotation(
        name: impl Into<String>,
        translation: [f64; 3],
        rotation: [f64; 4],
    ) -> Self {
        Self {
            name: name.into(),
            transform: Transform {
                translation,
                rotation,
            },
        }
    }
}

/// One tree: its kind and mode, its operator DAG, the origin of its root and
/// its named anchors.
#[derive(Debug, Clone)]
pub struct Tree {
    pub(crate) kind: TreeKind,
    pub(crate) mode: TreeMode,
    pub(crate) dag: Dag,
    pub(crate) origin: Option<RootOrigin>,
    pub(crate) anchors: BTreeMap<String, Anchor>,
}

impl Tree {
    pub(crate) fn new(kind: TreeKind, mode: TreeMode) -> Self {
        Self {
            kind,
            mode,
            dag: Dag::new(),
            origin: None,
            anchors: BTreeMap::new(),
        }
    }

    pub fn anchors(&self) -> impl Iterator<Item = &Anchor> {
        self.anchors.values()
    }

    pub fn anchor(&self, name: &str) -> Option<&Anchor> {
        self.anchors.get(name)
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
#[derive(Debug, Clone, Default)]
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
