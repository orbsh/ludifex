//! Geometry backend trait, mocks and adapters.
//!
//! The engine owns the op IR (`ludifex-op`); geometry kernels — B-rep, mesh,
//! SDF — sit behind [`GeometryBackend`] as replaceable backends (ADR-0005).
//! [`testing::MockBackend`] records one call per seam method so evaluation
//! counts are assertable. The first real adapter is [`MeshBackend`] (boolmesh,
//! feature `mesh-backend`).

mod backend;
mod mesh;
mod shape;
pub mod testing;

#[cfg(feature = "mesh-backend")]
mod mesh_backend;

pub use backend::{GeometryBackend, KernelError, KernelVersion};
pub use mesh::Mesh;
#[cfg(feature = "mesh-backend")]
pub use mesh_backend::{MeshBackend, MeshShape};
pub use shape::{Bounds, Measure, Profile2D};
pub use testing::{Call, MockBackend, MockShape};
