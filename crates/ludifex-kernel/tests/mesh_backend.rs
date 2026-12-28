#![cfg(feature = "mesh-backend")]

use ludifex_kernel::{GeometryBackend, KernelError, KernelVersion, MeshBackend, MeshShape};
use ludifex_op::{Axis, BoolOp, Primitive};

#[test]
fn a_box_cut_by_a_cylinder_reduces_volume_by_the_expected_fraction() {
    let backend = MeshBackend::new();
    let cube = backend
        .primitive(&Primitive::Box {
            size: [4.0, 4.0, 4.0],
        })
        .unwrap();
    let drill = backend
        .primitive(&Primitive::Cylinder {
            radius: 1.0,
            height: 6.0,
        })
        .unwrap();

    let cube_volume = backend.measure(&cube).volume;
    assert!((cube_volume - 64.0).abs() < 1e-9);

    let cut = backend.boolean(BoolOp::Cut, &cube, &drill).unwrap();
    let volume = backend.measure(&cut).volume;
    let expected = 64.0 - std::f64::consts::PI * 1.0 * 1.0 * 4.0;
    // The cylinder is a 32-gon, so its cross-section is 0.6% under the circle.
    assert!(
        (volume - expected).abs() < 0.2,
        "volume {volume} vs expected {expected}"
    );
}

#[test]
fn a_non_manifold_input_is_refused_by_name() {
    let backend = MeshBackend::new();
    let cube = backend
        .primitive(&Primitive::Box {
            size: [1.0, 1.0, 1.0],
        })
        .unwrap();
    let open = MeshShape::new(
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[0, 1, 2]],
    );

    let err = backend.boolean(BoolOp::Union, &cube, &open).unwrap_err();
    assert_eq!(err, KernelError::NonManifoldInput("boolean".to_string()));
}

#[test]
fn an_unsupported_op_is_refused_by_name() {
    let backend = MeshBackend::new();
    let cube = backend
        .primitive(&Primitive::Box {
            size: [1.0, 1.0, 1.0],
        })
        .unwrap();

    assert_eq!(
        backend.loft(&[cube.clone(), cube.clone()]).unwrap_err(),
        KernelError::BackendUnavailable("loft".to_string())
    );
    assert_eq!(
        backend.shell(&cube, 0.1, &[]).unwrap_err(),
        KernelError::BackendUnavailable("shell".to_string())
    );
    assert_eq!(
        backend.revolve(&cube, &Axis::Y, 1.0).unwrap_err(),
        KernelError::BackendUnavailable("revolve".to_string())
    );
    assert_eq!(
        backend.version(),
        KernelVersion("mesh-backend/boolmesh-0.2.3".to_string())
    );
}
