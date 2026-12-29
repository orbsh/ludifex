use ludifex_world::{
    Affordance, Affordances, CHUNK_SIZE, ChunkId, Offer, TargetId, TargetKind, World, offset_2d,
};

fn sample_world(kind: TargetKind, chunk: ChunkId) -> (World, TargetId) {
    let mut world = World::new();
    let target = TargetId(1);
    world.offer(Offer {
        target,
        kind,
        affords: Affordances::of(Affordance::Attachable),
        chunk,
    });
    (world, target)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[test]
fn a_sampled_wall_segment_gives_point_normal_tangent() {
    let (world, target) = sample_world(TargetKind::WallSegment, ChunkId(2));
    let sample = world
        .sample_target(target, [0.5, 0.25])
        .expect("wall samples");
    assert_eq!(sample.normal, [1.0, 0.0, 0.0]);
    assert_eq!(sample.tangent, [0.0, 0.0, 1.0]);
    assert!(dot(sample.normal, sample.tangent).abs() < 1e-12);
    // Chunk 2 has origin x = 2 * CHUNK_SIZE; the wall lies on that plane.
    assert!((sample.point[0] - 2.0 * CHUNK_SIZE).abs() < 1e-12);
    // tangent * 0.5 and bitangent * 0.25 from the origin.
    assert!((sample.point[2] - 0.5).abs() < 1e-12);
    assert!((sample.point[1] + 0.25).abs() < 1e-12);

    let (terrain_world, terrain) = sample_world(TargetKind::TerrainChunk, ChunkId(1));
    let ground = terrain_world
        .sample_target(terrain, [0.0, 0.0])
        .expect("terrain samples");
    assert_eq!(ground.normal, [0.0, 1.0, 0.0]);
    assert_eq!(ground.tangent, [1.0, 0.0, 0.0]);
    assert!(world.sample_target(TargetId(99), [0.0, 0.0]).is_none());
}

#[test]
fn a_two_d_offset_stays_on_the_target_plane() {
    let (world, target) = sample_world(TargetKind::WallSegment, ChunkId(3));
    let sample = world
        .sample_target(target, [0.0, 0.0])
        .expect("wall samples");
    let moved = offset_2d(&sample, [0.4, -0.3]);
    let delta = sub(moved, sample.point);
    assert!(
        dot(delta, sample.normal).abs() < 1e-12,
        "offset left the target plane"
    );
    assert!((dot(delta, sample.tangent) - 0.4).abs() < 1e-12);
    assert!((dot(delta, sample.bitangent()) + 0.3).abs() < 1e-12);
}
