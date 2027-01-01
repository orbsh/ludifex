//! Trees, root origins, authority, references, commands and chunk state.
//!
//! A snapshot is `&World`. The forest stays private and `apply` is the only
//! mutation path into a tree's DAG:
//!
//! ```compile_fail
//! use ludifex_world::World;
//!
//! fn tamper(world: &mut World) {
//!     let _ = &mut world.forest;
//! }
//! ```

mod authority;
mod chunk;
mod command;
mod conduit;
mod envelope;
mod heightmap;
mod naming;
mod pick;
mod reaction;
mod root;
mod sampling;
mod scope;
mod terrain;
mod tree;
mod visibility;
mod voxel;
mod world;

pub use authority::{WriteDomain, WriteDomainId, apply_from};
pub use chunk::{
    Checkpoint, ChunkDelta, ChunkId, ChunkState, ColliderSink, FOLD_AFTER, Placement,
    ReferenceStrength, Resolution,
};
pub use command::{Command, CommandOutcome, DecorationKind, Region, apply, detach, place_item};
pub use conduit::{
    Affordance, Affordances, Offer, Reference, TargetId, TargetKind, consumed_affordance,
};
pub use envelope::{
    ClientId, ENVELOPE_MAGIC, ENVELOPE_VERSION, Envelope, EnvelopeError, decode_envelope,
    encode_envelope,
};
pub use heightmap::{
    DEFAULT_DIRECTIONAL_TREE_SHARE, HEIGHTMAP_CELL_SIZE, HEIGHTMAP_CELLS, HeightMap, SculptMode,
    TerrainMesh, TreeDefense, VegetationInstance, VegetationKind,
};
pub use naming::{terrain_chunk_from_name, terrain_chunk_name};
pub use pick::VoxelHit;
pub use reaction::{EvaluationPoint, Modifier, Reaction, ReactionTable, Rule, Verdict};
pub use root::{BlueprintId, MaterialId, Recipe, RootOrigin, SpawnRefusal, spawn_root};
pub use sampling::{
    CHUNK_SIZE, TargetSample, chunk_coords, chunk_from_coords, chunk_of_point, chunk_origin,
    offset_2d,
};
pub use scope::{Aabb, ModuleName, Scope, ScopeId, ScopeKind, Tag, Tags};
pub use terrain::TerrainGenerator;
pub use tree::{Anchor, Forest, Transform, Tree, TreeId, TreeKind, TreeMode};
pub use visibility::visible_chunks;
pub use voxel::{VoxelChunk, hlod_proxy_mesh};
pub use world::{Degradation, PublishReport, World, WorldError};
