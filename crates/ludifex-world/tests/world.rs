use ludifex_op::{BoolOp, NodeId, Op, Primitive};
use ludifex_world::{
    Affordance, Affordances, BlueprintId, Command, CommandOutcome, MaterialId, Offer, Recipe,
    Reference, Region, RootOrigin, SpawnRefusal, TargetId, TargetKind, Transform, TreeKind,
    TreeMode, World, WorldError, apply, consumed_affordance, detach, place_item, spawn_root,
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
