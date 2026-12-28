use std::collections::BTreeSet;

use ludifex_op::{NodeId, Op, Primitive};
use ludifex_world::{
    ClientId, Command, CommandOutcome, RootOrigin, TreeKind, TreeMode, World, WorldError,
    WriteDomain, apply, apply_from, spawn_root,
};

fn cube() -> Op {
    Op::Primitive(Primitive::Box {
        size: [1.0, 1.0, 1.0],
    })
}

#[test]
fn a_client_cannot_mutate_a_tree_outside_its_write_domain() {
    let mut world = World::new();
    let tree = world.world_tree();
    spawn_root(&mut world, tree, RootOrigin::WorldSeed, cube()).unwrap();
    let other = world.create_tree(TreeKind::Item, TreeMode::Author);
    let issuer = ClientId(7);
    world.grant_write(WriteDomain {
        owner: issuer,
        trees: BTreeSet::from([tree]),
    });

    let err = apply_from(
        &mut world,
        issuer,
        Command::SpawnRoot {
            tree: other,
            origin: RootOrigin::Author,
            op: cube(),
        },
    )
    .unwrap_err();
    assert_eq!(
        err,
        WorldError::NotYourWriteDomain {
            issuer,
            tree: other
        }
    );
    assert!(world.tree(other).unwrap().dag().nodes().next().is_none());
    assert!(world.journal().is_empty());
}

#[test]
fn an_owner_writes_inside_its_domain() {
    let mut world = World::new();
    let tree = world.world_tree();
    spawn_root(&mut world, tree, RootOrigin::WorldSeed, cube()).unwrap();
    let issuer = ClientId(7);
    let domain = world.grant_write(WriteDomain {
        owner: issuer,
        trees: BTreeSet::from([tree]),
    });
    assert_eq!(domain.0, 0);

    let outcome = apply_from(
        &mut world,
        issuer,
        Command::EditNode {
            tree,
            node: NodeId(0),
            op: cube(),
        },
    )
    .unwrap();
    assert_eq!(outcome, CommandOutcome::Edited(NodeId(0)));
    assert_eq!(world.journal().len(), 1);
    assert_eq!(world.journal()[0].issuer, issuer);
}

#[test]
fn a_local_issuer_has_full_authority() {
    let mut world = World::new();
    let tree = world.world_tree();
    let item = world.create_tree(TreeKind::Item, TreeMode::Author);
    spawn_root(&mut world, tree, RootOrigin::WorldSeed, cube()).unwrap();

    // No write domain grants the local issuer anything; it still writes both trees.
    let outcome = apply(
        &mut world,
        Command::EditNode {
            tree,
            node: NodeId(0),
            op: cube(),
        },
    )
    .unwrap();
    assert_eq!(outcome, CommandOutcome::Edited(NodeId(0)));
    let outcome = apply_from(
        &mut world,
        ClientId::LOCAL,
        Command::SpawnRoot {
            tree: item,
            origin: RootOrigin::Author,
            op: cube(),
        },
    )
    .unwrap();
    assert_eq!(outcome, CommandOutcome::Root(NodeId(0)));
    assert!(
        world
            .journal()
            .iter()
            .all(|envelope| envelope.issuer == ClientId::LOCAL)
    );
}
