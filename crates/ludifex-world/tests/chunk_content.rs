use ludifex_world::{ChunkId, VoxelChunk, terrain_chunk_from_name, terrain_chunk_name};

#[test]
fn a_terrain_chunk_name_round_trips() {
    for chunk in [
        ChunkId(0),
        ChunkId(1),
        ChunkId(2),
        ChunkId(0xffff_ffff),
        ChunkId(3 | (7 << 32)),
    ] {
        let name = terrain_chunk_name(chunk);
        assert_eq!(terrain_chunk_from_name(&name), Some(chunk), "{name}");
    }
    assert_eq!(terrain_chunk_name(ChunkId(2)), "terrain/2/0");
    assert_eq!(terrain_chunk_from_name("terrain/2/0"), Some(ChunkId(2)));
    assert_eq!(terrain_chunk_from_name("terrain/x/0"), None);
    assert_eq!(terrain_chunk_from_name("terrain/1/2/3"), None);
    assert_eq!(terrain_chunk_from_name("chunk/1/0"), None);
}

#[test]
fn chunk_voxels_are_world_content_and_unload_keeps_the_journal() {
    let mut world = ludifex_world::World::new();
    let chunk = ChunkId(4);
    let mut voxels = VoxelChunk::new([2, 2, 2]);
    voxels.fill(true);
    world.set_chunk_voxels(chunk, voxels.clone());
    assert_eq!(world.chunk_voxels(chunk), Some(&voxels));
    assert_eq!(world.voxel_chunks().count(), 1);
    assert_eq!(world.journal().len(), 0);
    assert!(world.unload_chunk(chunk));
    assert!(world.chunk_voxels(chunk).is_none());
    assert_eq!(world.journal().len(), 0);
    assert!(!world.unload_chunk(chunk));
}
