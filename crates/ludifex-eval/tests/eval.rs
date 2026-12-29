use ludifex_eval::{EvalOutput, Evaluator, LodPolicy, Tessellation};
use ludifex_kernel::{Call, KernelVersion, MockBackend, MockShape};
use ludifex_op::{BoolOp, Dag, Decor, Instance, Op, Primitive};

fn cube() -> Op {
    Op::Primitive(Primitive::Box {
        size: [1.0, 1.0, 1.0],
    })
}

fn shape_of(output: EvalOutput<MockShape>) -> MockShape {
    match output {
        EvalOutput::Shape(shape) => (*shape).clone(),
        other => panic!("expected a shape, got {other:?}"),
    }
}

#[test]
fn appending_a_leaf_evaluates_only_the_leaf() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 64);
    let mut dag = Dag::new();

    let base = dag.append(cube()).unwrap();
    let mid = dag
        .append(Op::Extrude {
            base,
            distance: 1.0,
        })
        .unwrap();
    let root = dag
        .append(Op::Offset {
            solid: mid,
            distance: 0.5,
        })
        .unwrap();
    let deep = dag
        .append(Op::Shell {
            solid: root,
            thickness: 0.1,
            open: vec![],
        })
        .unwrap();
    evaluator.eval(&dag, deep).unwrap();
    assert_eq!(backend.call_count(), 4);

    backend.clear_calls();
    let leaf = dag
        .append(Op::Extrude {
            base: deep,
            distance: 2.0,
        })
        .unwrap();
    let shape = shape_of(evaluator.eval(&dag, leaf).unwrap());

    assert_eq!(shape.tag(), "extrude");
    assert_eq!(backend.calls(), vec![Call { op: "extrude" }]);
}

#[test]
fn editing_a_leaf_re_evaluates_the_leaf_and_every_ancestor_once() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 64);
    let mut dag = Dag::new();

    let base = dag.append(cube()).unwrap();
    let mid = dag
        .append(Op::Extrude {
            base,
            distance: 1.0,
        })
        .unwrap();
    let root = dag
        .append(Op::Offset {
            solid: mid,
            distance: 0.5,
        })
        .unwrap();
    evaluator.eval(&dag, root).unwrap();
    assert_eq!(backend.call_count(), 3);

    backend.clear_calls();
    dag.edit(
        base,
        Op::Primitive(Primitive::Box {
            size: [2.0, 1.0, 1.0],
        }),
    )
    .unwrap();
    evaluator.eval(&dag, root).unwrap();

    assert_eq!(backend.call_count(), 3);
    assert_eq!(
        backend.calls(),
        vec![
            Call { op: "primitive" },
            Call { op: "extrude" },
            Call { op: "offset" }
        ]
    );
}

#[test]
fn two_roots_sharing_a_subtree_evaluate_it_once() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 64);
    let mut dag = Dag::new();

    let shared = dag.append(cube()).unwrap();
    let left = dag
        .append(Op::Extrude {
            base: shared,
            distance: 1.0,
        })
        .unwrap();
    let right = dag
        .append(Op::Shell {
            solid: shared,
            thickness: 0.1,
            open: vec![],
        })
        .unwrap();

    evaluator.eval(&dag, left).unwrap();
    assert_eq!(backend.call_count(), 2);

    backend.clear_calls();
    evaluator.eval(&dag, right).unwrap();
    assert_eq!(backend.calls(), vec![Call { op: "shell" }]);

    backend.clear_calls();
    let union = dag
        .append(Op::Boolean {
            op: BoolOp::Union,
            a: left,
            b: right,
        })
        .unwrap();
    evaluator.eval(&dag, union).unwrap();
    assert_eq!(backend.calls(), vec![Call { op: "boolean" }]);

    // A second node with the same op is the same subtree hash: still cached.
    backend.clear_calls();
    let twin = dag.append(cube()).unwrap();
    let twin_extrude = dag
        .append(Op::Extrude {
            base: twin,
            distance: 1.0,
        })
        .unwrap();
    evaluator.eval(&dag, twin_extrude).unwrap();
    assert_eq!(backend.call_count(), 0);
}

#[test]
fn a_kernel_version_change_misses_the_whole_cache() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 64);
    let mut dag = Dag::new();

    let base = dag.append(cube()).unwrap();
    let mid = dag
        .append(Op::Extrude {
            base,
            distance: 1.0,
        })
        .unwrap();
    let root = dag
        .append(Op::Offset {
            solid: mid,
            distance: 0.5,
        })
        .unwrap();
    evaluator.eval(&dag, root).unwrap();
    assert_eq!(backend.call_count(), 3);

    backend.clear_calls();
    backend.set_version(KernelVersion("mock/2".to_string()));
    evaluator.eval(&dag, root).unwrap();
    assert_eq!(backend.call_count(), 3);
}

#[test]
fn a_decoration_node_never_calls_the_backend() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 64);
    let mut dag = Dag::new();

    let decor = dag.append(Op::Decor(Decor::Foliage)).unwrap();
    let output = evaluator.eval(&dag, decor).unwrap();

    assert_eq!(output, EvalOutput::Decor(Decor::Foliage));
    assert_eq!(backend.call_count(), 0);
    assert_eq!(evaluator.cache_len(), 0);
}

#[test]
fn eviction_drops_records_without_changing_answers() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 2);
    let mut dag = Dag::new();

    let base = dag.append(cube()).unwrap();
    let mid = dag
        .append(Op::Extrude {
            base,
            distance: 1.0,
        })
        .unwrap();
    let root = dag
        .append(Op::Offset {
            solid: mid,
            distance: 0.5,
        })
        .unwrap();

    let first = evaluator.eval(&dag, root).unwrap();
    assert_eq!(evaluator.cache_len(), 2);
    let second = evaluator.eval(&dag, root).unwrap();
    assert_eq!(evaluator.cache_len(), 2);
    assert_eq!(first, second);
    assert_eq!(shape_of(first).tag(), "offset");
}

#[test]
fn an_instance_node_never_calls_the_backend() {
    let backend = MockBackend::new();
    let mut evaluator = Evaluator::new(backend.clone(), 16);
    let mut dag = Dag::new();
    let node = dag
        .append(Op::Instance(Instance {
            blueprint: 4,
            anchor: "top".to_string(),
            translation: [0.0, 1.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }))
        .unwrap();

    let output = evaluator.eval(&dag, node).unwrap();
    assert!(matches!(output, EvalOutput::Instance(_)));
    assert_eq!(backend.call_count(), 0);
}

#[test]
fn draft_tessellation_uses_a_coarse_tolerance() {
    let fine = Tessellation::Final(0.01);
    assert_eq!(fine.tolerance(), 0.01);
    assert_eq!(
        Tessellation::Draft.tolerance(),
        Tessellation::DRAFT_TOLERANCE
    );
    assert!(Tessellation::Draft.tolerance() > fine.tolerance());
}

#[test]
fn a_distant_node_lod_uses_the_coarse_tolerance() {
    let policy = LodPolicy::new(32.0, 0.01);
    assert_eq!(policy.tessellation_for(10.0), Tessellation::Final(0.01));
    let far = policy.tessellation_for(64.0);
    assert_eq!(far, Tessellation::Draft);
    assert_eq!(far.tolerance(), Tessellation::DRAFT_TOLERANCE);
    assert!(far.tolerance() > policy.near_tolerance);
}
