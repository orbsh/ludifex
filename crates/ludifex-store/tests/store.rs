use ludifex_op::NodeId;
use ludifex_store::{CheckpointRow, ChunkDeltaRow, NodeRow, OkmStore, TreeKind};
use okm_core::Bytes;

fn bytes(data: &[u8]) -> Bytes {
    Bytes::new(data.to_vec())
}

fn node_row(op: &[u8], params: &[u8], anchors: &[u8]) -> NodeRow {
    NodeRow {
        op: bytes(op),
        params: bytes(params),
        anchors: bytes(anchors),
    }
}

#[test]
fn a_tree_round_trips_through_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = OkmStore::open(dir.path()).unwrap();

    store.put_tree(7, TreeKind::World).unwrap();
    let base = node_row(b"primitive.box", &[0, 0, 128, 63], b"top");
    let extruded = node_row(b"extrude", &[0, 0, 0, 64], &[]);
    store.append_node(7, NodeId(0), &base).unwrap();
    store.append_node(7, NodeId(1), &extruded).unwrap();

    assert_eq!(store.tree_kind(7).unwrap(), Some(TreeKind::World));
    assert_eq!(store.tree_kind(8).unwrap(), None);
    assert_eq!(store.load_tree(7).unwrap(), vec![base, extruded]);
}

#[test]
fn appending_a_node_writes_exactly_one_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = OkmStore::open(dir.path()).unwrap();

    assert_eq!(store.node_count(3).unwrap(), 0);
    store
        .append_node(3, NodeId(0), &node_row(b"box", &[], &[]))
        .unwrap();
    assert_eq!(store.node_count(3).unwrap(), 1);
    store
        .append_node(3, NodeId(1), &node_row(b"extrude", &[], &[]))
        .unwrap();
    assert_eq!(store.node_count(3).unwrap(), 2);
    assert_eq!(store.node_count(4).unwrap(), 0);
}

#[test]
fn folding_a_chunk_replaces_its_deltas_with_one_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = OkmStore::open(dir.path()).unwrap();

    for i in 0..4u8 {
        let seq = store
            .append_chunk_delta(
                11,
                ChunkDeltaRow {
                    payload: bytes(&[i]),
                },
            )
            .unwrap();
        assert_eq!(seq, u64::from(i));
    }
    store
        .append_chunk_delta(
            12,
            ChunkDeltaRow {
                payload: bytes(&[7]),
            },
        )
        .unwrap();
    assert_eq!(store.chunk_deltas(11).unwrap().len(), 4);

    let checkpoint = CheckpointRow {
        payload: bytes(b"folded"),
    };
    let folded = store.fold_checkpoint(11, checkpoint.clone()).unwrap();
    assert_eq!(folded, 4);
    assert!(store.chunk_deltas(11).unwrap().is_empty());
    assert_eq!(store.checkpoint(11).unwrap(), Some(checkpoint));

    // Another chunk's deltas are untouched.
    assert_eq!(store.chunk_deltas(12).unwrap().len(), 1);
    assert_eq!(store.checkpoint(12).unwrap(), None);
}

#[test]
fn the_journal_keeps_every_command_across_a_fold() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = OkmStore::open(dir.path()).unwrap();

    assert_eq!(store.append_command(bytes(b"spawn")).unwrap(), 0);
    assert_eq!(store.append_command(bytes(b"edit")).unwrap(), 1);
    store
        .append_chunk_delta(
            5,
            ChunkDeltaRow {
                payload: bytes(b"cut"),
            },
        )
        .unwrap();
    store
        .fold_checkpoint(
            5,
            CheckpointRow {
                payload: bytes(b"checkpoint"),
            },
        )
        .unwrap();

    let journal = store.journal().unwrap();
    assert_eq!(journal.len(), 2);
    assert_eq!(journal[0].command, bytes(b"spawn"));
    assert_eq!(journal[1].command, bytes(b"edit"));
}
