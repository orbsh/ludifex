//! Node identity and subtree hashes.

/// Identifier of one node inside a tree's operator DAG.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct NodeId(pub u64);

/// Canonical hash of a node's whole subtree: its op, its parameters and its
/// input hashes in order. Equal subtrees share a hash (ADR-0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubtreeHash(pub [u8; 32]);
