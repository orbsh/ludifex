//! A test backend: shapes are tags and every call is logged so evaluation
//! counts are assertable.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ludifex_op::{Axis, BoolOp, Plane, Primitive};

use crate::backend::{GeometryBackend, KernelError, KernelVersion};
use crate::mesh::Mesh;
use crate::shape::{Bounds, Measure, Profile2D};

/// One recorded backend call, named by its seam method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub op: &'static str,
}

/// An opaque mock shape: its tag is the seam method that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockShape {
    tag: &'static str,
}

impl MockShape {
    pub fn tag(&self) -> &'static str {
        self.tag
    }
}

/// The mock backend. Clones share one call log, one `fail_next` switch and one
/// version.
#[derive(Debug, Clone)]
pub struct MockBackend {
    calls: Arc<Mutex<Vec<Call>>>,
    fail_next: Arc<AtomicBool>,
    version: Arc<Mutex<KernelVersion>>,
}

impl Default for MockBackend {
    fn default() -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            fail_next: Arc::new(AtomicBool::new(false)),
            version: Arc::new(Mutex::new(KernelVersion("mock/1".to_string()))),
        }
    }
}

impl MockBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call recorded so far, oldest first.
    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().expect("mock call log").clone()
    }

    pub fn call_count(&self) -> usize {
        self.calls.lock().expect("mock call log").len()
    }

    pub fn clear_calls(&self) {
        self.calls.lock().expect("mock call log").clear();
    }

    /// Arms the next `Result`-returning call to fail once with
    /// [`KernelError::Backend`].
    pub fn fail_next(&self) {
        self.fail_next.store(true, Ordering::SeqCst);
    }

    /// Changes the version this backend reports; evaluator tests use it to show
    /// a version change misses the whole cache.
    pub fn set_version(&self, version: KernelVersion) {
        *self.version.lock().expect("mock version") = version;
    }

    fn record(&self, op: &'static str) -> Result<(), KernelError> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(KernelError::Backend(format!("mock failure in {op}")));
        }
        self.calls.lock().expect("mock call log").push(Call { op });
        Ok(())
    }

    fn shape(&self, tag: &'static str) -> MockShape {
        MockShape { tag }
    }
}

impl GeometryBackend for MockBackend {
    type Shape = MockShape;

    fn version(&self) -> KernelVersion {
        KernelVersion(self.version.lock().expect("mock version").0.clone())
    }

    fn primitive(&self, _p: &Primitive) -> Result<Self::Shape, KernelError> {
        self.record("primitive")?;
        Ok(self.shape("primitive"))
    }

    fn boolean(
        &self,
        _op: BoolOp,
        _a: &Self::Shape,
        _b: &Self::Shape,
    ) -> Result<Self::Shape, KernelError> {
        self.record("boolean")?;
        Ok(self.shape("boolean"))
    }

    fn extrude(&self, _base: &Self::Shape, _distance: f64) -> Result<Self::Shape, KernelError> {
        self.record("extrude")?;
        Ok(self.shape("extrude"))
    }

    fn revolve(
        &self,
        _profile: &Self::Shape,
        _axis: &Axis,
        _angle: f64,
    ) -> Result<Self::Shape, KernelError> {
        self.record("revolve")?;
        Ok(self.shape("revolve"))
    }

    fn sweep(
        &self,
        _profile: &Self::Shape,
        _path: &Self::Shape,
    ) -> Result<Self::Shape, KernelError> {
        self.record("sweep")?;
        Ok(self.shape("sweep"))
    }

    fn loft(&self, _sections: &[Self::Shape]) -> Result<Self::Shape, KernelError> {
        self.record("loft")?;
        Ok(self.shape("loft"))
    }

    fn shell(
        &self,
        _solid: &Self::Shape,
        _thickness: f64,
        _open: &[String],
    ) -> Result<Self::Shape, KernelError> {
        self.record("shell")?;
        Ok(self.shape("shell"))
    }

    fn offset(&self, _solid: &Self::Shape, _distance: f64) -> Result<Self::Shape, KernelError> {
        self.record("offset")?;
        Ok(self.shape("offset"))
    }

    fn section(&self, _solid: &Self::Shape, _plane: &Plane) -> Result<Profile2D, KernelError> {
        self.record("section")?;
        Ok(Profile2D { points: Vec::new() })
    }

    fn measure(&self, _shape: &Self::Shape) -> Measure {
        self.calls
            .lock()
            .expect("mock call log")
            .push(Call { op: "measure" });
        Measure {
            bounds: Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            volume: 0.0,
            area: 0.0,
            centroid: [0.0; 3],
        }
    }

    fn tessellate(&self, _shape: &Self::Shape, _tolerance: f64) -> Result<Mesh, KernelError> {
        self.record("tessellate")?;
        Ok(Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        })
    }
}
