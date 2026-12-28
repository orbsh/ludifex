use ludifex_kernel::Mesh;
use ludifex_op::{BoolOp, NodeId, Op, Primitive};
use ludifex_world::{
    Affordance, Affordances, BlueprintId, ChunkDelta, ChunkId, ColliderSink, Command,
    CommandOutcome, FOLD_AFTER, MaterialId, Offer, Recipe, Reference, ReferenceStrength, Region,
    Resolution, RootOrigin, SpawnRefusal, TargetId, TargetKind, Transform, TreeKind, TreeMode,
    World, WorldError, apply, consumed_affordance, detach, place_item, spawn_root,
};

fn cube() -> Op {
    Op::Primitive(Primitive::Box {
        size: [1.0, 1.0, 1.0],
    })
}

#[test]
fn a_world_tree_refuses_an_author_root() {
    let mut world = World::new();
    let tree = world.world_tree();

    let refusal = spawn_root(&mut world, tree, RootOrigin::Author, cube()).unwrap_err();
    assert_eq!(refusal, SpawnRefusal::AuthorRootInWorld);
    assert!(world.tree(tree).unwrap().dag().node(NodeId(0)).is_none());

    let err = apply(
        &mut world,
        Command::SpawnRoot {
            tree,
            origin: RootOrigin::Author,
            op: cube(),
        },
    )
    .unwrap_err();
    assert_eq!(err, WorldError::Refused(SpawnRefusal::AuthorRootInWorld));
}

#[test]
fn a_workshop_root_spends_a_recipe_and_materials() {
    let mut world = World::new();
    let item = world.create_tree(TreeKind::Item, TreeMode::Runtime);
    let blueprint = BlueprintId(40);
    let material = MaterialId(3);
    world.define_recipe(
        blueprint,
        Recipe {
            material,
            cost: 4.0,
        },
    );
    world.stock(material, 10.0);

    let node = spawn_root(&mut world, item, RootOrigin::Recipe(blueprint), cube()).unwrap();
    assert_eq!(node, NodeId(0));
    assert_eq!(world.material(material), 6.0);
    assert_eq!(
        world.tree(item).unwrap().origin(),
        Some(RootOrigin::Recipe(blueprint))
    );
}

#[test]
fn a_workshop_root_without_a_recipe_is_refused() {
    let mut world = World::new();
    let item = world.create_tree(TreeKind::Item, TreeMode::Runtime);

    let refusal = spawn_root(&mut world, item, RootOrigin::WorldSeed, cube()).unwrap_err();
    assert_eq!(refusal, SpawnRefusal::RecipeRequired);

    let blueprint = BlueprintId(41);
    let refusal = spawn_root(&mut world, item, RootOrigin::Recipe(blueprint), cube()).unwrap_err();
    assert_eq!(refusal, SpawnRefusal::RecipeRequired);

    let material = MaterialId(3);
    world.define_recipe(
        blueprint,
        Recipe {
            material,
            cost: 4.0,
        },
    );
    world.stock(material, 1.0);
    let refusal = spawn_root(&mut world, item, RootOrigin::Recipe(blueprint), cube()).unwrap_err();
    assert_eq!(refusal, SpawnRefusal::MissingMaterial { short: 3.0 });
}

#[test]
fn placing_an_item_adds_one_instance_node_with_transform_and_anchor() {
    let mut world = World::new();
    let item = world.create_tree(TreeKind::Item, TreeMode::Author);
    spawn_root(&mut world, item, RootOrigin::Author, cube()).unwrap();

    let target = TargetId(1);
    world.offer(Offer {
        target,
        kind: TargetKind::Anchor {
            node: NodeId(0),
            name: "top".to_string(),
        },
        affords: Affordances::of(Affordance::Attachable),
        chunk: ChunkId(1),
    });

    let transform = Transform::at([1.0, 2.0, 3.0]);
    let node = place_item(&mut world, item, target, "top".to_string(), transform).unwrap();

    let world_tree = world.world_tree();
    let dag = world.tree(world_tree).unwrap().dag();
    assert!(dag.node(NodeId(1)).is_none(), "exactly one instance node");
    match dag.node(node).unwrap().op() {
        Op::Instance(instance) => {
            assert_eq!(instance.blueprint, item.0);
            assert_eq!(instance.anchor, "top");
            assert_eq!(instance.translation, [1.0, 2.0, 3.0]);
            assert_eq!(instance.rotation, [0.0, 0.0, 0.0, 1.0]);
        }
        other => panic!("expected an instance node, got {other:?}"),
    }
}

#[test]
fn detaching_removes_the_instance_and_keeps_the_item_tree() {
    let mut world = World::new();
    let item = world.create_tree(TreeKind::Item, TreeMode::Author);
    spawn_root(&mut world, item, RootOrigin::Author, cube()).unwrap();
    let target = TargetId(1);
    world.offer(Offer {
        target,
        kind: TargetKind::Anchor {
            node: NodeId(0),
            name: "top".to_string(),
        },
        affords: Affordances::of(Affordance::Attachable),
        chunk: ChunkId(1),
    });

    let node = place_item(
        &mut world,
        item,
        target,
        "top".to_string(),
        Transform::at([0.0, 0.0, 0.0]),
    )
    .unwrap();
    let world_tree = world.world_tree();
    assert!(world.tree(world_tree).unwrap().dag().node(node).is_some());

    detach(&mut world, world_tree, node).unwrap();
    assert!(world.tree(world_tree).unwrap().dag().node(node).is_none());
    assert!(world.tree(item).unwrap().dag().node(NodeId(0)).is_some());
}

#[test]
fn a_reference_without_the_affordance_is_refused_before_evaluation() {
    let mut world = World::new();
    let world_tree = world.world_tree();
    let root = spawn_root(&mut world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    let target = TargetId(5);
    world.offer(Offer {
        target,
        kind: TargetKind::Feature {
            node: root,
            name: "ground".to_string(),
        },
        affords: Affordances::of(Affordance::Bearing) | Affordances::of(Affordance::Walkable),
        chunk: ChunkId(1),
    });

    let reference = Reference {
        target,
        affordance: Affordance::Diggable,
    };
    assert_eq!(
        world.check_reference(&reference),
        Err(WorldError::AffordanceMissing {
            target,
            affordance: Affordance::Diggable,
        })
    );

    // The same refusal on the command path leaves the DAG untouched.
    let err = apply(
        &mut world,
        Command::CutRegion {
            tree: world_tree,
            target,
            region: Region {
                size: [1.0, 1.0, 1.0],
            },
        },
    )
    .unwrap_err();
    assert!(matches!(
        err,
        WorldError::AffordanceMissing { target: t, affordance: Affordance::Cuttable } if t == target
    ));
    assert!(
        world
            .tree(world_tree)
            .unwrap()
            .dag()
            .node(NodeId(1))
            .is_none()
    );
}

#[test]
fn a_cut_appends_a_negative_node_and_keeps_the_parent() {
    let mut world = World::new();
    let world_tree = world.world_tree();
    let parent = spawn_root(&mut world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    let target = TargetId(9);
    world.offer(Offer {
        target,
        kind: TargetKind::Feature {
            node: parent,
            name: "wall".to_string(),
        },
        affords: Affordances::of(Affordance::Cuttable),
        chunk: ChunkId(1),
    });

    let outcome = apply(
        &mut world,
        Command::CutRegion {
            tree: world_tree,
            target,
            region: Region {
                size: [0.5, 1.0, 0.5],
            },
        },
    )
    .unwrap();
    let CommandOutcome::Cut(cut) = outcome else {
        panic!("expected a cut outcome, got {outcome:?}");
    };

    let dag = world.tree(world_tree).unwrap().dag();
    assert_eq!(dag.node(parent).unwrap().op(), &cube());
    match dag.node(cut).unwrap().op() {
        Op::Boolean {
            op: BoolOp::Cut,
            a,
            b,
        } => {
            assert_eq!(*a, parent);
            assert!(matches!(
                dag.node(*b).unwrap().op(),
                Op::Primitive(Primitive::Box { size }) if *size == [0.5, 1.0, 0.5]
            ));
        }
        other => panic!("expected a Cut node, got {other:?}"),
    }
    assert_eq!(
        consumed_affordance(dag.node(cut).unwrap().op()),
        Some(Affordance::Cuttable)
    );
}

#[test]
fn every_mutation_goes_through_apply() {
    // The forest is reachable only as `&Forest`; the compile-fail doctest on
    // the crate root pins the private field, and this test walks one mutation.
    let mut world = World::new();
    let tree = world.world_tree();
    assert!(world.tree(tree).unwrap().dag().node(NodeId(0)).is_none());

    let outcome = apply(
        &mut world,
        Command::SpawnRoot {
            tree,
            origin: RootOrigin::WorldSeed,
            op: cube(),
        },
    )
    .unwrap();
    assert_eq!(outcome, CommandOutcome::Root(NodeId(0)));
    assert!(world.tree(tree).unwrap().dag().node(NodeId(0)).is_some());
}

fn sample_mesh() -> Mesh {
    Mesh {
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        indices: vec![[0, 1, 2]],
    }
}

#[derive(Default)]
struct RecordingSink {
    calls: Vec<ChunkId>,
}

impl ColliderSink for RecordingSink {
    fn rebuild(&mut self, chunk: ChunkId, mesh: &Mesh) {
        assert!(!mesh.indices.is_empty());
        self.calls.push(chunk);
    }
}

fn feature_offer(
    target: TargetId,
    node: NodeId,
    name: &str,
    affords: Affordances,
    chunk: ChunkId,
) -> Offer {
    Offer {
        target,
        kind: TargetKind::Feature {
            node,
            name: name.to_string(),
        },
        affords,
        chunk,
    }
}

#[test]
fn a_cut_dirties_only_its_own_chunk() {
    let mut world = World::new();
    let world_tree = world.world_tree();
    let root = spawn_root(&mut world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    let (t1, t2) = (TargetId(1), TargetId(2));
    let (c1, c2) = (ChunkId(1), ChunkId(2));
    world.offer(feature_offer(
        t1,
        root,
        "a",
        Affordances::of(Affordance::Cuttable),
        c1,
    ));
    world.offer(feature_offer(
        t2,
        root,
        "b",
        Affordances::of(Affordance::Cuttable),
        c2,
    ));

    let outcome = apply(
        &mut world,
        Command::CutRegion {
            tree: world_tree,
            target: t1,
            region: Region {
                size: [1.0, 1.0, 1.0],
            },
        },
    )
    .unwrap();
    let CommandOutcome::Cut(cut) = outcome else {
        panic!("expected a cut outcome, got {outcome:?}");
    };

    let state = world.chunk_state(c1).unwrap();
    assert_eq!(
        state.deltas,
        vec![ChunkDelta {
            tree: world_tree,
            node: cut
        }]
    );
    assert_eq!(state.base.folded, 0);
    assert!(world.chunk_state(c2).is_none());
}

#[test]
fn folding_happens_at_the_threshold_and_leaves_one_checkpoint() {
    let mut world = World::new();
    let world_tree = world.world_tree();
    let root = spawn_root(&mut world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    let target = TargetId(1);
    let chunk = ChunkId(4);
    world.offer(feature_offer(
        target,
        root,
        "wall",
        Affordances::of(Affordance::Cuttable),
        chunk,
    ));

    for step in 1..=FOLD_AFTER {
        apply(
            &mut world,
            Command::CutRegion {
                tree: world_tree,
                target,
                region: Region {
                    size: [1.0, 1.0, 1.0],
                },
            },
        )
        .unwrap();
        let state = world.chunk_state(chunk).unwrap();
        if step < FOLD_AFTER {
            assert_eq!(state.deltas.len(), step);
            assert_eq!(state.base.folded, 0);
        } else {
            assert!(state.deltas.is_empty());
            assert_eq!(state.base.folded, FOLD_AFTER);
        }
    }

    // The chunk still has exactly one checkpoint after later deltas.
    apply(
        &mut world,
        Command::CutRegion {
            tree: world_tree,
            target,
            region: Region {
                size: [1.0, 1.0, 1.0],
            },
        },
    )
    .unwrap();
    let state = world.chunk_state(chunk).unwrap();
    assert_eq!(state.base.folded, FOLD_AFTER);
    assert_eq!(state.deltas.len(), 1);
}

#[test]
fn a_weak_reference_resamples_without_remeshing() {
    let mut world = World::new();
    let item = world.create_tree(TreeKind::Item, TreeMode::Author);
    spawn_root(&mut world, item, RootOrigin::Author, cube()).unwrap();
    let world_tree = world.world_tree();
    let target = TargetId(1);
    let chunk = ChunkId(7);
    world.offer(Offer {
        target,
        kind: TargetKind::Anchor {
            node: NodeId(0),
            name: "top".to_string(),
        },
        affords: Affordances::of(Affordance::Attachable),
        chunk,
    });
    let node = match apply(
        &mut world,
        Command::Attach {
            tree: world_tree,
            item,
            target,
            anchor: "top".to_string(),
            transform: Transform::at([0.5, 0.0, 0.0]),
            strength: ReferenceStrength::Weak,
        },
    )
    .unwrap()
    {
        CommandOutcome::Attached(node) => node,
        other => panic!("expected Attached, got {other:?}"),
    };

    // The attach itself dirtied the chunk; flush that before the resample.
    let mut sink = RecordingSink::default();
    let flushed = world.rebuild_dirty(&mut sink, |_| sample_mesh());
    assert_eq!(flushed, vec![chunk]);
    let hash_before = world.tree(world_tree).unwrap().dag().hash(node);
    let deltas_before = world.chunk_state(chunk).unwrap().deltas.len();

    let resolutions = world.resolve_reference(target, [1.0, 2.0, 3.0]).unwrap();
    assert_eq!(resolutions, vec![(world_tree, node, Resolution::Resampled)]);
    assert_eq!(
        world
            .placement(world_tree, node)
            .unwrap()
            .current
            .translation,
        [1.5, 2.0, 3.0]
    );
    // No re-evaluation: the subtree hash is unchanged and the chunk is clean.
    assert_eq!(
        world.tree(world_tree).unwrap().dag().hash(node),
        hash_before
    );
    assert_eq!(
        world.chunk_state(chunk).unwrap().deltas.len(),
        deltas_before
    );
    assert!(world.rebuild_dirty(&mut sink, |_| sample_mesh()).is_empty());
    assert_eq!(sink.calls.len(), 1);
}

#[test]
fn a_strong_reference_invalidates_and_dirties_its_chunk() {
    let mut world = World::new();
    let item = world.create_tree(TreeKind::Item, TreeMode::Author);
    spawn_root(&mut world, item, RootOrigin::Author, cube()).unwrap();
    let world_tree = world.world_tree();
    let target = TargetId(1);
    let chunk = ChunkId(8);
    world.offer(Offer {
        target,
        kind: TargetKind::Anchor {
            node: NodeId(0),
            name: "top".to_string(),
        },
        affords: Affordances::of(Affordance::Attachable),
        chunk,
    });
    let node = match apply(
        &mut world,
        Command::Attach {
            tree: world_tree,
            item,
            target,
            anchor: "top".to_string(),
            transform: Transform::at([0.25, 0.0, 0.0]),
            strength: ReferenceStrength::Strong,
        },
    )
    .unwrap()
    {
        CommandOutcome::Attached(node) => node,
        other => panic!("expected Attached, got {other:?}"),
    };
    let mut sink = RecordingSink::default();
    world.rebuild_dirty(&mut sink, |_| sample_mesh());
    let hash_before = world.tree(world_tree).unwrap().dag().hash(node);
    let deltas_before = world.chunk_state(chunk).unwrap().deltas.len();

    let resolutions = world.resolve_reference(target, [1.0, 2.0, 3.0]).unwrap();
    assert_eq!(
        resolutions,
        vec![(world_tree, node, Resolution::Invalidated)]
    );
    assert_ne!(
        world.tree(world_tree).unwrap().dag().hash(node),
        hash_before
    );
    assert_eq!(
        world.chunk_state(chunk).unwrap().deltas.len(),
        deltas_before + 1
    );
    let rebuilt = world.rebuild_dirty(&mut sink, |_| sample_mesh());
    assert_eq!(rebuilt, vec![chunk]);
    assert_eq!(sink.calls, vec![chunk, chunk]);
}

#[test]
fn only_dirty_chunks_call_the_collider_sink() {
    let mut world = World::new();
    let world_tree = world.world_tree();
    let root = spawn_root(&mut world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    let (t1, t2) = (TargetId(1), TargetId(2));
    let (c1, c2) = (ChunkId(1), ChunkId(2));
    world.offer(feature_offer(
        t1,
        root,
        "a",
        Affordances::of(Affordance::Cuttable),
        c1,
    ));
    world.offer(feature_offer(
        t2,
        root,
        "b",
        Affordances::of(Affordance::Cuttable),
        c2,
    ));

    apply(
        &mut world,
        Command::CutRegion {
            tree: world_tree,
            target: t1,
            region: Region {
                size: [1.0, 1.0, 1.0],
            },
        },
    )
    .unwrap();

    let mut sink = RecordingSink::default();
    let rebuilt = world.rebuild_dirty(&mut sink, |_| sample_mesh());
    assert_eq!(rebuilt, vec![c1]);
    assert_eq!(sink.calls, vec![c1]);
    // A second flush finds nothing dirty; the untouched chunk never appears.
    assert!(world.rebuild_dirty(&mut sink, |_| sample_mesh()).is_empty());
    assert_eq!(sink.calls, vec![c1]);
}

#[test]
fn the_journal_keeps_every_command_after_a_fold() {
    let mut world = World::new();
    let world_tree = world.world_tree();
    let root = spawn_root(&mut world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    let target = TargetId(1);
    let chunk = ChunkId(9);
    world.offer(feature_offer(
        target,
        root,
        "wall",
        Affordances::of(Affordance::Cuttable),
        chunk,
    ));

    for _ in 0..FOLD_AFTER {
        apply(
            &mut world,
            Command::CutRegion {
                tree: world_tree,
                target,
                region: Region {
                    size: [1.0, 1.0, 1.0],
                },
            },
        )
        .unwrap();
    }

    let state = world.chunk_state(chunk).unwrap();
    assert!(state.deltas.is_empty());
    assert_eq!(state.base.folded, FOLD_AFTER);
    assert_eq!(world.journal().len(), FOLD_AFTER);
    assert!(
        world
            .journal()
            .iter()
            .all(|cmd| matches!(&cmd.command, Command::CutRegion { .. }))
    );
}
