//! Op IR, operator DAG, subtree hashes and anchors.
//!
//! The op IR is the document: geometry kernels are replaceable backends behind
//! `GeometryBackend` in `ludifex-kernel` (ADR-0005). Every node carries the
//! canonical hash of its subtree, so equal subtrees share one cache entry and
//! an edit invalidates exactly the ancestors it reaches (ADR-0004).

mod dag;
mod id;
mod op;

pub use dag::{Dag, Node, OpError};
pub use id::{NodeId, SubtreeHash};
pub use op::{Axis, BoolOp, Decor, Instance, Op, Plane, Primitive};
