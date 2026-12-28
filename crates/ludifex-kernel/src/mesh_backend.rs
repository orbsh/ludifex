//! The boolmesh adapter behind the `mesh-backend` feature.
//!
//! Primitives are tessellated here, booleans go through `boolmesh` (MPL-2.0,
//! manifold input), measure is read off the triangle mesh. Operations boolmesh
//! does not implement answer [`KernelError::BackendUnavailable`] with their
//! name (ADR-0005).

use boolmesh::prelude::{Manifold, OpType, compute_boolean};
use ludifex_op::{Axis, BoolOp, Plane, Primitive};

use crate::backend::{GeometryBackend, KernelError, KernelVersion};
use crate::mesh::Mesh;
use crate::shape::{Bounds, Measure, Profile2D};

/// Version string of the boolmesh dependency this adapter targets; bump it
/// together with the `boolmesh` version in `Cargo.toml`.
const BOOLMESH_VERSION: &str = "0.2.3";

const CYLINDER_SEGMENTS: usize = 32;
const SPHERE_SLICES: usize = 32;
const SPHERE_STACKS: usize = 16;

/// A triangle mesh as the backend's opaque shape handle.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshShape {
    positions: Vec<[f64; 3]>,
    indices: Vec<[u32; 3]>,
}

impl MeshShape {
    pub fn new(positions: Vec<[f64; 3]>, indices: Vec<[u32; 3]>) -> Self {
        Self { positions, indices }
    }

    pub fn positions(&self) -> &[[f64; 3]] {
        &self.positions
    }

    pub fn indices(&self) -> &[[u32; 3]] {
        &self.indices
    }
}

/// The mesh boolean backend. Stateless; cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct MeshBackend;

impl MeshBackend {
    pub fn new() -> Self {
        Self
    }
}

impl GeometryBackend for MeshBackend {
    type Shape = MeshShape;

    fn version(&self) -> KernelVersion {
        KernelVersion(format!("mesh-backend/boolmesh-{BOOLMESH_VERSION}"))
    }

    fn primitive(&self, p: &Primitive) -> Result<Self::Shape, KernelError> {
        let (positions, indices) = match p {
            Primitive::Box { size } => box_mesh(*size),
            Primitive::Cylinder { radius, height } => cylinder_mesh(*radius, *height),
            Primitive::Sphere { radius } => sphere_mesh(*radius),
        };
        Ok(MeshShape::new(positions, indices))
    }

    fn boolean(
        &self,
        op: BoolOp,
        a: &Self::Shape,
        b: &Self::Shape,
    ) -> Result<Self::Shape, KernelError> {
        let left = to_manifold(a, "boolean")?;
        let right = to_manifold(b, "boolean")?;
        let kind = match op {
            BoolOp::Union => OpType::Add,
            BoolOp::Cut => OpType::Subtract,
            BoolOp::Intersect => OpType::Intersect,
        };
        let result = compute_boolean(&left, &right, kind)
            .map_err(|message| KernelError::Backend(format!("boolean: {message}")))?;
        Ok(from_manifold(&result))
    }

    fn extrude(&self, _base: &Self::Shape, _distance: f64) -> Result<Self::Shape, KernelError> {
        Err(unavailable("extrude"))
    }

    fn revolve(
        &self,
        _profile: &Self::Shape,
        _axis: &Axis,
        _angle: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(unavailable("revolve"))
    }

    fn sweep(
        &self,
        _profile: &Self::Shape,
        _path: &Self::Shape,
    ) -> Result<Self::Shape, KernelError> {
        Err(unavailable("sweep"))
    }

    fn loft(&self, _sections: &[Self::Shape]) -> Result<Self::Shape, KernelError> {
        Err(unavailable("loft"))
    }

    fn shell(
        &self,
        _solid: &Self::Shape,
        _thickness: f64,
        _open: &[String],
    ) -> Result<Self::Shape, KernelError> {
        Err(unavailable("shell"))
    }

    fn offset(&self, _solid: &Self::Shape, _distance: f64) -> Result<Self::Shape, KernelError> {
        Err(unavailable("offset"))
    }

    fn section(&self, _solid: &Self::Shape, _plane: &Plane) -> Result<Profile2D, KernelError> {
        Err(unavailable("section"))
    }

    fn measure(&self, shape: &Self::Shape) -> Measure {
        measure_mesh(shape)
    }

    fn tessellate(&self, shape: &Self::Shape, _tolerance: f64) -> Result<Mesh, KernelError> {
        Ok(Mesh {
            positions: shape
                .positions
                .iter()
                .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
                .collect(),
            indices: shape.indices.clone(),
        })
    }
}

fn unavailable(op: &'static str) -> KernelError {
    KernelError::BackendUnavailable(op.to_string())
}

fn to_manifold(shape: &MeshShape, op: &'static str) -> Result<Manifold, KernelError> {
    let mut positions = Vec::with_capacity(shape.positions.len() * 3);
    for p in &shape.positions {
        positions.extend_from_slice(p);
    }
    let mut indices = Vec::with_capacity(shape.indices.len() * 3);
    for t in &shape.indices {
        indices.extend_from_slice(&[t[0] as usize, t[1] as usize, t[2] as usize]);
    }
    Manifold::new(&positions, &indices).map_err(|message| {
        if is_manifold_refusal(&message) {
            KernelError::NonManifoldInput(op.to_string())
        } else {
            KernelError::Backend(message)
        }
    })
}

/// boolmesh reports a non-manifold input with one of three messages: an open
/// boundary, an edge shared by more than two faces, or the generic check.
fn is_manifold_refusal(message: &str) -> bool {
    message.contains("not manifold")
        || message.contains("boundary edges")
        || message.contains("more than two faces")
}

fn from_manifold(manifold: &Manifold) -> MeshShape {
    let positions = manifold
        .ps
        .iter()
        .map(|p| [p.x, p.y, p.z])
        .collect::<Vec<_>>();
    let indices = manifold
        .hs
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0].tail as u32, t[1].tail as u32, t[2].tail as u32])
        .collect::<Vec<_>>();
    MeshShape::new(positions, indices)
}

fn measure_mesh(shape: &MeshShape) -> Measure {
    if shape.positions.is_empty() {
        return Measure {
            bounds: Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            volume: 0.0,
            area: 0.0,
            centroid: [0.0; 3],
        };
    }

    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in &shape.positions {
        for (axis, value) in p.iter().enumerate() {
            min[axis] = min[axis].min(*value);
            max[axis] = max[axis].max(*value);
        }
    }

    let mut six_volume = 0.0;
    let mut weighted_centroid = [0.0; 3];
    let mut area = 0.0;
    for triangle in &shape.indices {
        let p0 = shape.positions[triangle[0] as usize];
        let p1 = shape.positions[triangle[1] as usize];
        let p2 = shape.positions[triangle[2] as usize];
        area += 0.5 * norm(cross(sub(p1, p0), sub(p2, p0)));
        let tetra = dot(p0, cross(p1, p2));
        six_volume += tetra;
        for axis in 0..3 {
            weighted_centroid[axis] += tetra * (p0[axis] + p1[axis] + p2[axis]) / 4.0;
        }
    }

    let volume = (six_volume / 6.0).abs();
    let centroid = if six_volume.abs() > f64::EPSILON {
        [
            weighted_centroid[0] / six_volume,
            weighted_centroid[1] / six_volume,
            weighted_centroid[2] / six_volume,
        ]
    } else {
        [0.0; 3]
    };

    Measure {
        bounds: Bounds { min, max },
        volume,
        area,
        centroid,
    }
}

fn box_mesh(size: [f64; 3]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let [hx, hy, hz] = [size[0] / 2.0, size[1] / 2.0, size[2] / 2.0];
    let positions = vec![
        [-hx, -hy, -hz],
        [hx, -hy, -hz],
        [hx, hy, -hz],
        [-hx, hy, -hz],
        [-hx, -hy, hz],
        [hx, -hy, hz],
        [hx, hy, hz],
        [-hx, hy, hz],
    ];
    let indices = vec![
        [0, 3, 2],
        [0, 2, 1],
        [4, 5, 6],
        [4, 6, 7],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
        [0, 1, 5],
        [0, 5, 4],
        [3, 7, 6],
        [3, 6, 2],
    ];
    (positions, indices)
}

fn cylinder_mesh(radius: f64, height: f64) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let half = height / 2.0;
    let mut positions = Vec::with_capacity(CYLINDER_SEGMENTS * 2 + 2);
    for k in 0..CYLINDER_SEGMENTS {
        let angle = std::f64::consts::TAU * k as f64 / CYLINDER_SEGMENTS as f64;
        positions.push([radius * angle.cos(), -half, radius * angle.sin()]);
    }
    for k in 0..CYLINDER_SEGMENTS {
        let angle = std::f64::consts::TAU * k as f64 / CYLINDER_SEGMENTS as f64;
        positions.push([radius * angle.cos(), half, radius * angle.sin()]);
    }
    let bottom_center = positions.len() as u32;
    positions.push([0.0, -half, 0.0]);
    let top_center = positions.len() as u32;
    positions.push([0.0, half, 0.0]);

    let n = CYLINDER_SEGMENTS as u32;
    let mut indices = Vec::with_capacity(CYLINDER_SEGMENTS * 4);
    for k in 0..n {
        let next = (k + 1) % n;
        let (b0, b1) = (k, next);
        let (t0, t1) = (k + n, next + n);
        indices.push([b0, t0, t1]);
        indices.push([b0, t1, b1]);
        indices.push([bottom_center, b0, b1]);
        indices.push([top_center, t1, t0]);
    }
    (positions, indices)
}

fn sphere_mesh(radius: f64) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let mut positions = Vec::with_capacity((SPHERE_STACKS + 1) * SPHERE_SLICES);
    for stack in 0..=SPHERE_STACKS {
        let phi = std::f64::consts::PI * stack as f64 / SPHERE_STACKS as f64;
        let ring = radius * phi.sin();
        let y = radius * phi.cos();
        for slice in 0..SPHERE_SLICES {
            let theta = std::f64::consts::TAU * slice as f64 / SPHERE_SLICES as f64;
            positions.push([ring * theta.cos(), y, ring * theta.sin()]);
        }
    }

    let slices = SPHERE_SLICES as u32;
    let mut indices = Vec::with_capacity(SPHERE_STACKS * SPHERE_SLICES * 2);
    for stack in 0..SPHERE_STACKS as u32 {
        for slice in 0..slices {
            let next = (slice + 1) % slices;
            let a = stack * slices + slice;
            let b = stack * slices + next;
            let c = (stack + 1) * slices + slice;
            let d = (stack + 1) * slices + next;
            indices.push([a, b, c]);
            indices.push([b, d, c]);
        }
    }
    (positions, indices)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
