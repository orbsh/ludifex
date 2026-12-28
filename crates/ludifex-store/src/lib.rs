//! Forest rows, chunk deltas and checkpoints in okm.
//!
//! One keyspace (`ludifex`) holds five tables declared through okm's derives:
//! tree nodes keyed `(tree, node)`, tree kinds keyed `tree`, chunk deltas keyed
//! `(chunk, seq)`, checkpoints keyed `chunk` and the command journal keyed by a
//! minted sequence. Fixed-width keys only; variable content stays in payloads
//! (`Bytes`), names belong to registry tables. Folding a chunk's deltas into one
//! checkpoint is one engine batch and never touches the journal.

mod rows;
mod store;

pub use rows::{
    CheckpointKey, CheckpointRow, ChunkDeltaKey, ChunkDeltaRow, JournalKey, JournalRow, NodeKey,
    NodeRow, TreeKey, TreeKind, TreeRow,
};
pub use store::OkmStore;
