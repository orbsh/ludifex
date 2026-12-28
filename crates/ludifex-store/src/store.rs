//! The forest store opened over fjall: one keyspace, five tables.

use std::path::Path;

use okm_core::engine::storage::Batch;
use okm_core::{Bytes, Collection, Document, FjallStore, PrefixProbe};

use crate::rows::{
    CheckpointKey, CheckpointRow, ChunkDeltaKey, ChunkDeltaRow, JournalKey, JournalRow, NodeKey,
    NodeRow, TreeKey, TreeKind, TreeRow,
};

/// One fjall keyspace holding the forest, chunk deltas, checkpoints and the
/// command journal.
pub struct OkmStore {
    nodes: Collection<FjallStore, NodeKey, NodeRow>,
    trees: Collection<FjallStore, TreeKey, TreeRow>,
    deltas: Collection<FjallStore, ChunkDeltaKey, ChunkDeltaRow>,
    checkpoints: Collection<FjallStore, CheckpointKey, CheckpointRow>,
    journal: Collection<FjallStore, JournalKey, JournalRow>,
}

impl OkmStore {
    /// Opens (or creates) the ludifex keyspace at `path`.
    pub fn open(path: &Path) -> Result<Self, String> {
        let store = FjallStore::open(path, "ludifex").map_err(|e| e.to_string())?;
        Self::wrap(store)
    }

    /// Attaches the ludifex tables to an already-open fjall store handle.
    pub fn wrap(store: FjallStore) -> Result<Self, String> {
        let open = |e: okm_core::Error| e.to_string();
        Ok(Self {
            nodes: <NodeRow as Document>::open(store.clone()).map_err(open)?,
            trees: <TreeRow as Document>::open(store.clone()).map_err(open)?,
            deltas: <ChunkDeltaRow as Document>::open(store.clone()).map_err(open)?,
            checkpoints: <CheckpointRow as Document>::open(store.clone()).map_err(open)?,
            journal: <JournalRow as Document>::open(store).map_err(open)?,
        })
    }

    /// Every node row of a tree, in node-id order.
    pub fn load_tree(&self, tree: u64) -> Result<Vec<NodeRow>, String> {
        let probe = NodeKey::prefix().tree(tree).finish();
        let mut rows = Vec::new();
        for key in self.nodes.scan_keys(&probe) {
            let key = key.map_err(|e| e.to_string())?;
            if let Some(row) = self.nodes.get_row(&key).map_err(|e| e.to_string())? {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    /// Writes one node row. Appending a node is exactly one row.
    pub fn append_node(
        &mut self,
        tree: u64,
        node: ludifex_op::NodeId,
        row: &NodeRow,
    ) -> Result<(), String> {
        let key = NodeKey { tree, node: node.0 };
        self.nodes.put(&key, row).map_err(|e| e.to_string())
    }

    /// How many node rows a tree has, counted from the key set (no row reads).
    pub fn node_count(&self, tree: u64) -> Result<usize, String> {
        let probe = NodeKey::prefix().tree(tree).finish();
        let mut count = 0;
        for key in self.nodes.scan_keys(&probe) {
            key.map_err(|e| e.to_string())?;
            count += 1;
        }
        Ok(count)
    }

    /// Records what kind of tree an id names.
    pub fn put_tree(&mut self, tree: u64, kind: TreeKind) -> Result<(), String> {
        self.trees
            .put(&TreeKey { tree }, &TreeRow::new(kind))
            .map_err(|e| e.to_string())
    }

    /// The kind of tree an id names, if it has a row.
    pub fn tree_kind(&self, tree: u64) -> Result<Option<TreeKind>, String> {
        let row = self
            .trees
            .get_row(&TreeKey { tree })
            .map_err(|e| e.to_string())?;
        Ok(row.and_then(|row| row.kind()))
    }

    /// Appends one chunk delta, minting the next `seq` for that chunk from the
    /// last key in key order (the same trick as a turn id: no counter to keep).
    pub fn append_chunk_delta(&mut self, chunk: u64, delta: ChunkDeltaRow) -> Result<u64, String> {
        let probe = ChunkDeltaKey::prefix().chunk(chunk).finish();
        let mut keys = self.deltas.scan_keys(&probe);
        let seq = match keys.next_back() {
            None => 0,
            Some(key) => key.map_err(|e| e.to_string())?.seq + 1,
        };
        self.deltas
            .put(&ChunkDeltaKey { chunk, seq }, &delta)
            .map_err(|e| e.to_string())?;
        Ok(seq)
    }

    /// The deltas of a chunk in `seq` order.
    pub fn chunk_deltas(&self, chunk: u64) -> Result<Vec<ChunkDeltaRow>, String> {
        let probe = ChunkDeltaKey::prefix().chunk(chunk).finish();
        let mut rows = Vec::new();
        for key in self.deltas.scan_keys(&probe) {
            let key = key.map_err(|e| e.to_string())?;
            if let Some(row) = self.deltas.get_row(&key).map_err(|e| e.to_string())? {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    /// Replaces a chunk's deltas with one checkpoint row in a single engine
    /// batch. Returns how many delta rows were folded.
    pub fn fold_checkpoint(
        &mut self,
        chunk: u64,
        checkpoint: CheckpointRow,
    ) -> Result<usize, String> {
        let probe = ChunkDeltaKey::prefix().chunk(chunk).finish();
        let mut delta_keys = Vec::new();
        for key in self.deltas.scan_keys(&probe) {
            delta_keys.push(key.map_err(|e| e.to_string())?);
        }
        let mut batch = Batch::default();
        self.checkpoints
            .save_with_prev_into(&mut batch, &CheckpointKey { chunk }, &checkpoint, None)
            .map_err(|e| e.to_string())?;
        for key in &delta_keys {
            self.deltas
                .purge_into(&mut batch, key)
                .map_err(|e| e.to_string())?;
        }
        self.checkpoints
            .commit_batch(&batch)
            .map_err(|e| e.to_string())?;
        Ok(delta_keys.len())
    }

    /// The folded checkpoint of a chunk, if it has one.
    pub fn checkpoint(&self, chunk: u64) -> Result<Option<CheckpointRow>, String> {
        self.checkpoints
            .get_row(&CheckpointKey { chunk })
            .map_err(|e| e.to_string())
    }

    /// Mints the next journal sequence number and appends one command row.
    pub fn append_command(&mut self, command: &[u8]) -> Result<u64, String> {
        let mut keys = self.journal.scan_keys(&PrefixProbe::empty());
        let seq = match keys.next_back() {
            None => 0,
            Some(key) => key.map_err(|e| e.to_string())?.seq + 1,
        };
        self.journal
            .put(
                &JournalKey { seq },
                &JournalRow {
                    command: Bytes::new(command.to_vec()),
                },
            )
            .map_err(|e| e.to_string())?;
        Ok(seq)
    }

    /// Every command row in journal order. Folding a checkpoint never touches it.
    pub fn journal(&self) -> Result<Vec<JournalRow>, String> {
        let mut rows = Vec::new();
        for key in self.journal.scan_keys(&PrefixProbe::empty()) {
            let key = key.map_err(|e| e.to_string())?;
            if let Some(row) = self.journal.get_row(&key).map_err(|e| e.to_string())? {
                rows.push(row);
            }
        }
        Ok(rows)
    }
}
