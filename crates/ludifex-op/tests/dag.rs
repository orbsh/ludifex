use std::collections::HashSet;

use ludifex_op::{BoolOp, Dag, Decor, Instance, NodeId, Op, OpError, Primitive};

fn cube() -> Op {
    Op::Primitive(Primitive::Box {
        size: [1.0, 1.0, 1.0],
    })
}

#[test]
fn an_op_that_names_a_missing_node_is_refused() {
    let mut dag = Dag::new();
    let missing = NodeId(99);
    let err = dag
        .append(Op::Extrude {
            base: missing,
            distance: 1.0,
        })
        .unwrap_err();
    assert_eq!(err, OpError::MissingInput(missing));

    let err = dag.edit(NodeId(0), cube()).unwrap_err();
    assert_eq!(err, OpError::MissingNode(NodeId(0)));
}

#[test]
fn a_hash_changes_when_any_parameter_in_the_subtree_changes() {
    let mut dag = Dag::new();
    let base = dag.append(cube()).unwrap();
    let extruded = dag
        .append(Op::Extrude {
            base,
            distance: 2.0,
        })
        .unwrap();
    let before = dag.hash(extruded);

    dag.edit(
        extruded,
        Op::Extrude {
            base,
            distance: 3.0,
        },
    )
    .unwrap();
    let after_distance = dag.hash(extruded);
    assert_ne!(before, after_distance);

    dag.edit(
        base,
        Op::Primitive(Primitive::Box {
            size: [2.0, 1.0, 1.0],
        }),
    )
    .unwrap();
    let after_base = dag.hash(extruded);
    assert_ne!(after_distance, after_base);
    assert_ne!(before, after_base);
}

#[test]
fn appending_a_leaf_leaves_every_existing_hash_unchanged() {
    let mut dag = Dag::new();
    let a = dag.append(cube()).unwrap();
    let b = dag
        .append(Op::Extrude {
            base: a,
            distance: 1.0,
        })
        .unwrap();
    let before = [dag.hash(a), dag.hash(b)];

    let c = dag
        .append(Op::Primitive(Primitive::Sphere { radius: 1.0 }))
        .unwrap();
    let _union = dag
        .append(Op::Boolean {
            op: BoolOp::Union,
            a: b,
            b: c,
        })
        .unwrap();

    assert_eq!(before, [dag.hash(a), dag.hash(b)]);
}

#[test]
fn a_two_input_op_hashes_both_inputs_in_order() {
    let mut dag = Dag::new();
    let a = dag.append(cube()).unwrap();
    let b = dag
        .append(Op::Primitive(Primitive::Sphere { radius: 1.0 }))
        .unwrap();

    let ab = dag
        .append(Op::Boolean {
            op: BoolOp::Union,
            a,
            b,
        })
        .unwrap();
    let ba = dag
        .append(Op::Boolean {
            op: BoolOp::Union,
            a: b,
            b: a,
        })
        .unwrap();
    let cut = dag
        .append(Op::Boolean {
            op: BoolOp::Cut,
            a,
            b,
        })
        .unwrap();
    let ab2 = dag
        .append(Op::Boolean {
            op: BoolOp::Union,
            a,
            b,
        })
        .unwrap();
    let loft_ab = dag
        .append(Op::Loft {
            sections: vec![a, b],
        })
        .unwrap();
    let loft_ba = dag
        .append(Op::Loft {
            sections: vec![b, a],
        })
        .unwrap();

    assert_ne!(dag.hash(ab), dag.hash(ba));
    assert_ne!(dag.hash(ab), dag.hash(cut));
    assert_eq!(dag.hash(ab), dag.hash(ab2));
    assert_ne!(dag.hash(loft_ab), dag.hash(loft_ba));
}

#[test]
fn an_edit_reaches_each_ancestor_once_and_no_unrelated_node() {
    let mut dag = Dag::new();
    let x = dag.append(cube()).unwrap();
    let p1 = dag
        .append(Op::Extrude {
            base: x,
            distance: 1.0,
        })
        .unwrap();
    let p2 = dag
        .append(Op::Shell {
            solid: x,
            thickness: 0.1,
            open: vec![],
        })
        .unwrap();
    let root = dag
        .append(Op::Boolean {
            op: BoolOp::Union,
            a: p1,
            b: p2,
        })
        .unwrap();
    let other_base = dag.append(cube()).unwrap();
    let unrelated = dag
        .append(Op::Extrude {
            base: other_base,
            distance: 1.0,
        })
        .unwrap();

    let ancestors = dag.ancestors(x);
    assert_eq!(ancestors.len(), 3);
    assert_eq!(
        ancestors.iter().copied().collect::<HashSet<_>>(),
        HashSet::from([p1, p2, root])
    );
    let position = |id: NodeId| ancestors.iter().position(|a| *a == id).unwrap();
    assert!(position(p1) < position(root));
    assert!(position(p2) < position(root));
    assert!(!ancestors.contains(&unrelated));
    assert_eq!(dag.parents(x).iter().filter(|id| **id == root).count(), 0);

    let unrelated_hash = dag.hash(unrelated);
    let root_hash = dag.hash(root);
    dag.edit(
        x,
        Op::Primitive(Primitive::Box {
            size: [3.0, 1.0, 1.0],
        }),
    )
    .unwrap();
    assert_eq!(dag.hash(unrelated), unrelated_hash);
    assert_ne!(dag.hash(root), root_hash);
}

#[test]
fn a_decoration_is_not_a_shape_input() {
    let mut dag = Dag::new();
    let decor = dag.append(Op::Decor(Decor::Light)).unwrap();
    let solid = dag.append(cube()).unwrap();

    let err = dag
        .append(Op::Extrude {
            base: decor,
            distance: 1.0,
        })
        .unwrap_err();
    assert_eq!(err, OpError::DecorationInput(decor));

    let err = dag
        .edit(
            solid,
            Op::Extrude {
                base: decor,
                distance: 1.0,
            },
        )
        .unwrap_err();
    assert_eq!(err, OpError::DecorationInput(decor));
}

#[test]
fn an_edit_that_would_form_a_cycle_is_refused() {
    let mut dag = Dag::new();
    let leaf = dag.append(cube()).unwrap();
    let middle = dag
        .append(Op::Extrude {
            base: leaf,
            distance: 1.0,
        })
        .unwrap();
    let top = dag
        .append(Op::Offset {
            solid: middle,
            distance: 0.5,
        })
        .unwrap();

    let err = dag
        .edit(
            leaf,
            Op::Extrude {
                base: top,
                distance: 1.0,
            },
        )
        .unwrap_err();
    assert_eq!(
        err,
        OpError::Cycle {
            node: leaf,
            input: top
        }
    );

    let err = dag
        .edit(
            leaf,
            Op::Boolean {
                op: BoolOp::Union,
                a: leaf,
                b: middle,
            },
        )
        .unwrap_err();
    assert_eq!(
        err,
        OpError::Cycle {
            node: leaf,
            input: leaf
        }
    );
}

#[test]
fn removing_a_node_refuses_one_that_others_read_and_frees_a_leaf() {
    let mut dag = Dag::new();
    let base = dag.append(cube()).unwrap();
    let extruded = dag
        .append(Op::Extrude {
            base,
            distance: 1.0,
        })
        .unwrap();
    assert_eq!(dag.remove(base), Err(OpError::HasDependents(base)));
    dag.remove(extruded).unwrap();
    assert!(dag.node(extruded).is_none());
    dag.remove(base).unwrap();
    assert!(dag.node(base).is_none());
}

#[test]
fn an_instance_is_not_a_shape_input() {
    let mut dag = Dag::new();
    let instance = Instance {
        blueprint: 1,
        anchor: "top".to_string(),
        translation: [0.0, 1.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
    };
    let id = dag.append(Op::Instance(instance)).unwrap();
    let err = dag
        .append(Op::Extrude {
            base: id,
            distance: 1.0,
        })
        .unwrap_err();
    assert_eq!(err, OpError::InstanceInput(id));
}
