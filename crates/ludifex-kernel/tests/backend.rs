use ludifex_kernel::{GeometryBackend, KernelError, KernelVersion, MockBackend};
use ludifex_op::Primitive;

#[test]
fn the_mock_backend_records_one_call_per_primitive() {
    let backend = MockBackend::new();
    let cube = backend
        .primitive(&Primitive::Box {
            size: [1.0, 1.0, 1.0],
        })
        .unwrap();
    let sphere = backend
        .primitive(&Primitive::Sphere { radius: 2.0 })
        .unwrap();

    assert_eq!(cube.tag(), "primitive");
    assert_eq!(sphere.tag(), "primitive");
    assert_eq!(backend.call_count(), 2);
    assert!(backend.calls().iter().all(|call| call.op == "primitive"));
    assert_eq!(backend.version(), KernelVersion("mock/1".to_string()));
}

#[test]
fn a_failing_mock_call_returns_the_backend_error_without_panicking() {
    let backend = MockBackend::new();
    backend.fail_next();
    let err = backend
        .primitive(&Primitive::Cylinder {
            radius: 1.0,
            height: 2.0,
        })
        .unwrap_err();
    assert!(matches!(err, KernelError::Backend(_)));
    assert_eq!(backend.call_count(), 0);

    backend
        .primitive(&Primitive::Sphere { radius: 1.0 })
        .unwrap();
    assert_eq!(backend.call_count(), 1);
}
