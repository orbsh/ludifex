#![cfg(feature = "mesh-backend")]

use ludifex_kernel::{GeometryBackend, MeshBackend, MeshShape};
use ludifex_op::{Axis, Plane, Primitive};

fn square(z: f64) -> MeshShape {
    MeshShape::polygon(vec![
        [-1.0, -1.0, z],
        [1.0, -1.0, z],
        [1.0, 1.0, z],
        [-1.0, 1.0, z],
    ])
    .unwrap()
}

#[test]
fn loft_and_sweep_between_two_squares_both_measure_a_prism() {
    let backend = MeshBackend::new();
    let a = square(0.0);
    let b = square(2.0);
    let loft = backend.loft(&[a.clone(), b]).unwrap();
    assert!((backend.measure(&loft).volume - 8.0).abs() < 1e-6);
    let path = MeshShape::polyline(vec![[0.0, 0.0, 0.0], [0.0, 0.0, 2.0]]);
    let swept = backend.sweep(&a, &path).unwrap();
    assert!((backend.measure(&swept).volume - 8.0).abs() < 1e-6);
}

#[test]
fn a_revolved_square_ring_has_the_expected_annulus_volume() {
    let backend = MeshBackend::new();
    // Profile in XY: x in [1, 2], y in [0, 1]; rotate around Y: annulus area pi*(4-1), height 1.
    let profile = MeshShape::polygon(vec![
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ])
    .unwrap();
    let revolved = backend
        .revolve(&profile, &Axis::Y, std::f64::consts::TAU)
        .unwrap();
    let expected = std::f64::consts::PI * (4.0 - 1.0) * 1.0;
    let volume = backend.measure(&revolved).volume;
    assert!(
        (volume - expected).abs() / expected < 0.01,
        "revolved volume {volume} vs {expected}"
    );
}

#[test]
fn a_section_through_a_box_is_a_closed_loop() {
    let backend = MeshBackend::new();
    let cube = backend
        .primitive(&Primitive::Box {
            size: [4.0, 4.0, 4.0],
        })
        .unwrap();
    let profile = backend
        .section(
            &cube,
            &Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            },
        )
        .unwrap();
    assert!(
        profile.points.len() >= 4,
        "section points: {:?}",
        profile.points
    );
}

#[test]
fn offset_expands_a_box() {
    let backend = MeshBackend::new();
    let cube = backend
        .primitive(&Primitive::Box {
            size: [4.0, 4.0, 4.0],
        })
        .unwrap();
    let bigger = backend.offset(&cube, 0.5).unwrap();
    let volume = backend.measure(&bigger).volume;
    assert!((volume - 125.0).abs() < 1e-4, "offset volume {volume}");
}
