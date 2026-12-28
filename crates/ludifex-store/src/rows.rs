//! Row declarations for the forest store: keys are fixed width, payloads carry
//! the variable parts (op bytes, parameters, anchors, delta and checkpoint
//! payloads, command bytes). Namespaces 60–64 belong to ludifex (okm's ns
//! vocabulary is append-only and globally unique; 1–21 skiff, 20–32 aura,
//! 33–48 krystallizer, 50–56 prism).

use okm_core::{Bytes, DocumentEncode, KeyEncode};

/// One node of a tree: the op's canonical bytes, its parameters and its
/// named anchors. The key `(tree, node)` is the address; none of the payload
/// is in the key.
#[derive(KeyEncode, Clone, PartialEq, Debug, Default)]
#[ok_ns(60)]
pub struct NodeKey {
    pub tree: u64,
    pub node: u64,
}

#[derive(DocumentEncode, Clone, PartialEq, Debug)]
#[ok_ref(NodeKey)]
#[ok_ns(60)]
#[ok_name("ludifex-nodes")]
pub struct NodeRow {
    pub op: Bytes,
    pub params: Bytes,
    pub anchors: Bytes,
}

/// Whether a tree is the world tree or an item (workshop) tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TreeKind {
    World,
    Item,
}

impl TreeKind {
    pub const fn code(self) -> u8 {
        match self {
            TreeKind::World => 0,
            TreeKind::Item => 1,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(TreeKind::World),
            1 => Some(TreeKind::Item),
            _ => None,
        }
    }
}

/// One tree row: what kind of tree this id names.
#[derive(KeyEncode, Clone, PartialEq, Debug, Default)]
#[ok_ns(61)]
pub struct TreeKey {
    pub tree: u64,
}

#[derive(DocumentEncode, Clone, PartialEq, Debug)]
#[ok_ref(TreeKey)]
#[ok_ns(61)]
#[ok_name("ludifex-trees")]
pub struct TreeRow {
    kind: u8,
}

impl TreeRow {
    pub fn new(kind: TreeKind) -> Self {
        Self { kind: kind.code() }
    }

    pub fn kind(&self) -> Option<TreeKind> {
        TreeKind::from_code(self.kind)
    }
}

/// One chunk delta: append-only per chunk, ordered by `seq`.
#[derive(KeyEncode, Clone, PartialEq, Debug, Default)]
#[ok_ns(62)]
pub struct ChunkDeltaKey {
    pub chunk: u64,
    pub seq: u64,
}

#[derive(DocumentEncode, Clone, PartialEq, Debug)]
#[ok_ref(ChunkDeltaKey)]
#[ok_ns(62)]
#[ok_name("ludifex-chunk-deltas")]
pub struct ChunkDeltaRow {
    pub payload: Bytes,
}

/// The folded state of a chunk: one row per chunk, replacing its deltas.
#[derive(KeyEncode, Clone, PartialEq, Debug, Default)]
#[ok_ns(63)]
pub struct CheckpointKey {
    pub chunk: u64,
}

#[derive(DocumentEncode, Clone, PartialEq, Debug)]
#[ok_ref(CheckpointKey)]
#[ok_ns(63)]
#[ok_name("ludifex-checkpoints")]
pub struct CheckpointRow {
    pub payload: Bytes,
}

/// The command journal: append-only, keyed by a minted sequence number.
#[derive(KeyEncode, Clone, PartialEq, Debug, Default)]
#[ok_ns(64)]
pub struct JournalKey {
    pub seq: u64,
}

#[derive(DocumentEncode, Clone, PartialEq, Debug)]
#[ok_ref(JournalKey)]
#[ok_ns(64)]
#[ok_name("ludifex-journal")]
pub struct JournalRow {
    pub command: Bytes,
}
