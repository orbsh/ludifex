use ludifex_world::{
    ChunkId, Command, Envelope, VoxelChunk, apply, decode_envelope, encode_envelope,
    terrain_chunk_from_name, terrain_chunk_name,
};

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

#[test]
fn a_voxel_edit_command_digs_and_places_and_writes_the_journal() {
    let mut world = ludifex_world::World::new();
    let chunk = ChunkId(2);
    let mut voxels = VoxelChunk::new([2, 2, 2]);
    voxels.fill(true);
    world.set_chunk_voxels(chunk, voxels);

    let outcome = apply(
        &mut world,
        Command::SetVoxel {
            chunk,
            at: [1, 1, 1],
            solid: false,
        },
    )
    .unwrap();
    assert_eq!(outcome, ludifex_world::CommandOutcome::VoxelSet(chunk));
    assert!(!world.chunk_voxels(chunk).unwrap().is_solid(1, 1, 1));
    assert_eq!(world.journal().len(), 1);

    let outcome = apply(
        &mut world,
        Command::SetVoxel {
            chunk,
            at: [1, 1, 1],
            solid: true,
        },
    )
    .unwrap();
    assert_eq!(outcome, ludifex_world::CommandOutcome::VoxelSet(chunk));
    assert!(world.chunk_voxels(chunk).unwrap().is_solid(1, 1, 1));
    assert_eq!(world.journal().len(), 2);
    assert!(
        apply(
            &mut world,
            Command::SetVoxel {
                chunk,
                at: [9, 0, 0],
                solid: true,
            },
        )
        .is_err()
    );
}

#[test]
fn a_saved_journal_replays_onto_a_fresh_world_through_okm_store() {
    let dir = tempfile::tempdir().unwrap();
    let chunk = ChunkId(1);
    let mut original = ludifex_world::World::new();
    let mut voxels = VoxelChunk::new([2, 2, 2]);
    voxels.fill(true);
    original.set_chunk_voxels(chunk, voxels.clone());
    let world_tree = original.world_tree();
    apply(
        &mut original,
        Command::SpawnRoot {
            tree: world_tree,
            origin: ludifex_world::RootOrigin::WorldSeed,
            op: ludifex_op::Op::Primitive(ludifex_op::Primitive::Box {
                size: [1.0, 1.0, 1.0],
            }),
        },
    )
    .unwrap();
    apply(
        &mut original,
        Command::SetVoxel {
            chunk,
            at: [0, 1, 0],
            solid: false,
        },
    )
    .unwrap();

    let mut store = ludifex_store::OkmStore::open(dir.path()).unwrap();
    for envelope in original.journal() {
        store.append_command(&encode_envelope(envelope)).unwrap();
    }
    let rows = store.journal().unwrap();
    let envelopes: Vec<Envelope> = rows
        .iter()
        .map(|row| decode_envelope(row.command.as_slice()).unwrap())
        .collect();
    assert_eq!(envelopes.len(), 2);

    let mut fresh = ludifex_world::World::new();
    fresh.set_chunk_voxels(chunk, voxels);
    let replayed = fresh.replay(envelopes).unwrap();
    assert_eq!(replayed, 2);
    assert_eq!(fresh.chunk_voxels(chunk), original.chunk_voxels(chunk));
    assert_eq!(fresh.journal(), original.journal());
}
