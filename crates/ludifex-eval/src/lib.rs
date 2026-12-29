//! Evaluator, cache keyed by subtree hash and kernel version, call accounting.
//!
//! Evaluation walks the operator DAG from a root, resolves inputs recursively
//! and calls the backend once per cache miss. The cache key is
//! (subtree hash × kernel version) (ADR-0004): appending a leaf misses only the
//! leaf, and an edit makes the edited node's hash and its ancestors' new, so
//! stale keys simply become unreachable and no explicit invalidation exists.
//! Decorations never reach the backend.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use ludifex_kernel::{GeometryBackend, KernelError, KernelVersion, Mesh, Profile2D};
use ludifex_op::{Dag, Decor, Instance, NodeId, Op, SubtreeHash};
use thiserror::Error;

/// Tessellation policy: a draft preview uses a coarse tolerance and is never
/// committed to the world; a final mesh uses the caller's tolerance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tessellation {
    Draft,
    Final(f64),
}

impl Tessellation {
    /// The coarse tolerance a draft preview tessellates with.
    pub const DRAFT_TOLERANCE: f64 = 0.25;

    pub fn tolerance(self) -> f64 {
        match self {
            Self::Draft => Self::DRAFT_TOLERANCE,
            Self::Final(tolerance) => tolerance,
        }
    }
}

/// Distance LOD policy: near nodes evaluate at the final tolerance, distant
/// nodes bake a simplified mesh with the coarse draft tolerance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodPolicy {
    pub near_distance: f64,
    pub near_tolerance: f64,
}

impl LodPolicy {
    pub const fn new(near_distance: f64, near_tolerance: f64) -> Self {
        Self {
            near_distance,
            near_tolerance,
        }
    }

    pub fn tessellation_for(self, distance: f64) -> Tessellation {
        if distance > self.near_distance {
            Tessellation::Draft
        } else {
            Tessellation::Final(self.near_tolerance)
        }
    }
}

/// Cache identity: equal subtrees under the same backend build share a record.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub subtree: SubtreeHash,
    pub kernel: KernelVersion,
}

/// Why an evaluation failed.
#[derive(Debug, Error, PartialEq)]
pub enum EvalError {
    #[error("node {0:?} does not exist")]
    MissingNode(NodeId),
    #[error("node {node:?} failed: {source}")]
    Backend {
        node: NodeId,
        #[source]
        source: KernelError,
    },
    #[error("node {input:?} yields a profile, not a shape, but node {node:?} needs a shape")]
    NotAShape { node: NodeId, input: NodeId },
}

/// What a node evaluates to. Shape nodes cache their backend handle by subtree
/// hash; a section yields a 2D profile; a decoration or an instance is returned
/// as-is and never reaches the backend.
#[derive(Debug, Clone, PartialEq)]
pub enum EvalOutput<S> {
    Shape(Arc<S>),
    Profile(Profile2D),
    Decor(Decor),
    Instance(Instance),
}

/// The evaluator: a backend, a capacity-bounded cache and nothing else.
pub struct Evaluator<B: GeometryBackend> {
    backend: B,
    cache: HashMap<CacheKey, Arc<B::Shape>>,
    order: VecDeque<CacheKey>,
    capacity: usize,
}

impl<B: GeometryBackend> Evaluator<B> {
    pub fn new(backend: B, capacity: usize) -> Self {
        Self {
            backend,
            cache: HashMap::new(),
            order: VecDeque::new(),
            capacity,
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Evaluates `root` and tessellates a shape with `tessellation`. Non-shape
    /// outputs (profiles, decorations, instances) yield `None`.
    pub fn mesh(
        &mut self,
        dag: &Dag,
        root: NodeId,
        tessellation: Tessellation,
    ) -> Result<Option<Mesh>, EvalError> {
        match self.eval(dag, root)? {
            EvalOutput::Shape(shape) => self
                .backend
                .tessellate(&shape, tessellation.tolerance())
                .map(Some)
                .map_err(|source| EvalError::Backend { node: root, source }),
            EvalOutput::Profile(_) | EvalOutput::Decor(_) | EvalOutput::Instance(_) => Ok(None),
        }
    }

    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// Evaluates the subtree rooted at `root`.
    ///
    /// A cache hit returns the stored handle without descending. On a miss the
    /// inputs are resolved first, then the backend is called once and the shape
    /// is inserted under (subtree hash × kernel version).
    pub fn eval(&mut self, dag: &Dag, root: NodeId) -> Result<EvalOutput<B::Shape>, EvalError> {
        let node = dag.node(root).ok_or(EvalError::MissingNode(root))?;
        let op = node.op();
        if let Op::Decor(decor) = op {
            return Ok(EvalOutput::Decor(*decor));
        }
        if let Op::Instance(instance) = op {
            return Ok(EvalOutput::Instance(instance.clone()));
        }

        let key = CacheKey {
            subtree: node.hash(),
            kernel: self.backend.version(),
        };
        if let Some(shape) = self.cache.get(&key) {
            return Ok(EvalOutput::Shape(Arc::clone(shape)));
        }

        let mut shapes = Vec::new();
        for input in op.shape_inputs() {
            match self.eval(dag, input)? {
                EvalOutput::Shape(shape) => shapes.push(shape),
                EvalOutput::Profile(_) => return Err(EvalError::NotAShape { node: root, input }),
                EvalOutput::Decor(_) => {
                    unreachable!("the DAG refuses a decoration as a shape input")
                }
                EvalOutput::Instance(_) => {
                    unreachable!("the DAG refuses an instance as a shape input")
                }
            }
        }

        let output = self
            .apply(op, &shapes)
            .map_err(|source| EvalError::Backend { node: root, source })?;
        match output {
            EvalOutput::Shape(shape) => {
                self.insert(key, Arc::clone(&shape));
                Ok(EvalOutput::Shape(shape))
            }
            other => Ok(other),
        }
    }

    fn apply(
        &self,
        op: &Op,
        shapes: &[Arc<B::Shape>],
    ) -> Result<EvalOutput<B::Shape>, KernelError> {
        let shape = match op {
            Op::Primitive(primitive) => self.backend.primitive(primitive)?,
            Op::Boolean { op, .. } => self.backend.boolean(*op, &shapes[0], &shapes[1])?,
            Op::Extrude { distance, .. } => self.backend.extrude(&shapes[0], *distance)?,
            Op::Revolve { axis, angle, .. } => self.backend.revolve(&shapes[0], axis, *angle)?,
            Op::Sweep { .. } => self.backend.sweep(&shapes[0], &shapes[1])?,
            Op::Loft { .. } => {
                let sections = shapes
                    .iter()
                    .map(|shape| (**shape).clone())
                    .collect::<Vec<_>>();
                self.backend.loft(&sections)?
            }
            Op::Shell {
                thickness, open, ..
            } => self.backend.shell(&shapes[0], *thickness, open)?,
            Op::Offset { distance, .. } => self.backend.offset(&shapes[0], *distance)?,
            Op::Section { plane, .. } => {
                return Ok(EvalOutput::Profile(
                    self.backend.section(&shapes[0], plane)?,
                ));
            }
            Op::Decor(decor) => return Ok(EvalOutput::Decor(*decor)),
            Op::Instance(instance) => return Ok(EvalOutput::Instance(instance.clone())),
        };
        Ok(EvalOutput::Shape(Arc::new(shape)))
    }

    /// Inserts a record; at capacity the oldest insertion is dropped first.
    fn insert(&mut self, key: CacheKey, shape: Arc<B::Shape>) {
        if self.capacity == 0 {
            return;
        }
        while self.cache.len() >= self.capacity {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.cache.remove(&oldest);
        }
        self.order.push_back(key.clone());
        self.cache.insert(key, shape);
    }
}
