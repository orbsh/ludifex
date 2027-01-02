use avian3d::prelude::Collider;
use bevy::asset::RenderAssetUsages;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::{MouseButton, MouseMotion};
use bevy::mesh::{Mesh as BevyMesh, Mesh3d, PrimitiveTopology};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::*;
use ludifex_bevy::{
    ActionState, CameraMode, CameraRig, CanopyBoard, CanopyPlatform, ChunkLodTier, ChunkStreaming,
    ChunkVisibility, CollisionBox, CollisionCylinder, CollisionRing, CollisionSegment, ControlMode,
    LudifexCamera, LudifexChunk, LudifexEdit, LudifexNode, LudifexObstacles, LudifexPlayer,
    LudifexPlugin, LudifexPreview, LudifexSnapshot, LudifexTool, LudifexWorld, MoveAction,
    PlayerInput, PlayerLocomotion, StreamedChunk, StreamedTerrainChunk,
};
use ludifex_eval::Tessellation;
use ludifex_ext::{PackId, PackManifest, PackVersion, Snapshot, VersionRange};
use ludifex_kernel::{
    Bounds, GeometryBackend, KernelError, KernelVersion, Measure, Mesh, Profile2D,
};
use ludifex_logic::{ChildSpec, LogicHost, ProcessLogicHost, envelope_hex};
use ludifex_op::{Axis, BoolOp, NodeId, Op, Plane, Primitive};
use ludifex_world::{
    Aabb, Affordance, Affordances, ChunkId, ClientId, Command, DecorationKind, Envelope, HeightMap,
    Offer, ReferenceStrength, Region, RootOrigin, Scope, ScopeId, ScopeKind, SculptMode, Tags,
    TargetId, TargetKind, TerrainGenerator, Transform as LudifexTransform, TreeKind, TreeMode,
    VoxelChunk, encode_envelope, spawn_root,
};

#[derive(Clone)]
struct TestBackend;

#[derive(Clone)]
struct TestShape;

fn unavailable(op: &str) -> KernelError {
    KernelError::BackendUnavailable(op.to_string())
}

impl GeometryBackend for TestBackend {
    type Shape = TestShape;

    fn version(&self) -> KernelVersion {
        KernelVersion("test/1".to_string())
    }

    fn primitive(&self, _p: &Primitive) -> Result<TestShape, KernelError> {
        Ok(TestShape)
    }

    fn boolean(
        &self,
        _op: BoolOp,
        _a: &TestShape,
        _b: &TestShape,
    ) -> Result<TestShape, KernelError> {
        Ok(TestShape)
    }

    fn extrude(&self, _base: &TestShape, _distance: f64) -> Result<TestShape, KernelError> {
        Err(unavailable("extrude"))
    }

    fn revolve(
        &self,
        _profile: &TestShape,
        _axis: &Axis,
        _angle: f64,
    ) -> Result<TestShape, KernelError> {
        Err(unavailable("revolve"))
    }

    fn sweep(&self, _profile: &TestShape, _path: &TestShape) -> Result<TestShape, KernelError> {
        Err(unavailable("sweep"))
    }

    fn loft(&self, _sections: &[TestShape]) -> Result<TestShape, KernelError> {
        Err(unavailable("loft"))
    }

    fn shell(
        &self,
        _solid: &TestShape,
        _thickness: f64,
        _open: &[String],
    ) -> Result<TestShape, KernelError> {
        Err(unavailable("shell"))
    }

    fn offset(&self, _solid: &TestShape, _distance: f64) -> Result<TestShape, KernelError> {
        Err(unavailable("offset"))
    }

    fn section(&self, _solid: &TestShape, _plane: &Plane) -> Result<Profile2D, KernelError> {
        Err(unavailable("section"))
    }

    fn measure(&self, _shape: &TestShape) -> Measure {
        Measure {
            bounds: Bounds {
                min: [0.0, 0.0, 0.0],
                max: [1.0, 1.0, 1.0],
            },
            volume: 1.0,
            area: 6.0,
            centroid: [0.5, 0.5, 0.5],
        }
    }

    fn tessellate(&self, _shape: &TestShape, _tolerance: f64) -> Result<Mesh, KernelError> {
        Ok(Mesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            indices: vec![[0, 1, 2]],
        })
    }
}

fn cube() -> Op {
    Op::Primitive(Primitive::Box {
        size: [1.0, 1.0, 1.0],
    })
}

#[test]
fn an_edit_swaps_one_mesh_and_rebuilds_one_chunk_collider() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));

    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    let target = TargetId(1);
    let dirty_chunk = ChunkId(1);
    let clean_chunk = ChunkId(2);
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        let world = &mut resource.0;
        let root = spawn_root(world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
        world.offer(Offer {
            target,
            kind: TargetKind::Feature {
                node: root,
                name: "wall".to_string(),
            },
            affords: Affordances::of(Affordance::Cuttable),
            chunk: dirty_chunk,
        });
    }

    let chunk_entity = app
        .world_mut()
        .spawn(LudifexChunk { chunk: dirty_chunk })
        .id();
    let clean_entity = app
        .world_mut()
        .spawn(LudifexChunk { chunk: clean_chunk })
        .id();

    let old_mesh = app
        .world_mut()
        .resource_mut::<Assets<BevyMesh>>()
        .add(BevyMesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        ));
    let old_material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial::default());

    // Root is node 0; the cut appends the cutter box (1) and the Cut node (2).
    let cut_node = NodeId(2);
    let node_entity = app
        .world_mut()
        .spawn((
            LudifexNode {
                tree: world_tree,
                node: cut_node,
            },
            Mesh3d(old_mesh.clone()),
            MeshMaterial3d(old_material.clone()),
        ))
        .id();

    app.world_mut().write_message(LudifexEdit {
        command: Command::CutRegion {
            tree: world_tree,
            target,
            region: Region {
                size: [1.0, 1.0, 1.0],
            },
        },
        tree: world_tree,
        node: cut_node,
    });

    for _ in 0..2000 {
        app.update();
        if app
            .world()
            .get::<Mesh3d>(node_entity)
            .is_some_and(|mesh| mesh.0 != old_mesh)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    {
        let world = &app.world().resource::<LudifexWorld>().0;
        assert!(
            world
                .tree(world_tree)
                .unwrap()
                .dag()
                .node(cut_node)
                .is_some()
        );
        assert_eq!(world.chunk_state(dirty_chunk).unwrap().deltas.len(), 1);
        assert!(world.chunk_state(clean_chunk).is_none());
    }

    let swapped = app
        .world()
        .get::<Mesh3d>(node_entity)
        .expect("mesh swapped");
    assert_ne!(swapped.0, old_mesh);
    let material = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(node_entity)
        .expect("material swapped");
    assert_ne!(material.0, old_material);

    assert!(app.world().get::<Collider>(chunk_entity).is_some());
    assert!(app.world().get::<Collider>(clean_entity).is_none());
}

#[test]
fn a_decoration_child_has_no_collider() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));

    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    let target = TargetId(1);
    let chunk = ChunkId(3);
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        let world = &mut resource.0;
        let root = spawn_root(world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
        world.offer(Offer {
            target,
            kind: TargetKind::Anchor {
                node: root,
                name: "top".to_string(),
            },
            affords: Affordances::of(Affordance::Attachable),
            chunk,
        });
    }

    // Root is node 0; the Decorate command appends the decoration as node 1.
    let decor_node = NodeId(1);
    let node_entity = app
        .world_mut()
        .spawn(LudifexNode {
            tree: world_tree,
            node: decor_node,
        })
        .id();

    app.world_mut().write_message(LudifexEdit {
        command: Command::Decorate {
            tree: world_tree,
            target,
            anchor: "top".to_string(),
            kind: DecorationKind::Light,
        },
        tree: world_tree,
        node: decor_node,
    });
    app.update();

    let children = app
        .world()
        .entity(node_entity)
        .get::<Children>()
        .expect("the decoration spawned a child entity");
    let child = children.iter().next().expect("one decoration child");
    assert!(app.world().get::<Transform>(child).is_some());
    assert!(app.world().get::<Collider>(child).is_none());
}

const PACK_HOST: PackVersion = PackVersion::new(1, 2, 0);

fn pack_manifest(id: &str) -> PackManifest {
    PackManifest {
        id: PackId::new(id),
        version: PackVersion::new(1, 0, 0),
        source: "workshop".to_string(),
        compat: VersionRange::new(PackVersion::new(1, 0, 0), PackVersion::new(1, 99, 0)),
    }
}

fn frame(envelope: &Envelope) -> Vec<u8> {
    let wire = encode_envelope(envelope);
    let mut out = (wire.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&wire);
    out
}

fn emitting_wat(frames: &[u8]) -> String {
    let data: String = frames.iter().map(|byte| format!("\\{byte:02x}")).collect();
    format!(
        r#"(module
  (import "ludifex" "snapshot" (func $snapshot (param i32 i32) (result i32)))
  (import "ludifex" "emit" (func $emit (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{data}")
  (func (export "tick") (param i64)
    (drop (call $snapshot (i32.const 512) (i32.const 256)))
    (drop (call $emit (i32.const 0) (i32.const {len}))))
)"#,
        len = frames.len(),
    )
}

#[test]
fn an_extension_command_emitted_in_tick_n_lands_in_the_same_chain() {
    let envelope = Envelope {
        issuer: ClientId(5),
        command: Command::AddScope {
            scope: Scope {
                kind: ScopeKind::Domain,
                volume: Aabb::new([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
                tags: Tags::new(),
                modules: Vec::new(),
            },
        },
    };
    let batch = frame(&envelope);
    let mut host = LogicHost::new();
    host.add(
        &pack_manifest("emitter"),
        emitting_wat(&batch).as_bytes(),
        &PACK_HOST,
        false,
    )
    .unwrap();

    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend).with_logic(host));
    app.world_mut().run_schedule(FixedUpdate);

    let snapshot = app.world().resource::<Snapshot<LudifexSnapshot>>();
    assert_eq!(snapshot.tick(), 1);
    assert_eq!(snapshot.get().journal_len, 1);
    let world = &app.world().resource::<LudifexWorld>().0;
    assert!(world.scope(ScopeId(0)).is_some());
    assert_eq!(world.journal().len(), 1);
    assert_eq!(world.journal()[0].issuer, ClientId(5));
}

fn preview_entities(app: &mut App) -> Vec<Entity> {
    app.world_mut()
        .query_filtered::<Entity, With<LudifexPreview>>()
        .iter(app.world())
        .collect()
}

fn resized_cube() -> Op {
    Op::Primitive(Primitive::Box {
        size: [2.0, 2.0, 2.0],
    })
}

#[test]
fn a_preview_evaluates_and_writes_no_command_or_journal_row() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        spawn_root(&mut resource.0, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    }
    let before = app
        .world()
        .resource::<LudifexWorld>()
        .0
        .tree(world_tree)
        .unwrap()
        .dag()
        .node(NodeId(0))
        .unwrap()
        .hash();

    app.world_mut().write_message(LudifexPreview {
        tree: world_tree,
        command: Command::EditNode {
            tree: world_tree,
            node: NodeId(0),
            op: resized_cube(),
        },
        tolerance: Tessellation::Draft,
    });
    app.update();

    let previews = preview_entities(&mut app);
    assert_eq!(previews.len(), 1);
    assert!(app.world().get::<Mesh3d>(previews[0]).is_some());
    {
        let world = &app.world().resource::<LudifexWorld>().0;
        assert!(world.journal().is_empty());
        assert_eq!(
            world
                .tree(world_tree)
                .unwrap()
                .dag()
                .node(NodeId(0))
                .unwrap()
                .hash(),
            before
        );
    }
}

#[test]
fn a_preview_entity_has_no_collider() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        spawn_root(&mut resource.0, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    }

    app.world_mut().write_message(LudifexPreview {
        tree: world_tree,
        command: Command::EditNode {
            tree: world_tree,
            node: NodeId(0),
            op: resized_cube(),
        },
        tolerance: Tessellation::Draft,
    });
    app.update();

    let previews = preview_entities(&mut app);
    assert_eq!(previews.len(), 1);
    assert!(app.world().get::<Mesh3d>(previews[0]).is_some());
    assert!(app.world().get::<Collider>(previews[0]).is_none());
    assert!(app.world().get::<LudifexNode>(previews[0]).is_none());
}

#[test]
fn a_settled_drag_commits_one_command_and_drops_the_preview() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        spawn_root(&mut resource.0, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
    }
    let old_mesh = app
        .world_mut()
        .resource_mut::<Assets<BevyMesh>>()
        .add(BevyMesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        ));
    let old_material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial::default());
    let node_entity = app
        .world_mut()
        .spawn((
            LudifexNode {
                tree: world_tree,
                node: NodeId(0),
            },
            Mesh3d(old_mesh.clone()),
            MeshMaterial3d(old_material.clone()),
        ))
        .id();
    let command = Command::EditNode {
        tree: world_tree,
        node: NodeId(0),
        op: resized_cube(),
    };

    app.world_mut().write_message(LudifexPreview {
        tree: world_tree,
        command: command.clone(),
        tolerance: Tessellation::Draft,
    });
    app.update();
    assert_eq!(preview_entities(&mut app).len(), 1);
    assert!(
        app.world()
            .resource::<LudifexWorld>()
            .0
            .journal()
            .is_empty()
    );

    app.world_mut().write_message(LudifexEdit {
        command,
        tree: world_tree,
        node: NodeId(0),
    });
    for _ in 0..2000 {
        app.update();
        if app
            .world()
            .get::<Mesh3d>(node_entity)
            .is_some_and(|mesh| mesh.0 != old_mesh)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    assert!(preview_entities(&mut app).is_empty());
    let world = &app.world().resource::<LudifexWorld>().0;
    assert_eq!(world.journal().len(), 1);
    assert_eq!(
        world.journal()[0].command,
        Command::EditNode {
            tree: world_tree,
            node: NodeId(0),
            op: resized_cube(),
        }
    );
    let swapped = app
        .world()
        .get::<Mesh3d>(node_entity)
        .expect("final mesh swapped");
    assert_ne!(swapped.0, old_mesh);
}

fn wall_occluders() -> std::collections::BTreeSet<ChunkId> {
    (-2i64..=2)
        .map(|z| ChunkId(1u64 | ((z as i32 as u32) as u64) << 32))
        .collect()
}

#[test]
fn a_measured_visibility_pass_skips_hidden_chunks_without_changing_the_journal() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let visible_chunk = app
        .world_mut()
        .spawn((LudifexChunk { chunk: ChunkId(1) }, Visibility::Inherited))
        .id();
    let hidden_chunk = app
        .world_mut()
        .spawn((LudifexChunk { chunk: ChunkId(2) }, Visibility::Inherited))
        .id();
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 2;
        view.max_distance = 1024.0;
        view.occluders = wall_occluders();
    }
    let before = app.world().resource::<LudifexWorld>().0.journal().len();
    app.update();

    let view = app.world().resource::<ChunkVisibility>();
    assert_eq!(view.checked, 2);
    assert!(view.visible.contains(&ChunkId(1)));
    assert!(!view.visible.contains(&ChunkId(2)));
    assert_eq!(
        app.world().get::<Visibility>(visible_chunk),
        Some(&Visibility::Inherited)
    );
    assert_eq!(
        app.world().get::<Visibility>(hidden_chunk),
        Some(&Visibility::Hidden)
    );
    assert_eq!(
        app.world().resource::<LudifexWorld>().0.journal().len(),
        before,
        "visibility culling never writes the journal"
    );
}

#[test]
fn a_chunk_beyond_the_view_distance_is_hidden() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    for chunk in [0u64, 1, 2] {
        app.world_mut().spawn((
            LudifexChunk {
                chunk: ChunkId(chunk),
            },
            Visibility::Inherited,
        ));
    }
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 5;
        view.max_distance = 30.0;
    }
    app.update();
    let view = app.world().resource::<ChunkVisibility>();
    assert!(view.visible.contains(&ChunkId(0)));
    assert!(view.visible.contains(&ChunkId(1)));
    assert!(!view.visible.contains(&ChunkId(2)));
}

#[test]
fn a_culled_chunk_collider_is_not_rebuilt() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    let target = TargetId(1);
    let hidden_chunk = ChunkId(2);
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        let world = &mut resource.0;
        let root = spawn_root(world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
        world.offer(Offer {
            target,
            kind: TargetKind::Anchor {
                node: root,
                name: "top".to_string(),
            },
            affords: Affordances::of(Affordance::Cuttable),
            chunk: hidden_chunk,
        });
    }
    let chunk_entity = app
        .world_mut()
        .spawn((
            LudifexChunk {
                chunk: hidden_chunk,
            },
            Visibility::Inherited,
        ))
        .id();
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 1;
        view.max_distance = 1024.0;
    }

    app.world_mut().write_message(LudifexEdit {
        command: Command::CutRegion {
            tree: world_tree,
            target,
            region: Region {
                size: [1.0, 1.0, 1.0],
            },
        },
        tree: world_tree,
        node: NodeId(2),
    });
    for _ in 0..2000 {
        app.update();
        let mut query = app.world_mut().query::<(&LudifexNode, &Mesh3d)>();
        if query
            .iter(app.world())
            .any(|(node, _)| node.tree == world_tree && node.node == NodeId(2))
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    assert_eq!(
        app.world().get::<Visibility>(chunk_entity),
        Some(&Visibility::Hidden)
    );
    assert!(
        app.world().get::<Collider>(chunk_entity).is_none(),
        "a culled chunk skips its collider rebuild"
    );
}

#[test]
fn equal_subtrees_share_one_mesh_handle() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let (tree_a, tree_b) = {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        (
            resource.0.create_tree(TreeKind::Item, TreeMode::Author),
            resource.0.create_tree(TreeKind::Item, TreeMode::Author),
        )
    };
    for tree in [tree_a, tree_b] {
        app.world_mut().write_message(LudifexEdit {
            command: Command::SpawnRoot {
                tree,
                origin: RootOrigin::Author,
                op: cube(),
            },
            tree,
            node: NodeId(0),
        });
    }
    for _ in 0..2000 {
        app.update();
        let mut query = app.world_mut().query::<(&LudifexNode, &Mesh3d)>();
        if query.iter(app.world()).count() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let handles: Vec<Handle<BevyMesh>> = {
        let mut query = app.world_mut().query::<(&LudifexNode, &Mesh3d)>();
        query
            .iter(app.world())
            .map(|(_, mesh)| mesh.0.clone())
            .collect()
    };
    assert_eq!(handles.len(), 2);
    assert_eq!(
        handles[0], handles[1],
        "equal subtrees share one mesh handle"
    );
    assert_eq!(
        app.world().resource::<Assets<BevyMesh>>().len(),
        1,
        "one mesh asset for the shared subtree"
    );
}

fn staircase_chunk() -> VoxelChunk {
    let mut voxels = VoxelChunk::new([4, 4, 4]);
    voxels.set(0, 0, 0, true);
    voxels.set(1, 0, 0, true);
    voxels.set(1, 1, 0, true);
    voxels.set(2, 1, 0, true);
    voxels.set(2, 2, 0, true);
    voxels
}

fn triangle_count(mesh: &BevyMesh) -> usize {
    mesh.indices().map_or(0, |indices| indices.len() / 3)
}

#[test]
fn streaming_spawns_greedy_chunk_meshes_around_the_camera() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let chunk = ChunkId(0);
    {
        let mut world = app.world_mut().resource_mut::<LudifexWorld>();
        let mut voxels = VoxelChunk::new([2, 2, 2]);
        voxels.fill(true);
        world.0.set_chunk_voxels(chunk, voxels);
    }
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 4;
        view.max_distance = 1024.0;
    }
    app.update();
    app.update();

    let mut query = app
        .world_mut()
        .query::<(&StreamedChunk, &Mesh3d, &LudifexChunk)>();
    let entries: Vec<_> = query
        .iter(app.world())
        .map(|(streamed, mesh, marker)| (*streamed, mesh.0.clone(), *marker))
        .collect();
    assert_eq!(entries.len(), 1);
    let (streamed, handle, marker) = &entries[0];
    assert_eq!(streamed.chunk, chunk);
    assert_eq!(marker.chunk, chunk);
    assert_eq!(streamed.tier, ChunkLodTier::Full);
    let meshes = app.world().resource::<Assets<BevyMesh>>();
    let mesh = meshes.get(handle).expect("chunk mesh asset");
    assert_eq!(triangle_count(mesh), 12, "a solid box merges to six quads");
    assert!(
        mesh.attribute(BevyMesh::ATTRIBUTE_NORMAL).is_some(),
        "normals are present"
    );
    assert!(
        mesh.attribute(BevyMesh::ATTRIBUTE_COLOR).is_some(),
        "terrain vertex colours are present"
    );
    let mut collider_query = app.world_mut().query::<(&StreamedChunk, &Collider)>();
    assert!(
        collider_query
            .iter(app.world())
            .any(|(s, _)| s.chunk == chunk),
        "a visible streamed chunk gets a collider"
    );
}

#[test]
fn a_far_chunk_switches_to_its_hlod_proxy() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    for chunk in [ChunkId(0), ChunkId(1)] {
        let mut world = app.world_mut().resource_mut::<LudifexWorld>();
        world.0.set_chunk_voxels(chunk, staircase_chunk());
    }
    {
        let mut streaming = app.world_mut().resource_mut::<ChunkStreaming>();
        streaming.load_radius_chunks = 4;
        streaming.lod_distance = 20.0;
        streaming.unload_distance = 100.0;
    }
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 4;
        view.max_distance = 1024.0;
    }
    app.update();
    app.update();

    let mut tiers = std::collections::BTreeMap::new();
    let mut full_triangles = 0;
    let mut proxy_triangles = 0;
    {
        let mut query = app.world_mut().query::<(&StreamedChunk, &Mesh3d)>();
        let entries: Vec<_> = query
            .iter(app.world())
            .map(|(streamed, mesh)| (streamed.chunk, streamed.tier, mesh.0.clone()))
            .collect();
        let meshes = app.world().resource::<Assets<BevyMesh>>();
        for (chunk, tier, handle) in entries {
            tiers.insert(chunk, tier);
            let count = triangle_count(meshes.get(&handle).expect("mesh asset"));
            match tier {
                ChunkLodTier::Full => full_triangles = count,
                ChunkLodTier::Proxy => proxy_triangles = count,
            }
        }
    }
    assert_eq!(tiers.get(&ChunkId(0)), Some(&ChunkLodTier::Full));
    assert_eq!(tiers.get(&ChunkId(1)), Some(&ChunkLodTier::Proxy));
    assert!(
        full_triangles > 12,
        "full staircase has more than a box: {full_triangles}"
    );
    assert_eq!(proxy_triangles, 12, "the HLOD proxy is one merged box");
}

#[test]
fn streaming_unloads_entities_outside_the_view_distance() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let chunk = ChunkId(0);
    {
        let mut world = app.world_mut().resource_mut::<LudifexWorld>();
        world.0.set_chunk_voxels(chunk, staircase_chunk());
    }
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 4;
        view.max_distance = 1024.0;
    }
    app.update();
    app.update();
    {
        let mut query = app.world_mut().query::<&StreamedChunk>();
        assert_eq!(query.iter(app.world()).count(), 1);
    }
    app.world_mut()
        .resource_mut::<ChunkStreaming>()
        .unload_distance = 1.0;
    app.update();
    {
        let mut query = app.world_mut().query::<&StreamedChunk>();
        assert_eq!(
            query.iter(app.world()).count(),
            0,
            "distant chunk entity unloaded"
        );
    }
    assert!(
        app.world()
            .resource::<LudifexWorld>()
            .0
            .chunk_voxels(chunk)
            .is_some(),
        "streaming unload keeps the world's voxels"
    );
}

#[test]
fn a_hidden_voxel_chunk_skips_its_collider_rebuild() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let chunk = ChunkId(0);
    {
        let mut world = app.world_mut().resource_mut::<LudifexWorld>();
        let mut voxels = VoxelChunk::new([2, 2, 2]);
        voxels.fill(true);
        world.0.set_chunk_voxels(chunk, voxels);
    }
    app.world_mut()
        .resource_mut::<ChunkStreaming>()
        .unload_distance = 1024.0;
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 4;
        view.max_distance = 1.0;
    }
    app.update();
    app.update();
    let mut visibility_query = app.world_mut().query::<(&StreamedChunk, &Visibility)>();
    let hidden: Vec<_> = visibility_query
        .iter(app.world())
        .filter(|(streamed, _)| streamed.chunk == chunk)
        .map(|(_, visibility)| *visibility)
        .collect();
    assert_eq!(hidden, vec![Visibility::Hidden]);
    let mut collider_query = app.world_mut().query::<(&StreamedChunk, &Collider)>();
    assert_eq!(collider_query.iter(app.world()).count(), 0);
}

#[test]
fn a_player_input_moves_the_camera_and_updates_the_chunk_view() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.insert_resource(ButtonInput::<KeyCode>::default());
    let player = app
        .world_mut()
        .spawn((Transform::default(), LudifexPlayer::default()))
        .id();
    stream_step(
        &mut app,
        1.0,
        vec![ludifex_bevy::vocabulary::Command::MoveIntent {
            axis: [0.0, 0.0, 1.0],
        }],
    );
    let transform = app.world().get::<Transform>(player).unwrap();
    assert!(
        (transform.translation - Vec3::new(0.0, 0.0, -8.0)).length() < 1e-4,
        "forward moves along -Z at speed 8: {:?}",
        transform.translation
    );
    assert_eq!(
        app.world().resource::<ChunkVisibility>().origin,
        Some([0.0, 0.0, -8.0])
    );

    stream_step(
        &mut app,
        0.1,
        vec![ludifex_bevy::vocabulary::Command::Look { delta: [0.0, 10.0] }],
    );
    assert!(
        app.world().get::<LudifexPlayer>(player).unwrap().pitch < 1.56,
        "pitch is clamped near 89 degrees"
    );
}

#[test]
fn a_voxel_tool_digs_a_voxel_and_refreshes_the_chunk() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let chunk = ChunkId(0);
    {
        let mut world = app.world_mut().resource_mut::<LudifexWorld>();
        let mut voxels = VoxelChunk::new([2, 2, 2]);
        voxels.fill(true);
        world.0.set_chunk_voxels(chunk, voxels);
    }
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 4;
        view.max_distance = 1024.0;
    }
    app.update();
    app.update();
    let before = {
        let mut query = app.world_mut().query::<&StreamedChunk>();
        query
            .iter(app.world())
            .find(|streamed| streamed.chunk == chunk)
            .map(|streamed| streamed.version)
            .expect("streamed chunk exists")
    };
    app.world_mut().write_message(LudifexTool::Voxel {
        chunk,
        at: [0, 0, 0],
        solid: false,
    });
    app.update();
    app.update();
    let world = &app.world().resource::<LudifexWorld>().0;
    assert!(!world.chunk_voxels(chunk).unwrap().is_solid(0, 0, 0));
    assert_eq!(world.journal().len(), 1);
    let after = {
        let mut query = app.world_mut().query::<&StreamedChunk>();
        query
            .iter(app.world())
            .find(|streamed| streamed.chunk == chunk)
            .map(|streamed| streamed.version)
            .expect("streamed chunk exists")
    };
    assert_ne!(
        before, after,
        "the streamed mesh version changes after a voxel edit"
    );
}

#[test]
fn a_cut_tool_applies_a_cut_and_evaluates_the_cut_node() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let world_tree = app.world().resource::<LudifexWorld>().0.world_tree();
    let target = TargetId(1);
    {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        let world = &mut resource.0;
        let root = spawn_root(world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
        world.offer(Offer {
            target,
            kind: TargetKind::Anchor {
                node: root,
                name: "top".to_string(),
            },
            affords: Affordances::of(Affordance::Cuttable),
            chunk: ChunkId(0),
        });
    }
    app.world_mut().write_message(LudifexTool::Cut {
        tree: world_tree,
        target,
        region: Region {
            size: [1.0, 1.0, 1.0],
        },
    });
    for _ in 0..2000 {
        app.update();
        let mut query = app.world_mut().query::<(&LudifexNode, &Mesh3d)>();
        if query
            .iter(app.world())
            .any(|(node, _)| node.tree == world_tree && node.node == NodeId(2))
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let world = &app.world().resource::<LudifexWorld>().0;
    assert_eq!(world.journal().len(), 1);
    assert!(
        world
            .tree(world_tree)
            .unwrap()
            .dag()
            .node(NodeId(2))
            .is_some()
    );
    let mut query = app.world_mut().query::<(&LudifexNode, &Mesh3d)>();
    assert!(
        query
            .iter(app.world())
            .any(|(node, _)| node.tree == world_tree && node.node == NodeId(2))
    );
}

#[test]
fn a_place_tool_attaches_an_item_at_an_anchor() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let (world_tree, item_tree, target) = {
        let mut resource = app.world_mut().resource_mut::<LudifexWorld>();
        let world = &mut resource.0;
        let world_tree = world.world_tree();
        let item_tree = world.create_tree(TreeKind::Item, TreeMode::Author);
        spawn_root(world, item_tree, RootOrigin::Author, cube()).unwrap();
        let root = spawn_root(world, world_tree, RootOrigin::WorldSeed, cube()).unwrap();
        let target = TargetId(1);
        world.offer(Offer {
            target,
            kind: TargetKind::Anchor {
                node: root,
                name: "top".to_string(),
            },
            affords: Affordances::of(Affordance::Attachable),
            chunk: ChunkId(0),
        });
        (world_tree, item_tree, target)
    };
    app.world_mut().write_message(LudifexTool::Place {
        tree: world_tree,
        item: item_tree,
        target,
        anchor: "top".to_string(),
        transform: LudifexTransform::at([1.0, 2.0, 3.0]),
        strength: ReferenceStrength::Strong,
    });
    app.update();
    let world = &app.world().resource::<LudifexWorld>().0;
    assert_eq!(world.journal().len(), 1);
    let placement = world
        .placement(world_tree, NodeId(1))
        .expect("placement record");
    assert_eq!(placement.target, target);
    assert_eq!(placement.anchor, "top");
}

#[test]
fn terrain_generation_streams_chunks_around_the_camera() {
    let generator = TerrainGenerator::new(11);
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend).with_terrain(generator));
    {
        let mut streaming = app.world_mut().resource_mut::<ChunkStreaming>();
        streaming.load_radius_chunks = 1;
        streaming.lod_distance = 1024.0;
        streaming.unload_distance = 1024.0;
    }
    {
        let mut view = app.world_mut().resource_mut::<ChunkVisibility>();
        view.origin = Some([0.0, 0.0, 0.0]);
        view.radius_chunks = 1;
        view.max_distance = 1024.0;
    }
    app.update();
    app.update();
    app.update();

    {
        let world = &app.world().resource::<LudifexWorld>().0;
        assert_eq!(world.voxel_chunks().count(), 9);
        assert!(world.chunk_voxels(ChunkId(0)).is_some());
    }
    let mut query = app.world_mut().query::<(&StreamedChunk, &Mesh3d)>();
    let streamed: Vec<_> = query
        .iter(app.world())
        .map(|(chunk, mesh)| (chunk.chunk, mesh.0.clone()))
        .collect();
    assert_eq!(streamed.len(), 9);
    let meshes = app.world().resource::<Assets<BevyMesh>>();
    assert!(
        streamed.iter().any(|(chunk, handle)| *chunk == ChunkId(0)
            && triangle_count(meshes.get(handle).expect("mesh")) > 0),
        "generated terrain chunk has a mesh"
    );

    // A voxel dig is not overwritten by the next terrain pass.
    let height = generator.height_at(0, 0);
    let y = height.saturating_sub(1) as i32;
    app.world_mut().write_message(LudifexTool::Voxel {
        chunk: ChunkId(0),
        at: [0, y, 0],
        solid: false,
    });
    app.update();
    app.update();
    {
        let world = &app.world().resource::<LudifexWorld>().0;
        assert!(
            !world
                .chunk_voxels(ChunkId(0))
                .unwrap()
                .is_solid(0, y as usize, 0)
        );
        assert_eq!(world.voxel_chunks().count(), 9);
    }
}

#[test]
fn keyboard_and_mouse_drive_the_player() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let player = app
        .world_mut()
        .spawn((Transform::default(), LudifexPlayer::default()))
        .id();
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    // Update collects raw input; the fixed tick runs the stream (with a
    // one-second step override so the walk distance is easy to assert) and
    // the next Update drains the bridge into PlayerInput/Transform.
    app.update();
    app.insert_resource(ludifex_bevy::stream::StreamStepDt(1.0));
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    let input = app.world().resource::<PlayerInput>();
    assert_eq!(input.move_axis, [0.0, 0.0, 1.0]);
    assert!(input.forward_pressed, "edge survives extra fixed ticks");
    let transform = app.world().get::<Transform>(player).unwrap();
    assert!(
        (transform.translation - Vec3::new(0.0, 0.0, -8.0)).length() < 1e-4,
        "W moves forward along -Z: {:?}",
        transform.translation
    );

    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(50.0, 0.0),
    });
    app.update();
    app.insert_resource(ludifex_bevy::stream::StreamStepDt(0.1));
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert_eq!(
        app.world().resource::<PlayerInput>().look_delta,
        [-0.1, 0.0]
    );
    let player = app.world().get::<LudifexPlayer>(player).unwrap();
    assert!(
        (player.yaw + 0.1).abs() < 1e-4,
        "mouse right turns right (decreases yaw), got yaw {}",
        player.yaw
    );
}

#[test]
fn vertical_look_responds_and_invert_y_flips_the_sign() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(0.0, 50.0),
    });
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert!(
        (app.world().resource::<PlayerInput>().look_delta[1] + 0.1).abs() < 1e-4,
        "natural look: positive delta.y is mouse-down and lowers the view (-pitch), got {:?}",
        app.world().resource::<PlayerInput>().look_delta
    );
    app.world_mut().resource_mut::<LudifexCamera>().invert_y = true;
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(0.0, 50.0),
    });
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert!(
        (app.world().resource::<PlayerInput>().look_delta[1] - 0.1).abs() < 1e-4,
        "invert_y flips the vertical look sign, got {:?}",
        app.world().resource::<PlayerInput>().look_delta
    );
}

#[test]
fn obstacles_block_cylinders_and_the_fence_ring() {
    let mut obstacles = LudifexObstacles::default();
    obstacles.cylinders.push(CollisionCylinder {
        center: [4.0, 0.0],
        radius: 0.5,
        bottom: 0.0,
        top: 2.0,
    });
    obstacles.rings.push(CollisionRing {
        center: [0.0, 0.0],
        radius: 10.0,
        half_thickness: 0.14,
        bottom: 0.0,
        top: 1.35,
        gap_center: None,
        gap_half: 0.0,
    });
    // Walking into the cylinder stops at the combined radius.
    let hit = obstacles.resolve([3.0, 0.0], [3.9, 0.0], 0.0, 0.32, 1.7);
    assert!((hit[0] - 3.18).abs() < 1e-3, "cylinder stop: {hit:?}");
    // Walking outward from the centre stops at the inside of the fence ring.
    let inside = obstacles.resolve([9.0, 0.0], [10.5, 0.0], 0.0, 0.32, 1.7);
    assert!(inside[0] <= 9.54 + 1e-3, "fence stop: {inside:?}");
    // Flying above the fence top passes over it.
    let above = obstacles.resolve([9.0, 0.0], [10.5, 0.0], 2.0, 0.32, 1.7);
    assert!((above[0] - 10.5).abs() < 1e-3, "above fence: {above:?}");

    // Built wall segments and house boxes also block the player.
    obstacles.built_segments.push(CollisionSegment {
        a: [-2.0, 5.0],
        b: [2.0, 5.0],
        radius: 0.5,
        bottom: 0.0,
        top: 3.0,
    });
    let blocked = obstacles.resolve([0.0, 4.0], [0.0, 4.9], 0.0, 0.32, 1.7);
    assert!(blocked[1] <= 4.2 + 1e-3, "wall segment stop: {blocked:?}");
    obstacles.built_boxes.push(CollisionBox {
        center: [8.0, 8.0],
        half: [1.5, 1.0],
        rotation: 0.0,
        bottom: 0.0,
        top: 3.0,
    });
    let house = obstacles.resolve([8.0, 6.0], [8.0, 6.9], 0.0, 0.32, 1.7);
    assert!(house[1] <= 6.7 + 1e-3, "house box stop: {house:?}");
}

#[test]
fn mouse_click_digs_and_places_voxels() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let chunk = ChunkId(0);
    {
        let mut world = app.world_mut().resource_mut::<LudifexWorld>();
        let mut voxels = VoxelChunk::new([2, 2, 2]);
        voxels.fill(true);
        world.0.set_chunk_voxels(chunk, voxels);
    }
    app.world_mut().spawn((
        Transform::from_xyz(-2.0, 0.5, 0.5)
            .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
        LudifexPlayer {
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            speed: 8.0,
        },
    ));
    app.insert_resource(ButtonInput::<MouseButton>::default());
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    {
        let world = &app.world().resource::<LudifexWorld>().0;
        assert!(!world.chunk_voxels(chunk).unwrap().is_solid(0, 0, 0));
        assert_eq!(world.journal().len(), 1);
    }

    {
        let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        buttons.clear();
        buttons.press(MouseButton::Right);
    }
    app.update();
    {
        let world = &app.world().resource::<LudifexWorld>().0;
        assert!(world.chunk_voxels(chunk).unwrap().is_solid(0, 0, 0));
        assert_eq!(world.journal().len(), 2);
    }
}

#[test]
fn heightmap_terrain_streams_as_grid_meshes_with_colliders() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.world_mut()
        .resource_mut::<LudifexWorld>()
        .0
        .set_heightmap(HeightMap::dev(3));
    // Terrain meshes are generated asynchronously on the compute task pool;
    // poll frames until all 64 chunks have arrived.
    for _ in 0..2000 {
        app.update();
        let count = app
            .world_mut()
            .query::<&StreamedTerrainChunk>()
            .iter(app.world())
            .count();
        if count == 64 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let mut query = app.world_mut().query::<(&StreamedTerrainChunk, &Mesh3d)>();
    let entries: Vec<_> = query
        .iter(app.world())
        .map(|(streamed, mesh)| (streamed.chunk, mesh.0.clone()))
        .collect();
    assert_eq!(entries.len(), 64, "8x8 heightfield chunks streamed");
    let meshes = app.world().resource::<Assets<BevyMesh>>();
    let (chunk, handle) = entries
        .iter()
        .find(|(chunk, _)| *chunk == ChunkId(0))
        .expect("chunk 0 streamed");
    let mesh = meshes.get(handle).expect("terrain mesh");
    assert!(
        triangle_count(mesh) >= 512,
        "heightfield grid mesh, not a cube: {} triangles",
        triangle_count(mesh)
    );
    assert!(mesh.attribute(BevyMesh::ATTRIBUTE_NORMAL).is_some());
    assert!(mesh.attribute(BevyMesh::ATTRIBUTE_COLOR).is_some());
    let _ = chunk;
    let mut colliders = app
        .world_mut()
        .query::<(&StreamedTerrainChunk, &Collider)>();
    assert!(
        colliders.iter(app.world()).count() > 0,
        "visible terrain chunks receive trimesh colliders"
    );
}

#[test]
fn roam_mode_clamps_the_camera_to_terrain_height() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.world_mut()
        .resource_mut::<LudifexWorld>()
        .0
        .set_heightmap(HeightMap::new_flat(128, 1.0, 10.0));
    app.insert_resource(ButtonInput::<KeyCode>::default());
    let player = app
        .world_mut()
        .spawn((
            Transform::from_xyz(64.0, 30.0, 64.0),
            LudifexPlayer {
                yaw: 0.0,
                pitch: 0.0,
                speed: 6.0,
            },
        ))
        .id();
    stream_step(
        &mut app,
        1.0,
        vec![ludifex_bevy::vocabulary::Command::MoveIntent {
            axis: [0.0, 0.0, 1.0],
        }],
    );
    let transform = app.world().get::<Transform>(player).unwrap();
    assert!((transform.translation.z - 58.0).abs() < 1e-3);
    assert!(
        (transform.translation.y - 11.7).abs() < 1e-3,
        "roam eye height 10 + 1.7, got {}",
        transform.translation.y
    );
    assert_eq!(
        app.world().resource::<LudifexCamera>().mode,
        CameraMode::Roam
    );
    assert!(app.world().resource::<ChunkVisibility>().origin.unwrap()[1] > 11.0);

    app.world_mut().resource_mut::<LudifexCamera>().mode = CameraMode::Fly;
    stream_step(
        &mut app,
        1.0,
        vec![ludifex_bevy::vocabulary::Command::MoveIntent {
            axis: [0.0, 1.0, 0.0],
        }],
    );
    let transform = app.world().get::<Transform>(player).unwrap();
    assert!(
        transform.translation.y > 17.0,
        "fly mode moves vertically: {}",
        transform.translation.y
    );
}

#[test]
fn a_sculpt_tool_raises_terrain_and_refreshes_chunk_meshes() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.world_mut()
        .resource_mut::<LudifexWorld>()
        .0
        .set_heightmap(HeightMap::dev(4));
    app.update();
    app.update();
    let before = app
        .world()
        .resource::<LudifexWorld>()
        .0
        .heightmap()
        .unwrap()
        .height_at(64.0, 64.0);
    let version = app
        .world()
        .resource::<LudifexWorld>()
        .0
        .heightmap()
        .unwrap()
        .version;
    app.world_mut().write_message(LudifexTool::Sculpt {
        center: [64.0, 64.0],
        radius: 4.0,
        strength: 1.5,
        mode: SculptMode::Raise,
    });
    app.update();
    app.update();
    {
        let world = &app.world().resource::<LudifexWorld>().0;
        let map = world.heightmap().unwrap();
        assert!(map.height_at(64.0, 64.0) > before + 0.4);
        assert_ne!(map.version, version);
        assert_eq!(world.journal().len(), 1);
    }
    for _ in 0..2000 {
        app.update();
        let mut query = app.world_mut().query::<&StreamedTerrainChunk>();
        let all_new = query
            .iter(app.world())
            .all(|streamed| streamed.version != version)
            && query.iter(app.world()).count() > 0;
        if all_new {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let mut query = app.world_mut().query::<&StreamedTerrainChunk>();
    assert!(
        query
            .iter(app.world())
            .all(|streamed| streamed.version != version),
        "streamed terrain chunk meshes refresh after sculpting"
    );
}

const CHILD_GUEST: &str = r#"
import json, os, sys
hex_cmd = os.environ.get("LUDIFEX_TEST_CMD", "")
for line in sys.stdin:
    msg = json.loads(line)
    if msg.get("type") == "initialize":
        print(json.dumps({"type": "hello", "name": msg.get("name")}), flush=True)
    elif msg.get("type") == "call":
        print(json.dumps({"type": "result", "id": msg.get("id"), "result": {"commands": [hex_cmd]}}), flush=True)
"#;

#[test]
fn a_child_logic_extension_command_lands_in_the_same_tick_chain() {
    let envelope = Envelope {
        issuer: ClientId(7),
        command: Command::AddScope {
            scope: Scope {
                kind: ScopeKind::Domain,
                volume: Aabb::new([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
                tags: Tags::new(),
                modules: Vec::new(),
            },
        },
    };
    let mut host = ProcessLogicHost::new();
    host.add(
        &ChildSpec::new(
            "py-emitter",
            [
                "python3".to_string(),
                "-c".to_string(),
                CHILD_GUEST.to_string(),
            ],
        )
        .with_env("LUDIFEX_TEST_CMD", envelope_hex(&envelope)),
    )
    .unwrap();
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend).with_process_logic(host));
    app.world_mut().run_schedule(FixedUpdate);
    let world = &app.world().resource::<LudifexWorld>().0;
    assert!(world.scope(ScopeId(0)).is_some());
    assert_eq!(world.journal().len(), 1);
    assert_eq!(world.journal()[0].issuer, ClientId(7));
}

#[test]
fn captured_input_zeroes_player_movement() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.insert_resource(ludifex_bevy::LudifexInputCapture(true));
    app.insert_resource(ButtonInput::<KeyCode>::default());
    let player = app
        .world_mut()
        .spawn((
            Transform::from_xyz(0.0, 0.0, 0.0),
            LudifexPlayer {
                yaw: 0.0,
                pitch: 0.0,
                speed: 8.0,
            },
        ))
        .id();
    {
        let mut input = app.world_mut().resource_mut::<PlayerInput>();
        input.move_axis = [0.0, 0.0, 1.0];
        input.delta_seconds = 1.0;
    }
    // The fixed-tick stream projects the captured input as zero; the Update
    // commit overwrites the injected axis before locomotion runs.
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert_eq!(app.world().resource::<PlayerInput>().move_axis, [0.0; 3]);
    let transform = app.world().get::<Transform>(player).unwrap();
    assert!(transform.translation.length() < 1e-6);
}

#[test]
fn stream_bridge_mirrors_airborne_attack_into_action_state() {
    let (mut app, _player) = movement_app();
    // Jump through the stream: the locomotion operator enters Air.
    tick(&mut app, 0.05, |input| input.jump_pressed = true);
    assert_eq!(action(&app), MoveAction::Air);
    // Attack while airborne enters the flying kick.
    tick(&mut app, 0.05, |input| input.attack_pressed = true);
    assert_eq!(
        app.world().resource::<ludifex_bevy::LudifexAction>().state,
        ActionState::FlyingKick
    );
    // A wheel step during the flying kick enters the spin kick; the stats
    // operator grants rage through the same bridge.
    tick(&mut app, 0.05, |input| input.wheel_steps = 1.0);
    assert_eq!(
        app.world().resource::<ludifex_bevy::LudifexAction>().state,
        ActionState::SpinKick
    );
    assert_eq!(
        app.world().resource::<ludifex_bevy::LudifexStats>().rage,
        10.0
    );
    // Landing resets the action through the grounded observation.
    for _ in 0..40 {
        tick(&mut app, 0.05, |_| {});
        if app.world().resource::<PlayerLocomotion>().grounded {
            break;
        }
    }
    // One more tick propagates the grounded observation into the action operator.
    tick(&mut app, 0.05, |_| {});
    assert_eq!(
        app.world().resource::<ludifex_bevy::LudifexAction>().state,
        ActionState::Idle
    );
}

#[test]
fn pointer_observations_flow_through_stream_bridge_into_selection_and_move_orders() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.insert_resource(ButtonInput::<KeyCode>::default());
    {
        let mut characters = app
            .world_mut()
            .resource_mut::<ludifex_bevy::LudifexCharacters>();
        characters.characters.push(ludifex_bevy::CharacterInfo {
            id: 0,
            name: "hero".to_string(),
            protagonist: true,
            can_fly: false,
        });
        characters.characters.push(ludifex_bevy::CharacterInfo {
            id: 1,
            name: "ally".to_string(),
            protagonist: false,
            can_fly: false,
        });
    }
    app.world_mut()
        .resource_mut::<ludifex_bevy::LudifexModes>()
        .set_main(ludifex_bevy::MainMode::Observer)
        .unwrap();
    app.world_mut()
        .resource_mut::<ludifex_bevy::LudifexModes>()
        .set_observer_lock(false);
    app.update();
    assert_eq!(
        app.world()
            .resource::<ludifex_bevy::LudifexCamera>()
            .control,
        ControlMode::Command
    );
    {
        let mut queue = app
            .world_mut()
            .resource_mut::<ludifex_bevy::stream::RawInputQueue>();
        queue
            .0
            .push_back(ludifex_bevy::vocabulary::RawInput::Pointer(
                ludifex_bevy::vocabulary::PointerObservation::BoxSelect {
                    ids: vec![0, 1],
                    additive: false,
                },
            ));
    }
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert_eq!(
        app.world()
            .resource::<ludifex_bevy::LudifexConsole>()
            .selected_characters,
        vec![0, 1]
    );
    {
        let mut queue = app
            .world_mut()
            .resource_mut::<ludifex_bevy::stream::RawInputQueue>();
        queue
            .0
            .push_back(ludifex_bevy::vocabulary::RawInput::Pointer(
                ludifex_bevy::vocabulary::PointerObservation::Click {
                    target: None,
                    ground: Some([70.0, 64.0]),
                    additive: false,
                },
            ));
    }
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert_eq!(
        app.world().resource::<ludifex_bevy::ClickMoveTarget>().0,
        Some([70.0, 64.0])
    );
    assert_eq!(
        app.world()
            .resource::<ludifex_bevy::CharacterMoveOrders>()
            .orders
            .get(&1),
        Some(&[70.0, 64.0])
    );
}

#[test]
fn move_order_operator_finishes_on_arrival_through_the_bridge() {
    use ludifex_bevy::vocabulary::Command;
    let (mut app, player) = movement_app();
    app.world_mut()
        .resource_mut::<ludifex_bevy::LudifexModes>()
        .set_main(ludifex_bevy::MainMode::Observer)
        .unwrap();
    app.update();
    stream_step(
        &mut app,
        0.5,
        vec![Command::MoveTo {
            key: ludifex_bevy::vocabulary::StreamKey::Character(0),
            point: [67.0, 64.0],
        }],
    );
    assert_eq!(
        app.world().resource::<ludifex_bevy::ClickMoveTarget>().0,
        Some([67.0, 64.0])
    );
    let mut arrived = false;
    for _ in 0..30 {
        stream_step(&mut app, 0.1, vec![]);
        if app
            .world()
            .resource::<ludifex_bevy::ClickMoveTarget>()
            .0
            .is_none()
        {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "order must finish on arrival");
    let position = player_pos(&app, player);
    assert!((position.x - 67.0).abs() < 0.3, "{position:?}");
}

#[test]
fn click_move_order_walks_the_protagonist_under_rts_control() {
    use ludifex_bevy::vocabulary::{Command, StreamKey};
    let (mut app, player) = movement_app();
    app.world_mut()
        .resource_mut::<ludifex_bevy::LudifexModes>()
        .set_main(ludifex_bevy::MainMode::Observer)
        .unwrap();
    app.update();
    let camera = *app.world().resource::<LudifexCamera>();
    assert_eq!(camera.control, ControlMode::Command);
    assert_eq!(camera.rig, CameraRig::TopDown);
    stream_step(
        &mut app,
        1.0,
        vec![Command::MoveTo {
            key: StreamKey::Character(0),
            point: [67.0, 64.0],
        }],
    );
    let position = player_pos(&app, player);
    // RTS control ignores WASD and walks toward the click target instead.
    assert!(position.x > 66.0, "{position:?}");
    assert!((position.z - 64.0).abs() < 0.05, "{position:?}");
    assert!(
        app.world()
            .resource::<ludifex_bevy::ClickMoveTarget>()
            .0
            .is_some()
    );
    // Switching back to ARPG keeps the order and the character keeps walking.
    stream_step(
        &mut app,
        0.0,
        vec![Command::MoveTo {
            key: StreamKey::Character(0),
            point: [74.0, 64.0],
        }],
    );
    app.world_mut()
        .resource_mut::<ludifex_bevy::LudifexModes>()
        .set_main(ludifex_bevy::MainMode::Embodied)
        .unwrap();
    app.update();
    let before = player_pos(&app, player);
    stream_step(&mut app, 1.0, vec![]);
    let after = player_pos(&app, player);
    assert_eq!(
        app.world().resource::<LudifexCamera>().control,
        ControlMode::Embodied
    );
    assert!(after.x > before.x + 0.5, "{before:?} -> {after:?}");
    assert!(
        app.world()
            .resource::<ludifex_bevy::ClickMoveTarget>()
            .0
            .is_some()
    );
    // Mouse look (or a synthetic motion delta from the cursor grab change)
    // does not cancel the order.
    stream_step(&mut app, 0.1, vec![Command::Look { delta: [0.3, -0.1] }]);
    assert!(
        app.world()
            .resource::<ludifex_bevy::ClickMoveTarget>()
            .0
            .is_some()
    );
    // Manual movement input in ARPG cancels the order.
    stream_step(
        &mut app,
        0.1,
        vec![Command::MoveIntent {
            axis: [0.0, 0.0, 1.0],
        }],
    );
    assert!(
        app.world()
            .resource::<ludifex_bevy::ClickMoveTarget>()
            .0
            .is_none()
    );
    // Re-issue the order and let it finish.
    stream_step(
        &mut app,
        0.1,
        vec![Command::MoveTo {
            key: StreamKey::Character(0),
            point: [74.0, 64.0],
        }],
    );
    for _ in 0..25 {
        stream_step(&mut app, 0.1, vec![]);
    }
    let position = player_pos(&app, player);
    assert!((position.x - 74.0).abs() < 0.3, "{position:?}");
    assert!(
        app.world()
            .resource::<ludifex_bevy::ClickMoveTarget>()
            .0
            .is_none()
    );
}

fn movement_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.world_mut()
        .resource_mut::<LudifexWorld>()
        .0
        .set_heightmap(HeightMap::new_flat(128, 1.0, 10.0));
    app.world_mut()
        .resource_mut::<ludifex_bevy::LudifexCharacters>()
        .characters
        .push(ludifex_bevy::CharacterInfo {
            id: 0,
            name: "hero".to_string(),
            protagonist: true,
            can_fly: false,
        });
    let player = app
        .world_mut()
        .spawn((
            Transform::from_xyz(64.0, 11.7, 64.0),
            LudifexPlayer {
                yaw: 0.0,
                pitch: 0.0,
                speed: 3.2,
            },
        ))
        .id();
    (app, player)
}

fn stream_step(app: &mut App, dt: f32, commands: Vec<ludifex_bevy::vocabulary::Command>) {
    if app.world().get_resource::<ButtonInput<KeyCode>>().is_none() {
        app.insert_resource(ButtonInput::<KeyCode>::default());
    }
    app.insert_resource(ludifex_bevy::stream::StreamStepDt(dt));
    {
        let mut queue = app
            .world_mut()
            .resource_mut::<ludifex_bevy::stream::CommandInputQueue>();
        queue.0.extend(commands);
    }
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
}

fn tick(app: &mut App, dt: f32, configure: impl FnOnce(&mut PlayerInput)) {
    use ludifex_bevy::vocabulary::Command;
    let mut input = PlayerInput {
        delta_seconds: dt,
        ..default()
    };
    configure(&mut input);
    let mut commands = vec![
        Command::MoveIntent {
            axis: input.move_axis,
        },
        Command::Look {
            delta: input.look_delta,
        },
        Command::Jump {
            pressed: input.jump_pressed,
            held: input.jump_held,
        },
        Command::Crouch {
            pressed: input.crouch_pressed,
            held: input.crouch_held,
        },
        Command::Steer {
            steps: input.wheel_steps,
        },
    ];
    if input.forward_pressed {
        commands.push(Command::ForwardPressed);
    }
    if input.left_pressed {
        commands.push(Command::LeftPressed);
    }
    if input.right_pressed {
        commands.push(Command::RightPressed);
    }
    if input.attack_pressed {
        commands.push(Command::Attack);
    }
    stream_step(app, dt, commands);
}

fn action(app: &App) -> MoveAction {
    app.world().resource::<PlayerLocomotion>().action
}

fn player_pos(app: &App, player: Entity) -> Vec3 {
    app.world().get::<Transform>(player).unwrap().translation
}

#[test]
fn buffered_actions_cover_dash_run_side_step_crouch_crawl_and_slide() {
    let (mut app, player) = movement_app();
    // Default walk: base speed 3.2 m/s.
    tick(&mut app, 0.1, |input| input.move_axis = [0.0, 0.0, 1.0]);
    assert_eq!(action(&app), MoveAction::Walk);
    let z = player_pos(&app, player).z;
    assert!((z - (64.0 - 0.32)).abs() < 1e-3, "walk step: {z}");

    // Double-tap forward -> dash, holding forward -> run, release -> walk.
    let (mut app, _) = movement_app();
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.forward_pressed = true;
    });
    tick(&mut app, 0.05, |_| {});
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.forward_pressed = true;
    });
    assert_eq!(action(&app), MoveAction::Dash);
    for _ in 0..4 {
        tick(&mut app, 0.05, |input| input.move_axis = [0.0, 0.0, 1.0]);
    }
    assert_eq!(action(&app), MoveAction::Run);
    tick(&mut app, 0.05, |_| {});
    assert_eq!(action(&app), MoveAction::Walk);

    // Lateral double-tap -> side-step to the left.
    let (mut app, player) = movement_app();
    tick(&mut app, 0.02, |input| {
        input.move_axis = [-1.0, 0.0, 0.0];
        input.left_pressed = true;
    });
    tick(&mut app, 0.05, |_| {});
    tick(&mut app, 0.02, |input| {
        input.move_axis = [-1.0, 0.0, 0.0];
        input.left_pressed = true;
    });
    assert_eq!(action(&app), MoveAction::SideStep);
    let x_before = player_pos(&app, player).x;
    tick(&mut app, 0.05, |input| input.move_axis = [-1.0, 0.0, 0.0]);
    assert!(
        player_pos(&app, player).x < x_before - 0.2,
        "side-step moves left"
    );

    // Shift crouch, double-shift crawl toggle.
    let (mut app, _) = movement_app();
    tick(&mut app, 0.05, |input| {
        input.crouch_pressed = true;
        input.crouch_held = true;
    });
    assert_eq!(action(&app), MoveAction::Crouch);
    assert!(app.world().resource::<PlayerLocomotion>().eye_height < 1.3);
    tick(&mut app, 0.05, |_| {});
    assert_eq!(action(&app), MoveAction::Walk);
    // Let the first tap expire before starting the double-tap pair.
    tick(&mut app, 0.4, |_| {});
    tick(&mut app, 0.02, |input| {
        input.crouch_pressed = true;
        input.crouch_held = true;
    });
    tick(&mut app, 0.05, |_| {});
    tick(&mut app, 0.02, |input| {
        input.crouch_pressed = true;
        input.crouch_held = true;
    });
    assert_eq!(action(&app), MoveAction::Crawl);
    assert!(app.world().resource::<PlayerLocomotion>().crawl_toggled);
    tick(&mut app, 0.05, |_| {});
    assert_eq!(action(&app), MoveAction::Crawl, "crawl stays latched");

    // Run then crouch -> slide.
    let (mut app, _) = movement_app();
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.forward_pressed = true;
    });
    tick(&mut app, 0.05, |_| {});
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.forward_pressed = true;
    });
    for _ in 0..4 {
        tick(&mut app, 0.05, |input| input.move_axis = [0.0, 0.0, 1.0]);
    }
    assert_eq!(action(&app), MoveAction::Run);
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.crouch_pressed = true;
        input.crouch_held = true;
    });
    assert_eq!(action(&app), MoveAction::Slide);
    assert!(app.world().resource::<PlayerLocomotion>().eye_height < 1.1);
}

#[test]
fn jump_long_jump_and_air_jump() {
    let (mut app, _) = movement_app();
    tick(&mut app, 0.02, |input| input.jump_pressed = true);
    assert_eq!(action(&app), MoveAction::Air);
    let loco = app.world().resource::<PlayerLocomotion>();
    assert_eq!(loco.jumps_used, 1);
    assert!(loco.vertical_velocity > 4.5 && loco.vertical_velocity < 5.2);
    tick(&mut app, 0.02, |input| input.jump_pressed = true);
    let loco = app.world().resource::<PlayerLocomotion>();
    assert_eq!(loco.jumps_used, 2, "air jump consumes the second jump");
    assert!(loco.vertical_velocity > 4.0, "air jump resets upward speed");

    // Long jump: running jump gets a stronger vertical impulse.
    let (mut app, _) = movement_app();
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.forward_pressed = true;
    });
    tick(&mut app, 0.05, |_| {});
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.forward_pressed = true;
    });
    for _ in 0..4 {
        tick(&mut app, 0.05, |input| input.move_axis = [0.0, 0.0, 1.0]);
    }
    assert_eq!(action(&app), MoveAction::Run);
    tick(&mut app, 0.02, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.jump_pressed = true;
    });
    let loco = app.world().resource::<PlayerLocomotion>();
    assert_eq!(loco.action, MoveAction::Air);
    assert!(
        loco.vertical_velocity > 5.5,
        "long jump impulse: {}",
        loco.vertical_velocity
    );
}

#[test]
fn buildings_block_but_are_not_climbable_and_trees_climb() {
    let mut obstacles = LudifexObstacles::default();
    obstacles.built_segments.push(CollisionSegment {
        a: [-5.0, 0.0],
        b: [5.0, 0.0],
        radius: 0.075,
        bottom: 0.0,
        top: 3.0,
    });
    let from_negative = obstacles.resolve([0.0, -2.0], [0.0, 2.0], 0.0, 0.32, 1.7);
    assert!(
        (from_negative[1] + 0.395).abs() < 1e-2,
        "blocked on the approaching side: {from_negative:?}"
    );
    let from_positive = obstacles.resolve([0.0, 2.0], [0.0, -2.0], 0.0, 0.32, 1.7);
    assert!(
        (from_positive[1] - 0.395).abs() < 1e-2,
        "blocked on the other side too: {from_positive:?}"
    );
    assert_eq!(obstacles.climbable_top(0.0, 0.0, 0.0, 0.32, 1.7), None);

    // Built walls/houses block but must never engage climbing.
    let (mut app, _player) = movement_app();
    app.world_mut()
        .resource_mut::<LudifexObstacles>()
        .built_segments
        .push(CollisionSegment {
            a: [60.0, 60.0],
            b: [68.0, 60.0],
            radius: 0.075,
            bottom: 10.0,
            top: 12.0,
        });
    for _ in 0..50 {
        tick(&mut app, 0.05, |input| input.move_axis = [0.0, 0.0, 1.0]);
        assert_ne!(action(&app), MoveAction::Climb, "walls are not climbable");
    }
    let loco = app.world().resource::<PlayerLocomotion>();
    assert!(
        (loco.feet_y - 10.0).abs() < 0.2,
        "stays on the ground: {}",
        loco.feet_y
    );

    // Tree trunk / canopy (static box + canopy platform) engages climbing and
    // tops out on the canopy floor.
    let (mut app, _player) = movement_app();
    {
        let mut obstacles = app.world_mut().resource_mut::<LudifexObstacles>();
        obstacles.static_boxes.push(CollisionBox {
            center: [64.0, 60.0],
            half: [0.15, 0.15],
            rotation: 0.0,
            bottom: 10.0,
            top: 14.0,
        });
        obstacles.canopy_platforms.push(CanopyPlatform {
            center: [64.0, 60.0],
            half: [0.7, 0.7],
            top: 14.0,
            thickness: 0.15,
        });
    }
    let mut saw_climb = false;
    let mut topped_out = false;
    for _ in 0..120 {
        tick(&mut app, 0.05, |input| input.move_axis = [0.0, 0.0, 1.0]);
        if action(&app) == MoveAction::Climb {
            saw_climb = true;
        }
        let loco = app.world().resource::<PlayerLocomotion>();
        if saw_climb && loco.grounded && loco.feet_y > 13.9 {
            topped_out = true;
            break;
        }
    }
    assert!(saw_climb, "walking into a tree trunk engages climbing");
    assert!(topped_out, "climb reaches the canopy floor");
    let loco = app.world().resource::<PlayerLocomotion>();
    assert!((loco.feet_y - 14.0).abs() < 0.25, "feet {}", loco.feet_y);
    assert!(loco.grounded);
}

#[test]
fn jumping_on_rising_terrain_lands_on_the_solid_ground() {
    let mut app = App::new();
    app.add_plugins(LudifexPlugin::new(TestBackend));
    let mut map = HeightMap::new_flat(128, 1.0, 10.0);
    let nodes = 129usize;
    let mut terrain = vec![0.0f32; nodes * nodes];
    for j in 0..nodes {
        for i in 0..nodes {
            terrain[j * nodes + i] = 10.0 + (128.0 - j as f32) * 0.25;
        }
    }
    map.heights = terrain;
    let spawn_y = map.height_at(64.0, 64.0) + 1.7;
    app.world_mut()
        .resource_mut::<LudifexWorld>()
        .0
        .set_heightmap(map);
    let player = app
        .world_mut()
        .spawn((
            Transform::from_xyz(64.0, spawn_y, 64.0),
            LudifexPlayer {
                yaw: 0.0,
                pitch: 0.0,
                speed: 3.2,
            },
        ))
        .id();
    tick(&mut app, 0.05, |input| {
        input.move_axis = [0.0, 0.0, 1.0];
        input.jump_pressed = true;
    });
    assert_eq!(action(&app), MoveAction::Air);
    for _ in 0..80 {
        tick(&mut app, 0.05, |input| input.move_axis = [0.0, 0.0, 1.0]);
    }
    let loco = app.world().resource::<PlayerLocomotion>();
    let position = player_pos(&app, player);
    let ground = app
        .world()
        .resource::<LudifexWorld>()
        .0
        .heightmap()
        .unwrap()
        .height_at(position.x, position.z);
    assert!(
        loco.grounded,
        "jump on a slope lands instead of falling through"
    );
    assert!(
        (loco.feet_y - ground).abs() < 0.05,
        "feet stay on the heightfield: feet {} ground {ground}",
        loco.feet_y
    );
}

#[test]
fn canopy_platform_supports_from_above_and_passes_from_below() {
    let mut obstacles = LudifexObstacles::default();
    obstacles.canopy_platforms.push(CanopyPlatform {
        center: [0.0, 0.0],
        half: [1.0, 1.0],
        top: 2.0,
        thickness: 0.15,
    });
    // Jumping up from below: previous feet + 0.05 is below the top, so the
    // underside is passable and does not report support.
    assert_eq!(obstacles.support_height(0.0, 0.0, 0.32, 1.55, 0.0), 0.0);
    // Falling onto the top: catches the walker regardless of sunlight.
    assert_eq!(obstacles.support_height(0.0, 0.0, 0.32, 2.55, 0.0), 2.0);
}

#[test]
fn canopy_board_passes_in_all_directions_and_only_occludes() {
    let mut obstacles = LudifexObstacles::default();
    obstacles.canopy_boards.push(CanopyBoard {
        center: [0.0, 0.0],
        half_length: 3.0,
        half_thickness: 0.075,
        normal: [1.0, 0.0],
        bottom: 0.0,
        top: 2.0,
    });
    let from_lit = obstacles.resolve([1.0, 0.0], [-1.0, 0.0], 0.0, 0.32, 1.7);
    assert!(
        from_lit[0] < -0.9,
        "vertical canopy board must be passable, got {from_lit:?}"
    );
    let from_backlit = obstacles.resolve([-1.0, 0.0], [1.0, 0.0], 0.0, 0.32, 1.7);
    assert!(
        from_backlit[0] > 0.9,
        "vertical canopy board must be passable, got {from_backlit:?}"
    );
}

#[test]
fn a_collision_ring_gap_lets_the_walker_cross_the_fence_opening() {
    let mut obstacles = LudifexObstacles::default();
    obstacles.rings.push(CollisionRing {
        center: [0.0, 0.0],
        radius: 10.0,
        half_thickness: 0.14,
        bottom: 0.0,
        top: 1.35,
        gap_center: Some(std::f32::consts::FRAC_PI_2),
        gap_half: 0.10,
    });
    // Crossing at the gap centre (+Z) is allowed.
    let through = obstacles.resolve([0.0, 9.0], [0.0, 11.5], 0.0, 0.32, 1.7);
    assert!(through[1] > 11.0, "fence gap must be open: {through:?}");
    // Away from the gap the ring still blocks outward movement.
    let blocked = obstacles.resolve([9.0, 0.0], [11.5, 0.0], 0.0, 0.32, 1.7);
    assert!(blocked[0] <= 9.54 + 1e-3, "fence wall blocks: {blocked:?}");
}
