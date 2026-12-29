use ludifex_world::terrain_chunk_name;
use ludifex_world::{
    ChunkId, Command, TerrainGenerator, World, apply, chunk_coords, chunk_from_coords,
};

fn column_height(voxels: &ludifex_world::VoxelChunk, x: usize, z: usize) -> usize {
    (0..voxels.dims[1])
        .filter(|&y| voxels.is_solid(x, y, z))
        .count()
}

#[test]
fn terrain_chunks_are_deterministic_continuous_and_seeded() {
    let generator = TerrainGenerator::new(42);
    let chunk0 = ChunkId(0);
    let chunk1 = chunk_from_coords(1, 0);
    assert_eq!(chunk_coords(chunk1), (1, 0));
    assert_eq!(terrain_chunk_name(chunk1), "terrain/1/0");
    let a = generator.chunk(chunk0);
    assert_eq!(
        a,
        generator.chunk(chunk0),
        "same seed and chunk are deterministic"
    );
    let b = generator.chunk(chunk1);
    for z in 0..16i64 {
        // The two boundary columns come from the same world-coordinate height
        // function, so the heightmap is continuous across the chunk edge.
        assert_eq!(
            column_height(&a, 15, z as usize),
            generator.height_at(15, z)
        );
        assert_eq!(column_height(&b, 0, z as usize), generator.height_at(16, z));
    }
    let other = TerrainGenerator::new(43);
    let differs = (0..4).any(|i| {
        let chunk = chunk_from_coords(i, 0);
        generator.chunk(chunk) != other.chunk(chunk)
    });
    assert!(differs, "different seeds produce different terrain");
}

#[test]
fn ensuring_terrain_chunks_keeps_player_edits() {
    let generator = TerrainGenerator::new(7);
    let mut world = World::new();
    let origin = ChunkId(0);
    let generated = generator.ensure_around(&mut world, origin, 1);
    assert_eq!(generated.len(), 9);
    assert_eq!(world.voxel_chunks().count(), 9);
    let chunk = origin;
    let top = column_height(world.chunk_voxels(chunk).unwrap(), 0, 0);
    let y = top.saturating_sub(1) as i32;
    apply(
        &mut world,
        Command::SetVoxel {
            chunk,
            at: [0, y, 0],
            solid: false,
        },
    )
    .unwrap();
    let again = generator.ensure_around(&mut world, origin, 1);
    assert!(again.is_empty(), "existing chunks are not regenerated");
    assert!(
        !world
            .chunk_voxels(chunk)
            .unwrap()
            .is_solid(0, y as usize, 0)
    );
    assert_eq!(world.journal().len(), 1);
}
