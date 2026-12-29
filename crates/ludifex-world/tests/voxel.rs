use std::collections::BTreeSet;

use ludifex_world::{ChunkId, VoxelChunk, hlod_proxy_mesh, visible_chunks};

#[test]
fn greedy_meshed_chunk_triangle_count_is_bounded_by_visible_faces() {
    let mut chunk = VoxelChunk::new([4, 4, 4]);
    chunk.fill(true);
    let mesh = chunk.greedy_mesh(1.0);
    // Six exposed faces merge to one quad each: 12 triangles, 24 vertices.
    let visible_faces = 6 * 4 * 4;
    assert_eq!(mesh.indices.len(), 12);
    assert_eq!(mesh.positions.len(), 24);
    assert!(mesh.indices.len() <= 2 * visible_faces);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for position in &mesh.positions {
        for axis in 0..3 {
            min[axis] = min[axis].min(position[axis]);
            max[axis] = max[axis].max(position[axis]);
        }
    }
    assert_eq!(min, [0.0, 0.0, 0.0]);
    assert_eq!(max, [4.0, 4.0, 4.0]);

    let empty = VoxelChunk::new([4, 4, 4]);
    assert!(empty.greedy_mesh(1.0).indices.is_empty());
}

#[test]
fn a_chunk_visibility_flood_fill_stops_behind_an_occluder() {
    let origin = ChunkId(0);
    // A wall of occluders at x = 1 spanning the whole radius.
    let occluders: BTreeSet<ChunkId> = (-2i64..=2)
        .map(|z| ChunkId(1u64 | ((z as i32 as u32) as u64) << 32))
        .collect();
    let visible = visible_chunks(origin, 2, &occluders);
    assert!(visible.contains(&ChunkId(0)));
    assert!(
        visible.contains(&ChunkId(1)),
        "the occluder itself is visible"
    );
    assert!(
        !visible.contains(&ChunkId(2)),
        "the chunk behind it is hidden"
    );
}

#[test]
fn an_hlod_proxy_merges_chunk_bounds_into_one_box() {
    let proxy = hlod_proxy_mesh(&[
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        ([2.0, 0.0, 0.0], [4.0, 1.0, 1.0]),
    ]);
    assert_eq!(proxy.indices.len(), 12);
    assert_eq!(proxy.positions.len(), 8);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in &proxy.positions {
        for axis in 0..3 {
            min[axis] = min[axis].min(p[axis]);
            max[axis] = max[axis].max(p[axis]);
        }
    }
    assert_eq!(min, [0.0, 0.0, 0.0]);
    assert_eq!(max, [4.0, 1.0, 1.0]);
}
