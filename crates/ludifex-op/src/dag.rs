//! The operator DAG: node storage, the child → parents index and subtree hashes.

use std::collections::{HashMap, HashSet, VecDeque};

use thiserror::Error;

use crate::id::{NodeId, SubtreeHash};
use crate::op::Op;

/// Why the DAG refused an op.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum OpError {
    #[error("node {0:?} does not exist")]
    MissingNode(NodeId),
    #[error("input {0:?} does not exist")]
    MissingInput(NodeId),
    #[error("decoration {0:?} is not a shape input")]
    DecorationInput(NodeId),
    #[error("instance {0:?} is not a shape input")]
    InstanceInput(NodeId),
    #[error("node {0:?} is still read by another node")]
    HasDependents(NodeId),
    #[error("input {input:?} would make node {node:?} depend on itself")]
    Cycle { node: NodeId, input: NodeId },
}

/// One node: its op and the canonical hash of its whole subtree.
#[derive(Debug, Clone)]
pub struct Node {
    op: Op,
    hash: SubtreeHash,
}

impl Node {
    pub fn op(&self) -> &Op {
        &self.op
    }

    pub fn hash(&self) -> SubtreeHash {
        self.hash
    }
}

/// The node table with a reverse index (child → parents) kept in step with
/// append and edit. Hashing is incremental: appending a leaf hashes only the
/// leaf; editing a node rehashes the node and each of its ancestors once.
#[derive(Debug, Default, Clone)]
pub struct Dag {
    nodes: HashMap<NodeId, Node>,
    parents: HashMap<NodeId, Vec<NodeId>>,
    next: u64,
}

impl Dag {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a node, allocating the next id. Every named input must already
    /// exist and be a shape, never a decoration.
    pub fn append(&mut self, op: Op) -> Result<NodeId, OpError> {
        self.check_inputs(&op, None)?;
        let inputs = op.shape_inputs();
        let input_hashes = self.hashes_of(&inputs);
        let hash = op.subtree_hash(&input_hashes);
        let id = NodeId(self.next);
        self.next += 1;
        self.link(id, &inputs);
        self.nodes.insert(id, Node { op, hash });
        Ok(id)
    }

    /// Replaces the op of an existing node. Inputs may not be decorations, the
    /// node itself or any of its ancestors (that would close a cycle).
    pub fn edit(&mut self, id: NodeId, op: Op) -> Result<(), OpError> {
        let Some(old) = self.nodes.get(&id) else {
            return Err(OpError::MissingNode(id));
        };
        self.check_inputs(&op, Some(id))?;
        let old_inputs = old.op.shape_inputs();
        let inputs = op.shape_inputs();
        let input_hashes = self.hashes_of(&inputs);
        let hash = op.subtree_hash(&input_hashes);
        self.unlink(id, &old_inputs);
        self.link(id, &inputs);
        self.nodes.insert(id, Node { op, hash });
        self.rehash_ancestors(id);
        Ok(())
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Every node of the DAG, in an unspecified order.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes.iter().map(|(id, node)| (*id, node))
    }

    /// Removes a node that nothing else reads. Its inputs stay and the id is
    /// not reused.
    pub fn remove(&mut self, id: NodeId) -> Result<(), OpError> {
        let inputs = self
            .nodes
            .get(&id)
            .ok_or(OpError::MissingNode(id))?
            .op
            .shape_inputs();
        if self
            .parents
            .get(&id)
            .is_some_and(|parents| !parents.is_empty())
        {
            return Err(OpError::HasDependents(id));
        }
        self.unlink(id, &inputs);
        self.parents.remove(&id);
        self.nodes.remove(&id);
        Ok(())
    }

    /// The stored subtree hash of a node.
    ///
    /// # Panics
    /// Panics when `id` is not in the DAG.
    pub fn hash(&self, id: NodeId) -> SubtreeHash {
        self.nodes
            .get(&id)
            .unwrap_or_else(|| panic!("node {id:?} does not exist"))
            .hash
    }

    /// Every node that depends on `id`, directly or transitively, excluding
    /// `id`, in topological order (an input before any node that reads it).
    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut seen = HashSet::from([id]);
        let mut order = Vec::new();
        let mut queue = VecDeque::from([id]);
        while let Some(current) = queue.pop_front() {
            let Some(parents) = self.parents.get(&current) else {
                continue;
            };
            for parent in parents {
                if seen.insert(*parent) {
                    order.push(*parent);
                    queue.push_back(*parent);
                }
            }
        }
        order
    }

    /// Nodes that take `id` as an input, in insertion order.
    pub fn parents(&self, id: NodeId) -> &[NodeId] {
        self.parents.get(&id).map_or(&[], Vec::as_slice)
    }

    fn check_inputs(&self, op: &Op, editing: Option<NodeId>) -> Result<(), OpError> {
        let ancestors = editing.map(|id| self.ancestors(id));
        for input in op.shape_inputs() {
            let Some(node) = self.nodes.get(&input) else {
                return Err(OpError::MissingInput(input));
            };
            if node.op.is_decoration() {
                return Err(OpError::DecorationInput(input));
            }
            if node.op.is_instance() {
                return Err(OpError::InstanceInput(input));
            }
            if let Some(node) = editing {
                let closes_cycle =
                    input == node || ancestors.as_ref().is_some_and(|list| list.contains(&input));
                if closes_cycle {
                    return Err(OpError::Cycle { node, input });
                }
            }
        }
        Ok(())
    }

    fn hashes_of(&self, inputs: &[NodeId]) -> Vec<SubtreeHash> {
        inputs.iter().map(|id| self.nodes[id].hash).collect()
    }

    fn link(&mut self, id: NodeId, inputs: &[NodeId]) {
        for child in inputs {
            let parents = self.parents.entry(*child).or_default();
            if !parents.contains(&id) {
                parents.push(id);
            }
        }
    }

    fn unlink(&mut self, id: NodeId, inputs: &[NodeId]) {
        for child in inputs {
            if let Some(parents) = self.parents.get_mut(child) {
                parents.retain(|parent| *parent != id);
            }
        }
    }

    /// `ancestors` is topological, so each ancestor is recomputed after every
    /// input it reads has its new hash.
    fn rehash_ancestors(&mut self, id: NodeId) {
        for ancestor in self.ancestors(id) {
            let inputs = self.nodes[&ancestor].op.shape_inputs();
            let input_hashes = self.hashes_of(&inputs);
            let hash = self.nodes[&ancestor].op.subtree_hash(&input_hashes);
            self.nodes.get_mut(&ancestor).expect("ancestor exists").hash = hash;
        }
    }
}
