//! The geometry backend seam: one method per kept op, nothing for fillet,
//! chamfer or draft (ADR-0005).

use std::fmt;

use ludifex_op::{Axis, BoolOp, Plane, Primitive};
use thiserror::Error;

use crate::mesh::Mesh;
use crate::shape::{Measure, Profile2D};

/// Identifies a backend build; part of the evaluation cache key (ADR-0004).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KernelVersion(pub String);

impl fmt::Display for KernelVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a backend call failed.
#[derive(Debug, Error, PartialEq)]
pub enum KernelError {
    #[error("non-manifold input to {0}")]
    NonManifoldInput(String),
    #[error("backend unavailable for {0}")]
    BackendUnavailable(String),
    #[error("backend error: {0}")]
    Backend(String),
}

/// One geometry kernel behind a trait. `Shape` stays an opaque backend handle
/// so the op IR never holds backend types.
pub trait GeometryBackend: Send + Sync {
    type Shape: Clone + Send + Sync;

    fn version(&self) -> KernelVersion;
    fn primitive(&self, p: &Primitive) -> Result<Self::Shape, KernelError>;
    fn boolean(
        &self,
        op: BoolOp,
        a: &Self::Shape,
        b: &Self::Shape,
    ) -> Result<Self::Shape, KernelError>;
    fn extrude(&self, base: &Self::Shape, distance: f64) -> Result<Self::Shape, KernelError>;
    fn revolve(
        &self,
        profile: &Self::Shape,
        axis: &Axis,
        angle: f64,
    ) -> Result<Self::Shape, KernelError>;
    fn sweep(&self, profile: &Self::Shape, path: &Self::Shape) -> Result<Self::Shape, KernelError>;
    fn loft(&self, sections: &[Self::Shape]) -> Result<Self::Shape, KernelError>;
    fn shell(
        &self,
        solid: &Self::Shape,
        thickness: f64,
        open: &[String],
    ) -> Result<Self::Shape, KernelError>;
    fn offset(&self, solid: &Self::Shape, distance: f64) -> Result<Self::Shape, KernelError>;
    fn section(&self, solid: &Self::Shape, plane: &Plane) -> Result<Profile2D, KernelError>;
    fn measure(&self, shape: &Self::Shape) -> Measure;
    fn tessellate(&self, shape: &Self::Shape, tolerance: f64) -> Result<Mesh, KernelError>;
}
