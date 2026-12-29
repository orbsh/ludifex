use ludifex_world::{ChunkId, VoxelChunk, World, chunk_from_coords};

#[test]
fn a_ray_finds_the_first_solid_voxel_and_its_face() {
    let mut world = World::new();
    let mut voxels = VoxelChunk::new([2, 2, 2]);
    voxels.fill(true);
    world.set_chunk_voxels(ChunkId(0), voxels);
    let hit = world
        .raycast_voxel([-2.0, 0.5, 0.5], [1.0, 0.0, 0.0], 10.0)
        .expect("ray hits the box");
    assert_eq!(hit.chunk, ChunkId(0));
    assert_eq!(hit.at, [0, 0, 0]);
    assert_eq!(hit.world, [0, 0, 0]);
    assert_eq!(hit.normal, [-1, 0, 0]);
    assert!((hit.point[0]).abs() < 1e-9);
    assert!((hit.point[1] - 0.5).abs() < 1e-9);

    assert!(
        world
            .raycast_voxel([-2.0, 0.5, 0.5], [1.0, 0.0, 0.0], 1.0)
            .is_none()
    );
    assert!(
        world
            .raycast_voxel([-2.0, 5.0, 0.5], [1.0, 0.0, 0.0], 10.0)
            .is_none()
    );
    let adjacent = [
        hit.world[0] + i64::from(hit.normal[0]),
        hit.world[1] + i64::from(hit.normal[1]),
        hit.world[2] + i64::from(hit.normal[2]),
    ];
    assert!(world.voxel_location(adjacent).is_none());
}

#[test]
fn picking_crosses_chunk_boundaries() {
    let mut world = World::new();
    let mut voxels = VoxelChunk::new([16, 4, 16]);
    voxels.set(0, 0, 0, true);
    let chunk1 = chunk_from_coords(1, 0);
    world.set_chunk_voxels(chunk1, voxels);
    let hit = world
        .raycast_voxel([10.0, 0.5, 0.5], [1.0, 0.0, 0.0], 20.0)
        .expect("ray reaches the next chunk");
    assert_eq!(hit.chunk, chunk1);
    assert_eq!(hit.at, [0, 0, 0]);
    assert_eq!(hit.world, [16, 0, 0]);
    assert_eq!(hit.normal, [-1, 0, 0]);
}
