use ludifex_blender::{import_gltf, republish_gltf};
use ludifex_op::NodeId;
use ludifex_world::{
    Affordance, Affordances, Anchor, ChunkId, Command, CommandOutcome, Degradation, Offer,
    RootOrigin, TargetId, TargetKind, Transform, TreeKind, TreeMode, World, WorldError, apply,
};

const V1: &[u8] = include_bytes!("../assets/vehicle.gltf");
const V2: &[u8] = include_bytes!("../assets/vehicle-v2.gltf");

fn anchor_offer(target: TargetId, name: &str) -> Offer {
    Offer {
        target,
        kind: TargetKind::Anchor {
            node: NodeId(0),
            name: name.to_string(),
        },
        affords: Affordances::of(Affordance::Attachable),
        chunk: ChunkId(1),
    }
}

fn attach(
    world: &mut World,
    item: ludifex_world::TreeId,
    target: TargetId,
    anchor: &str,
) -> NodeId {
    let tree = world.world_tree();
    match apply(
        world,
        Command::Attach {
            tree,
            item,
            target,
            anchor: anchor.to_string(),
            transform: Transform::at([0.0, 0.0, 0.0]),
            strength: ludifex_world::ReferenceStrength::Weak,
        },
    )
    .unwrap()
    {
        CommandOutcome::Attached(node) => node,
        other => panic!("expected Attached, got {other:?}"),
    }
}

#[test]
fn a_gltf_import_creates_an_import_tree_with_its_anchors() {
    let mut world = World::new();
    let tree = import_gltf(&mut world, V1).unwrap();

    let entry = world.tree(tree).unwrap();
    assert_eq!(entry.kind(), TreeKind::Item);
    assert_eq!(entry.mode(), TreeMode::Author);
    assert_eq!(entry.origin(), Some(RootOrigin::Import));

    let names: Vec<&str> = entry.anchors().map(|anchor| anchor.name.as_str()).collect();
    assert_eq!(names, vec!["muzzle", "seat", "top"]);
    assert_eq!(
        entry.anchor("seat").unwrap().transform.translation,
        [0.0, 1.0, 0.0]
    );
    assert_eq!(
        entry.anchor("muzzle").unwrap().transform,
        Anchor::at("muzzle", [0.0, 0.0, 2.0]).transform
    );
    assert_eq!(
        entry.anchor("top").unwrap().transform.translation,
        [0.5, 0.25, -0.5]
    );
}

#[test]
fn a_republish_keeps_instances_whose_anchor_survived() {
    let mut world = World::new();
    let item = import_gltf(&mut world, V1).unwrap();
    let world_tree = world.world_tree();
    let seat_target = TargetId(1);
    let muzzle_target = TargetId(2);
    world.offer(anchor_offer(seat_target, "seat"));
    world.offer(anchor_offer(muzzle_target, "muzzle"));
    let kept_node = attach(&mut world, item, seat_target, "seat");
    let dropped_node = attach(&mut world, item, muzzle_target, "muzzle");

    let report = republish_gltf(&mut world, item, V2).unwrap();

    assert!(report.kept.contains(&kept_node));
    assert!(
        world
            .tree(world_tree)
            .unwrap()
            .dag()
            .node(kept_node)
            .is_some()
    );
    // The dropped instance is removed and named in the report.
    assert!(
        world
            .tree(world_tree)
            .unwrap()
            .dag()
            .node(dropped_node)
            .is_none()
    );
    let entry = world.tree(item).unwrap();
    assert_eq!(entry.origin(), Some(RootOrigin::Import));
    assert!(entry.anchor("muzzle").is_none());
    assert_eq!(
        entry.anchor("seat").unwrap().transform.translation,
        [0.0, 1.5, 0.0]
    );
}

#[test]
fn a_removed_anchor_produces_a_degradation_record() {
    let mut world = World::new();
    let item = import_gltf(&mut world, V1).unwrap();
    let world_tree = world.world_tree();
    let seat_target = TargetId(1);
    let muzzle_target = TargetId(2);
    world.offer(anchor_offer(seat_target, "seat"));
    world.offer(anchor_offer(muzzle_target, "muzzle"));
    let _kept = attach(&mut world, item, seat_target, "seat");
    let dropped = attach(&mut world, item, muzzle_target, "muzzle");

    let report = republish_gltf(&mut world, item, V2).unwrap();

    assert_eq!(
        report.dropped,
        vec![Degradation::AnchorRemoved {
            tree: world_tree,
            node: dropped,
            anchor: "muzzle".to_string(),
        }]
    );
}

#[test]
fn a_runtime_tree_refuses_a_publish() {
    let mut world = World::new();
    let runtime_item = world.create_tree(TreeKind::Item, TreeMode::Runtime);
    let err = republish_gltf(&mut world, runtime_item, V1).unwrap_err();
    assert!(matches!(
        err,
        ludifex_blender::ImportError::World(WorldError::NotAuthorMode(tree)) if tree == runtime_item
    ));
}
