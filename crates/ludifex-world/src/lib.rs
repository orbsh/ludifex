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

mod chunk;
mod command;
mod conduit;
mod root;
mod tree;
mod world;

pub use chunk::{
    Checkpoint, ChunkDelta, ChunkId, ChunkState, ColliderSink, FOLD_AFTER, Placement,
    ReferenceStrength, Resolution,
};
pub use command::{Command, CommandOutcome, DecorationKind, Region, apply, detach, place_item};
pub use conduit::{
    Affordance, Affordances, Offer, Reference, TargetId, TargetKind, consumed_affordance,
};
pub use root::{BlueprintId, MaterialId, Recipe, RootOrigin, SpawnRefusal, spawn_root};
pub use tree::{Anchor, Forest, Transform, Tree, TreeId, TreeKind, TreeMode};
pub use world::{Degradation, PublishReport, World, WorldError};
