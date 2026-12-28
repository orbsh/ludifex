use ludifex_op::{BoolOp, NodeId, Op, Primitive, SubtreeHash};
use ludifex_store::OkmStore;
use ludifex_world::{
    Affordance, Affordances, Anchor, ChunkId, ClientId, Command, DecorationKind, ENVELOPE_MAGIC,
    ENVELOPE_VERSION, Envelope, EnvelopeError, Offer, ReferenceStrength, Region, RootOrigin,
    TargetId, TargetKind, Transform, Tree, TreeId, TreeKind, TreeMode, World, apply,
    decode_envelope, encode_envelope,
};

fn every_command() -> Vec<Command> {
    vec![
        Command::SpawnRoot {
            tree: TreeId(0),
            origin: RootOrigin::WorldSeed,
            op: Op::Primitive(Primitive::Box {
                size: [1.0, 2.0, 3.0],
            }),
        },
        Command::EditNode {
            tree: TreeId(0),
            node: NodeId(4),
            op: Op::Boolean {
                op: BoolOp::Cut,
                a: NodeId(2),
                b: NodeId(3),
            },
        },
        Command::CutRegion {
            tree: TreeId(0),
            target: TargetId(9),
            region: Region {
                size: [0.5, 0.5, 0.5],
            },
        },
        Command::Attach {
            tree: TreeId(0),
            item: TreeId(1),
            target: TargetId(9),
            anchor: "seat".to_string(),
            transform: Transform {
                translation: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
            },
            strength: ReferenceStrength::Strong,
        },
        Command::Detach {
            tree: TreeId(0),
            node: NodeId(5),
        },
        Command::Decorate {
            tree: TreeId(0),
            target: TargetId(9),
            anchor: "top".to_string(),
            kind: DecorationKind::Light,
        },
        Command::PublishAnchors {
            tree: TreeId(1),
            anchors: vec![Anchor::with_rotation(
                "seat",
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            )],
        },
    ]
}

#[test]
fn every_command_variant_round_trips_through_the_envelope() {
    for command in every_command() {
        let envelope = Envelope {
            issuer: ClientId(7),
            command,
        };
        let wire = encode_envelope(&envelope);
        assert_eq!(&wire[..4], &ENVELOPE_MAGIC);
        assert_eq!(u16::from_le_bytes([wire[4], wire[5]]), ENVELOPE_VERSION);
        assert_eq!(decode_envelope(&wire).unwrap(), envelope);
    }
}

#[test]
fn an_unknown_envelope_version_is_refused() {
    let envelope = Envelope {
        issuer: ClientId::LOCAL,
        command: every_command().remove(0),
    };
    let mut wire = encode_envelope(&envelope);
    wire[4..6].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(
        decode_envelope(&wire),
        Err(EnvelopeError::UnknownVersion(2))
    );

    wire[4..6].copy_from_slice(&ENVELOPE_VERSION.to_le_bytes());
    wire[0] = b'X';
    assert!(matches!(
        decode_envelope(&wire),
        Err(EnvelopeError::Malformed(_))
    ));
    assert!(matches!(
        decode_envelope(&wire[..5]),
        Err(EnvelopeError::Malformed(_))
    ));

    let mut padded = encode_envelope(&envelope);
    padded.push(0);
    assert!(matches!(
        decode_envelope(&padded),
        Err(EnvelopeError::Malformed(_))
    ));
}

#[test]
fn a_journal_row_decodes_back_to_the_applied_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = OkmStore::open(dir.path()).unwrap();

    let mut world = World::new();
    let world_tree = world.world_tree();
    let command = Command::SpawnRoot {
        tree: world_tree,
        origin: RootOrigin::WorldSeed,
        op: Op::Primitive(Primitive::Box {
            size: [1.0, 1.0, 1.0],
        }),
    };
    apply(&mut world, command.clone()).unwrap();

    let envelope = world.journal()[0].clone();
    assert_eq!(envelope.issuer, ClientId::LOCAL);
    assert_eq!(envelope.command, command);

    store.append_command(&encode_envelope(&envelope)).unwrap();
    let rows = store.journal().unwrap();
    assert_eq!(rows.len(), 1);
    let decoded = decode_envelope(rows[0].command.as_slice()).unwrap();
    assert_eq!(decoded, envelope);
}

fn setup(world: &mut World) -> (TreeId, TreeId, TargetId, TargetId, ChunkId) {
    let world_tree = world.world_tree();
    let item_tree = world.create_tree(TreeKind::Item, TreeMode::Author);
    let target_cut = TargetId(1);
    let target_anchor = TargetId(2);
    let chunk = ChunkId(5);
    world.offer(Offer {
        target: target_cut,
        kind: TargetKind::Feature {
            node: NodeId(0),
            name: "wall".to_string(),
        },
        affords: Affordances::of(Affordance::Cuttable),
        chunk,
    });
    world.offer(Offer {
        target: target_anchor,
        kind: TargetKind::Anchor {
            node: NodeId(0),
            name: "top".to_string(),
        },
        affords: Affordances::of(Affordance::Attachable),
        chunk,
    });
    (world_tree, item_tree, target_cut, target_anchor, chunk)
}

fn snapshot_tree(tree: &Tree) -> (TreeKind, TreeMode, Vec<Anchor>, Vec<(NodeId, SubtreeHash)>) {
    let mut hashes: Vec<(NodeId, SubtreeHash)> = tree
        .dag()
        .nodes()
        .map(|(id, _)| (id, tree.dag().hash(id)))
        .collect();
    hashes.sort_by_key(|(id, _)| *id);
    (
        tree.kind(),
        tree.mode(),
        tree.anchors().cloned().collect(),
        hashes,
    )
}

fn assert_same_snapshot(left: &World, right: &World, chunk: ChunkId) {
    assert_eq!(left.journal(), right.journal());
    let ids = |world: &World| -> Vec<TreeId> { world.forest().iter().map(|(id, _)| *id).collect() };
    assert_eq!(ids(left), ids(right));
    for id in ids(left) {
        let left_tree = left.tree(id).unwrap();
        let right_tree = right.tree(id).unwrap();
        assert_eq!(left_tree.origin(), right_tree.origin());
        assert_eq!(snapshot_tree(left_tree), snapshot_tree(right_tree));
    }
    let deltas = |world: &World| {
        world
            .chunk_state(chunk)
            .map(|state| state.deltas.len())
            .unwrap_or(0)
    };
    assert_eq!(deltas(left), deltas(right));
}

#[test]
fn replaying_the_journal_reproduces_the_snapshot() {
    let mut original = World::new();
    let (world_tree, item_tree, target_cut, target_anchor, chunk) = setup(&mut original);
    let script = vec![
        Command::SpawnRoot {
            tree: world_tree,
            origin: RootOrigin::WorldSeed,
            op: Op::Primitive(Primitive::Box {
                size: [1.0, 1.0, 1.0],
            }),
        },
        Command::EditNode {
            tree: world_tree,
            node: NodeId(0),
            op: Op::Primitive(Primitive::Sphere { radius: 0.75 }),
        },
        Command::CutRegion {
            tree: world_tree,
            target: target_cut,
            region: Region {
                size: [0.5, 0.5, 0.5],
            },
        },
        Command::Decorate {
            tree: world_tree,
            target: target_anchor,
            anchor: "top".to_string(),
            kind: DecorationKind::Light,
        },
        Command::PublishAnchors {
            tree: item_tree,
            anchors: vec![Anchor::at("seat", [0.0, 1.0, 0.0])],
        },
    ];
    for command in script {
        apply(&mut original, command).unwrap();
    }

    let mut replayed = World::new();
    let (_world_tree, _item_tree, _target_cut, _target_anchor, _chunk) = setup(&mut replayed);
    for envelope in original.journal() {
        let wire = encode_envelope(envelope);
        let decoded = decode_envelope(&wire).unwrap();
        assert_eq!(&decoded, envelope);
        apply(&mut replayed, decoded.command).unwrap();
    }

    assert_same_snapshot(&original, &replayed, chunk);
}
