use ludifex_world::{ChunkId, Command, HeightMap, SculptMode, VegetationKind, World, apply};

fn river_cell_count(map: &HeightMap) -> usize {
    map.river.iter().filter(|level| level.is_finite()).count()
}

#[test]
fn heightmap_chunk_mesh_is_a_grid_with_river_water() {
    let map = HeightMap::dev(7);
    let chunks = map.chunk_ids();
    assert_eq!(chunks.len(), 64, "8x8 chunks for the default dev map");
    let mut water_cells = 0;
    let mut grid_cells = 0;
    for chunk in chunks {
        let mesh = map.chunk_mesh(chunk).expect("chunk mesh");
        assert!(mesh.positions.len() >= 17 * 17);
        assert!(mesh.indices.len() >= 16 * 16 * 2);
        grid_cells += 16 * 16;
        water_cells += (mesh.positions.len() - 17 * 17) / 4;
        assert_eq!(mesh.positions.len(), mesh.colors.len());
    }
    assert_eq!(grid_cells, 128 * 128);
    assert!(
        river_cell_count(&map) > 20,
        "river cells: {}",
        river_cell_count(&map)
    );
    assert_eq!(
        water_cells,
        river_cell_count(&map),
        "every river cell gets one water quad"
    );
    let tiny = map.chunk_mesh(ChunkId(0)).unwrap();
    assert!(
        tiny.indices.len() > 12 * 2,
        "terrain is a grid, not one big cube"
    );
}

#[test]
fn dev_map_has_mountains_rivers_moisture_and_sunlight() {
    let map = HeightMap::dev(11);
    let max_height = map.heights.iter().copied().fold(0.0f32, f32::max);
    let min_height = map.heights.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(max_height > 20.0, "mountain height {max_height}");
    assert!(min_height < 12.0, "valley height {min_height}");
    assert!(river_cell_count(&map) > 20);
    let max_moisture = map.moisture.iter().copied().fold(0.0f32, f32::max);
    let min_moisture = map.moisture.iter().copied().fold(1.0f32, f32::min);
    assert!(max_moisture > 0.8 && min_moisture < 0.4);
    let max_sun = map.sunlight.iter().copied().fold(0.0f32, f32::max);
    let min_sun = map.sunlight.iter().copied().fold(1.0f32, f32::min);
    assert!(max_sun > 0.75 && min_sun < 0.45, "sun {min_sun}..{max_sun}");
    // River surface sits below the surrounding bank on at least most cells.
    let mut lower_than_bank = 0;
    let mut river_total = 0;
    for j in 1..map.cells - 1 {
        for i in 1..map.cells - 1 {
            let idx = j * map.cells + i;
            let level = map.river[idx];
            if !level.is_finite() {
                continue;
            }
            river_total += 1;
            let bank = map.height_at(i as f32 + 2.5, j as f32 + 2.5);
            if level < bank {
                lower_than_bank += 1;
            }
        }
    }
    assert!(
        lower_than_bank * 10 >= river_total * 6,
        "river {} of {} below nearby bank",
        lower_than_bank,
        river_total
    );
}

#[test]
fn vegetation_follows_water_and_sunlight_rules_and_ground_is_grass() {
    let map = HeightMap::dev(9);
    let veg = map.scatter_vegetation();
    assert!(!veg.is_empty());
    assert_eq!(veg, map.scatter_vegetation(), "vegetation is deterministic");

    let mut kinds = std::collections::BTreeSet::new();
    let mut wet_kinds = std::collections::BTreeSet::new();
    for instance in &veg {
        let i = (instance.position[0] / map.cell_size).floor() as usize;
        let j = (instance.position[2] / map.cell_size).floor() as usize;
        let i = i.min(map.cells - 1);
        let j = j.min(map.cells - 1);
        let idx = j * map.cells + i;
        assert!(
            !map.river[idx].is_finite(),
            "no vegetation in the river channel"
        );
        assert!(
            (instance.position[1] - map.height_at(instance.position[0], instance.position[2]))
                .abs()
                < 1e-3,
            "vegetation stands on the terrain"
        );
        kinds.insert(instance.kind);
        if map.moisture[idx] > 0.78 {
            wet_kinds.insert(instance.kind);
            assert!(matches!(
                instance.kind,
                VegetationKind::Reed | VegetationKind::Willow | VegetationKind::Broadleaf
            ));
        }
    }
    assert!(kinds.len() >= 3, "several vegetation types: {kinds:?}");
    assert!(
        wet_kinds.contains(&VegetationKind::Reed),
        "wet river banks get reeds: {wet_kinds:?}"
    );
    assert!(wet_kinds.contains(&VegetationKind::Willow) || wet_kinds.len() >= 2);

    // Ground pigments are grass/meadow/moss only: green always dominates.
    for j in (0..map.cells).step_by(7) {
        for i in (0..map.cells).step_by(7) {
            let color = map.ground_color_at(i as f32 + 0.5, j as f32 + 0.5);
            assert!(color[1] > color[0], "not sand/rock: {color:?}");
            assert!(color[1] > color[2], "not water/rock: {color:?}");
        }
    }
}

#[test]
fn sculpt_modes_raise_lower_flatten_and_raycast() {
    let mut map = HeightMap::dev(3);
    let center = [64.0f32, 64.0f32];
    let before = map.height_at(center[0], center[1]);
    let version = map.version;
    let chunks = map.sculpt(center, 5.0, 2.0, SculptMode::Raise);
    assert!(!chunks.is_empty());
    assert!(!chunks.is_empty());
    let raised = map.height_at(center[0], center[1]);
    assert!(raised > before + 0.5, "raised {before} -> {raised}");
    assert_ne!(map.version, version);
    map.sculpt(center, 5.0, 4.0, SculptMode::Lower);
    assert!(map.height_at(center[0], center[1]) < raised);
    let target = map.height_at(center[0] + 20.0, center[1]);
    map.sculpt(center, 6.0, 1.0, SculptMode::Flatten);
    assert!(
        (map.height_at(center[0], center[1]) - target).abs() < (raised - target).abs().max(0.1),
        "flatten pulls toward centre height"
    );
    let hit = map
        .raycast([64.0, 60.0, 64.0], [0.0, -1.0, 0.0], 100.0)
        .expect("downward ray hits terrain");
    assert!((hit[0] - 64.0).abs() < 1.0 && (hit[2] - 64.0).abs() < 1.0);
}

#[test]
fn a_sculpt_command_journals_and_dirties_chunks() {
    let mut world = World::new();
    world.set_heightmap(HeightMap::dev(5));
    let before = world.heightmap().unwrap().height_at(64.0, 64.0);
    assert!(!world.dirty_chunks().is_empty());
    let _ = world.rebuild_dirty_if(
        &mut NullSink,
        |_| ludifex_kernel::Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        },
        |_| true,
    );
    let outcome = apply(
        &mut world,
        Command::SculptTerrain {
            center: [64.0, 64.0],
            radius: 4.0,
            strength: 1.5,
            mode: SculptMode::Raise,
        },
    )
    .unwrap();
    assert!(
        matches!(outcome, ludifex_world::CommandOutcome::TerrainSculpted(chunks) if !chunks.is_empty())
    );
    assert_eq!(world.journal().len(), 1);
    assert!(
        !world.dirty_chunks().is_empty(),
        "sculpted chunks stay dirty"
    );
    let after = world.heightmap().unwrap().height_at(64.0, 64.0);
    assert!(after > before + 0.4);
}

struct NullSink;
impl ludifex_world::ColliderSink for NullSink {
    fn rebuild(&mut self, _chunk: ChunkId, _mesh: &ludifex_kernel::Mesh) {}
}

#[test]
fn terrain_mesh_triangles_all_face_upward() {
    let map = HeightMap::dev(13);
    for chunk in map.chunk_ids() {
        let mesh = map.chunk_mesh(chunk).unwrap();
        for triangle in &mesh.indices {
            let p0 = mesh.positions[triangle[0] as usize];
            let p1 = mesh.positions[triangle[1] as usize];
            let p2 = mesh.positions[triangle[2] as usize];
            let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let ny = e1[2] * e2[0] - e1[0] * e2[2];
            assert!(
                ny > 1e-6,
                "terrain triangle faces down/back: normal y {ny} on chunk {:?}",
                chunk
            );
        }
    }
}

#[test]
fn terrain_and_water_triangle_pairs_tile_each_cell() {
    let map = HeightMap::dev(13);
    let cells_per_chunk = (16.0 / map.cell_size) as usize;
    for chunk in map.chunk_ids() {
        let mesh = map.chunk_mesh(chunk).unwrap();
        let terrain_pairs = cells_per_chunk * cells_per_chunk;
        assert!(mesh.indices.len() >= terrain_pairs * 2);
        let mut pairs: Vec<[usize; 2]> = (0..terrain_pairs).map(|i| [i * 2, i * 2 + 1]).collect();
        // Remaining indices are water quads, also emitted two triangles per cell.
        let water_start = terrain_pairs * 2;
        let water_pairs = (mesh.indices.len() - water_start) / 2;
        for i in 0..water_pairs {
            pairs.push([water_start + i * 2, water_start + i * 2 + 1]);
        }
        for pair in pairs {
            let a = mesh.indices[pair[0]];
            let b = mesh.indices[pair[1]];
            let mut common = Vec::new();
            for va in a {
                if b.contains(&va) {
                    common.push(va);
                }
            }
            assert_eq!(
                common.len(),
                2,
                "triangle pair shares an edge on chunk {chunk:?}"
            );
            let p = mesh.positions[common[0] as usize];
            let q = mesh.positions[common[1] as usize];
            assert!(
                (p[0] - q[0]).abs() > 1e-6 && (p[2] - q[2]).abs() > 1e-6,
                "triangle pair must share a diagonal, not a grid side (gap/overlap) on chunk {chunk:?}"
            );
            let mut unique: Vec<u32> = a.into_iter().chain(b).collect();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(
                unique.len(),
                4,
                "triangle pair covers four cell corners on chunk {chunk:?}"
            );
        }
    }
}
