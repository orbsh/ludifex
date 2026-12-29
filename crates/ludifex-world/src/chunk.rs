//! Chunk state: the deltas a chunk accumulates since its last fold, the fold
//! itself, the collider hook and reference strength.

use ludifex_kernel::Mesh;
use ludifex_op::NodeId;

use crate::conduit::TargetId;
use crate::tree::{Transform, TreeId};

/// A fold happens once a chunk's delta list reaches this length.
pub const FOLD_AFTER: usize = 32;

/// Identifier of one terrain chunk.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct ChunkId(pub u64);

/// One recorded change to a chunk: the tree and the node it appended or
/// removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkDelta {
    pub tree: TreeId,
    pub node: NodeId,
}

/// The folded base of a chunk: how many deltas it has absorbed so far. Baking
/// the folded mesh lands with the evaluator wiring (Phase 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Checkpoint {
    pub folded: usize,
}

/// A chunk's state: one folded base plus the deltas since the last fold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChunkState {
    pub base: Checkpoint,
    pub deltas: Vec<ChunkDelta>,
}

impl ChunkState {
    /// Records one delta. Returns true when the list was folded into the base.
    pub fn record(&mut self, delta: ChunkDelta) -> bool {
        self.deltas.push(delta);
        if self.deltas.len() >= FOLD_AFTER {
            self.base.folded += self.deltas.len();
            self.deltas.clear();
            true
        } else {
            false
        }
    }
}

/// The collider hook: a chunk whose delta list changed hands its mesh to the
/// sink; untouched chunks are never passed.
pub trait ColliderSink {
    fn rebuild(&mut self, chunk: ChunkId, mesh: &Mesh);
}

/// How strongly a reference holds to its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReferenceStrength {
    /// Resamples the transform and anchor height from the target; the node is
    /// not re-evaluated and its chunk is not dirtied.
    Weak,
    /// Invalidates the node and its ancestors; the chunk is dirtied.
    Strong,
}

/// What resolving one reference did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Resampled,
    Invalidated,
}

/// One placed instance's reference record: the target and anchor it refers to,
/// the local transform it was placed with, the transform last resolved from the
/// target, the strength and the chunk it sits in.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub target: TargetId,
    pub anchor: String,
    pub local: Transform,
    pub current: Transform,
    pub strength: ReferenceStrength,
    pub chunk: ChunkId,
}
