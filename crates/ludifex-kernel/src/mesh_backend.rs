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
const REVOLVE_SEGMENTS: usize = 32;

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

    /// A closed planar polygon for the authoring ops: a single-sided fan
    /// triangulation of `points` (convex or star-shaped around the first point).
    pub fn polygon(points: Vec<[f64; 3]>) -> Result<Self, KernelError> {
        if points.len() < 3 {
            return Err(KernelError::Backend(
                "polygon needs at least three points".into(),
            ));
        }
        let mut indices = Vec::with_capacity(points.len() - 2);
        for i in 1..points.len() - 1 {
            indices.push([0, i as u32, (i + 1) as u32]);
        }
        Ok(Self::new(points, indices))
    }

    /// A polyline path for `sweep`: positions in order, no triangles.
    pub fn polyline(points: Vec<[f64; 3]>) -> Self {
        Self::new(points, Vec::new())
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

    fn extrude(&self, base: &Self::Shape, distance: f64) -> Result<Self::Shape, KernelError> {
        extrude_profile(base, distance)
    }

    fn revolve(
        &self,
        profile: &Self::Shape,
        axis: &Axis,
        angle: f64,
    ) -> Result<Self::Shape, KernelError> {
        revolve_profile(profile, axis, angle)
    }

    fn sweep(&self, profile: &Self::Shape, path: &Self::Shape) -> Result<Self::Shape, KernelError> {
        sweep_profile(profile, path)
    }

    fn loft(&self, sections: &[Self::Shape]) -> Result<Self::Shape, KernelError> {
        loft_sections(sections)
    }

    fn shell(
        &self,
        solid: &Self::Shape,
        thickness: f64,
        open: &[String],
    ) -> Result<Self::Shape, KernelError> {
        if !open.is_empty() {
            return Err(unavailable("shell open faces"));
        }
        if !thickness.is_finite() || thickness <= 0.0 {
            return Err(KernelError::Backend(format!(
                "shell: thickness must be positive, got {thickness}"
            )));
        }
        let outer = oriented(solid);
        let inner = offset_vertices(&outer, -thickness, "shell")?;
        let inner_measure = measure_mesh(&inner);
        if inner_measure.volume <= 0.0 {
            return Err(KernelError::Backend(
                "shell: thickness collapses the solid".into(),
            ));
        }
        self.boolean(BoolOp::Cut, &outer, &inner)
    }

    fn offset(&self, solid: &Self::Shape, distance: f64) -> Result<Self::Shape, KernelError> {
        if !distance.is_finite() {
            return Err(KernelError::Backend(
                "offset: distance must be finite".into(),
            ));
        }
        let outer = oriented(solid);
        offset_vertices(&outer, distance, "offset")
    }

    fn section(&self, solid: &Self::Shape, plane: &Plane) -> Result<Profile2D, KernelError> {
        section_plane(solid, plane)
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

fn oriented(shape: &MeshShape) -> MeshShape {
    let mut out = shape.clone();
    if signed_volume(&out) < 0.0 {
        for triangle in &mut out.indices {
            triangle.swap(1, 2);
        }
    }
    out
}

fn signed_volume(shape: &MeshShape) -> f64 {
    let mut six = 0.0;
    for t in &shape.indices {
        let p0 = shape.positions[t[0] as usize];
        let p1 = shape.positions[t[1] as usize];
        let p2 = shape.positions[t[2] as usize];
        six += dot(p0, cross(p1, p2));
    }
    six / 6.0
}

fn rotate(point: [f64; 3], axis: &Axis, angle: f64) -> [f64; 3] {
    let (cos, sin) = (angle.cos(), angle.sin());
    match axis {
        Axis::X => [
            point[0],
            point[1] * cos - point[2] * sin,
            point[1] * sin + point[2] * cos,
        ],
        Axis::Y => [
            point[0] * cos + point[2] * sin,
            point[1],
            -point[0] * sin + point[2] * cos,
        ],
        Axis::Z => [
            point[0] * cos - point[1] * sin,
            point[0] * sin + point[1] * cos,
            point[2],
        ],
    }
}

/// Boundary edges in triangle winding order: each pair (a, b) belongs to one
/// triangle only; shared edges cancel.
fn boundary_edges(shape: &MeshShape) -> Vec<(u32, u32)> {
    let mut edges: std::collections::BTreeMap<(u32, u32), (usize, u32, u32)> =
        std::collections::BTreeMap::new();
    for t in &shape.indices {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let key = if a < b { (a, b) } else { (b, a) };
            let entry = edges.entry(key).or_insert((0, a, b));
            entry.0 += 1;
        }
    }
    let mut out: Vec<(u32, u32)> = edges
        .values()
        .filter(|(count, _, _)| *count == 1)
        .map(|(_, a, b)| (*a, *b))
        .collect();
    out.sort_unstable();
    out
}

fn boundary_loop(shape: &MeshShape, op: &str) -> Result<Vec<usize>, KernelError> {
    let edges = boundary_edges(shape);
    if edges.is_empty() {
        return Err(KernelError::Backend(format!(
            "{op}: expected a profile mesh with a boundary loop, got a closed solid"
        )));
    }
    let mut next: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    for (a, b) in &edges {
        if next.insert(*a, *b).is_some() {
            return Err(KernelError::Backend(format!(
                "{op}: profile boundary is not a single loop"
            )));
        }
    }
    let Some(&start) = next.keys().next() else {
        return Err(KernelError::Backend(format!(
            "{op}: profile boundary has no edges"
        )));
    };
    let mut loop_ids = Vec::with_capacity(edges.len());
    let mut cursor = start;
    for _ in 0..edges.len() {
        loop_ids.push(cursor as usize);
        let Some(&following) = next.get(&cursor) else {
            return Err(KernelError::Backend(format!(
                "{op}: profile boundary is not a closed loop"
            )));
        };
        cursor = following;
        if cursor == start && loop_ids.len() != edges.len() {
            return Err(KernelError::Backend(format!(
                "{op}: profile boundary has more than one loop"
            )));
        }
    }
    if cursor != start || loop_ids.len() != edges.len() {
        return Err(KernelError::Backend(format!(
            "{op}: profile boundary is not a single closed loop"
        )));
    }
    Ok(loop_ids)
}

fn extrude_profile(base: &MeshShape, distance: f64) -> Result<MeshShape, KernelError> {
    if !distance.is_finite() || distance == 0.0 {
        return Err(KernelError::Backend(
            "extrude: distance must be finite and non-zero".into(),
        ));
    }
    if base.indices.is_empty() {
        return Err(KernelError::Backend("extrude: profile has no faces".into()));
    }
    let edges = boundary_edges(base);
    if edges.is_empty() {
        return Err(KernelError::Backend(
            "extrude: expected a profile mesh with a boundary loop, got a closed solid".into(),
        ));
    }
    let n = base.positions.len();
    let mut positions = base.positions.clone();
    positions.extend(base.positions.iter().map(|p| [p[0], p[1], p[2] + distance]));
    let mut indices = Vec::new();
    for t in &base.indices {
        indices.push([t[0], t[2], t[1]]);
    }
    for t in &base.indices {
        indices.push([t[0] + n as u32, t[1] + n as u32, t[2] + n as u32]);
    }
    for (a, b) in &edges {
        let (a, b) = (*a, *b);
        let (a2, b2) = (a + n as u32, b + n as u32);
        indices.push([a, b, b2]);
        indices.push([a, b2, a2]);
    }
    Ok(oriented(&MeshShape::new(positions, indices)))
}

fn revolve_profile(profile: &MeshShape, axis: &Axis, angle: f64) -> Result<MeshShape, KernelError> {
    if !angle.is_finite() || angle == 0.0 || angle.abs() > std::f64::consts::TAU + 1e-9 {
        return Err(KernelError::Backend(
            "revolve: angle must be in (0, TAU]".into(),
        ));
    }
    let loop_ids = boundary_loop(profile, "revolve")?;
    let full = (angle.abs() - std::f64::consts::TAU).abs() < 1e-7;
    let segments = ((REVOLVE_SEGMENTS as f64) * angle.abs() / std::f64::consts::TAU)
        .ceil()
        .max(4.0) as usize;
    let n = profile.positions.len();
    let ring_count = if full { segments } else { segments + 1 };
    let mut positions = Vec::with_capacity(n * ring_count);
    for step in 0..ring_count {
        let theta = angle * step as f64 / segments as f64;
        for p in &profile.positions {
            positions.push(rotate(*p, axis, theta));
        }
    }
    let mut indices = Vec::new();
    for step in 0..segments {
        let r0 = step * n;
        let r1 = ((step + 1) % ring_count) * n;
        for k in 0..loop_ids.len() {
            let a = r0 + loop_ids[k];
            let b = r0 + loop_ids[(k + 1) % loop_ids.len()];
            let a2 = r1 + loop_ids[k];
            let b2 = r1 + loop_ids[(k + 1) % loop_ids.len()];
            indices.push([a as u32, b as u32, b2 as u32]);
            indices.push([a as u32, b2 as u32, a2 as u32]);
        }
    }
    if !full {
        for t in &profile.indices {
            indices.push([t[0], t[2], t[1]]);
        }
        let last = (ring_count - 1) * n;
        for t in &profile.indices {
            indices.push([
                (t[0] as usize + last) as u32,
                (t[1] as usize + last) as u32,
                (t[2] as usize + last) as u32,
            ]);
        }
    }
    Ok(oriented(&MeshShape::new(positions, indices)))
}

fn loft_sections(sections: &[MeshShape]) -> Result<MeshShape, KernelError> {
    if sections.len() < 2 {
        return Err(KernelError::Backend(
            "loft: needs at least two sections".into(),
        ));
    }
    let mut loops = Vec::with_capacity(sections.len());
    for section in sections {
        loops.push(boundary_loop(section, "loft")?);
    }
    let count = loops[0].len();
    if loops.iter().any(|ids| ids.len() != count) {
        return Err(KernelError::Backend(
            "loft: sections need the same number of boundary points".into(),
        ));
    }
    let mut positions = Vec::new();
    let mut offsets = Vec::new();
    for section in sections {
        offsets.push(positions.len());
        positions.extend(section.positions.iter().copied());
    }
    let mut indices = Vec::new();
    for pair in 0..sections.len() - 1 {
        let (r0, r1) = (offsets[pair], offsets[pair + 1]);
        for k in 0..count {
            let a = (r0 + loops[pair][k]) as u32;
            let b = (r0 + loops[pair][(k + 1) % count]) as u32;
            let a2 = (r1 + loops[pair + 1][k]) as u32;
            let b2 = (r1 + loops[pair + 1][(k + 1) % count]) as u32;
            indices.push([a, b, b2]);
            indices.push([a, b2, a2]);
        }
    }
    for t in &sections[0].indices {
        indices.push([t[0], t[2], t[1]]);
    }
    let last_offset = *offsets.last().unwrap_or(&0) as u32;
    for t in &sections[sections.len() - 1].indices {
        indices.push([t[0] + last_offset, t[1] + last_offset, t[2] + last_offset]);
    }
    Ok(oriented(&MeshShape::new(positions, indices)))
}

fn sweep_profile(profile: &MeshShape, path: &MeshShape) -> Result<MeshShape, KernelError> {
    if path.positions.len() < 2 {
        return Err(KernelError::Backend(
            "sweep: path needs at least two points".into(),
        ));
    }
    let loop_ids = boundary_loop(profile, "sweep")?;
    let n = profile.positions.len();
    let mut tangents = Vec::with_capacity(path.positions.len());
    for i in 0..path.positions.len() {
        let before = path.positions[i.saturating_sub(1)];
        let after = path.positions[(i + 1).min(path.positions.len() - 1)];
        let mut t = sub(after, before);
        let length = norm(t);
        if length < 1e-12 {
            return Err(KernelError::Backend(
                "sweep: path has a zero-length segment".into(),
            ));
        }
        t = [t[0] / length, t[1] / length, t[2] / length];
        tangents.push(t);
    }
    let mut normal = {
        let t = tangents[0];
        let ref_axis = if t[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let mut n = cross(ref_axis, t);
        let length = norm(n);
        n = [n[0] / length, n[1] / length, n[2] / length];
        n
    };
    let mut positions = Vec::with_capacity(n * path.positions.len());
    for (i, p) in path.positions.iter().enumerate() {
        if i > 0 {
            let prev_t = tangents[i - 1];
            let cur_t = tangents[i];
            let axis_vec = cross(prev_t, cur_t);
            let axis_len = norm(axis_vec);
            if axis_len > 1e-12 {
                let axis_unit = [
                    axis_vec[0] / axis_len,
                    axis_vec[1] / axis_len,
                    axis_vec[2] / axis_len,
                ];
                let angle = prev_t[0] * cur_t[0] + prev_t[1] * cur_t[1] + prev_t[2] * cur_t[2];
                let angle = angle.clamp(-1.0, 1.0).acos();
                normal = rotate_axis(normal, axis_unit, angle);
            }
        }
        let bitangent = cross(tangents[i], normal);
        for q in &profile.positions {
            positions.push([
                p[0] + normal[0] * q[0] + bitangent[0] * q[1],
                p[1] + normal[1] * q[0] + bitangent[1] * q[1],
                p[2] + normal[2] * q[0] + bitangent[2] * q[1],
            ]);
        }
    }
    let mut indices = Vec::new();
    for i in 0..path.positions.len() - 1 {
        let (r0, r1) = (i * n, (i + 1) * n);
        for k in 0..loop_ids.len() {
            let a = (r0 + loop_ids[k]) as u32;
            let b = (r0 + loop_ids[(k + 1) % loop_ids.len()]) as u32;
            let a2 = (r1 + loop_ids[k]) as u32;
            let b2 = (r1 + loop_ids[(k + 1) % loop_ids.len()]) as u32;
            indices.push([a, b, b2]);
            indices.push([a, b2, a2]);
        }
    }
    for t in &profile.indices {
        indices.push([t[0], t[2], t[1]]);
    }
    let last = ((path.positions.len() - 1) * n) as u32;
    for t in &profile.indices {
        indices.push([t[0] + last, t[1] + last, t[2] + last]);
    }
    Ok(oriented(&MeshShape::new(positions, indices)))
}

fn rotate_axis(point: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let (sin, cos) = (angle.sin(), angle.cos());
    let cross_part = cross(axis, point);
    let d = dot(axis, point) * (1.0 - cos);
    [
        point[0] * cos + cross_part[0] * sin + axis[0] * d,
        point[1] * cos + cross_part[1] * sin + axis[1] * d,
        point[2] * cos + cross_part[2] * sin + axis[2] * d,
    ]
}

fn offset_vertices(shape: &MeshShape, distance: f64, op: &str) -> Result<MeshShape, KernelError> {
    if shape.indices.is_empty() {
        return Err(KernelError::Backend(format!("{op}: solid has no faces")));
    }
    let mut incident: Vec<Vec<[f64; 3]>> = vec![Vec::new(); shape.positions.len()];
    for t in &shape.indices {
        let p0 = shape.positions[t[0] as usize];
        let p1 = shape.positions[t[1] as usize];
        let p2 = shape.positions[t[2] as usize];
        let n = cross(sub(p1, p0), sub(p2, p0));
        let length = norm(n);
        if length < 1e-15 {
            continue;
        }
        let unit = [n[0] / length, n[1] / length, n[2] / length];
        for vertex in t {
            incident[*vertex as usize].push(unit);
        }
    }
    let mut positions = Vec::with_capacity(shape.positions.len());
    for (i, p) in shape.positions.iter().enumerate() {
        let normals = &incident[i];
        if normals.is_empty() {
            return Err(KernelError::Backend(format!(
                "{op}: vertex {i} has no incident face"
            )));
        }
        let v = solve_offset(normals, distance);
        positions.push([p[0] + v[0], p[1] + v[1], p[2] + v[2]]);
    }
    Ok(MeshShape::new(positions, shape.indices.clone()))
}

/// Least-squares displacement v with n_i · v = distance over incident faces.
fn solve_offset(normals: &[[f64; 3]], distance: f64) -> [f64; 3] {
    let mut a = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    for n in normals {
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += n[i] * n[j];
            }
            b[i] += n[i] * distance;
        }
    }
    match solve3(a, b) {
        Some(v) => v,
        None => {
            let mut sum = [0.0; 3];
            for n in normals {
                for i in 0..3 {
                    sum[i] += n[i];
                }
            }
            let length = norm(sum);
            if length < 1e-12 {
                [0.0; 3]
            } else {
                [
                    sum[0] / length * distance,
                    sum[1] / length * distance,
                    sum[2] / length * distance,
                ]
            }
        }
    }
}

fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let mut pivot = col;
        for row in col + 1..3 {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        if pivot != col {
            a.swap(pivot, col);
            b.swap(pivot, col);
        }
        let diag = a[col][col];
        for value in a[col].iter_mut().skip(col) {
            *value /= diag;
        }
        b[col] /= diag;
        for row in 0..3 {
            if row == col {
                continue;
            }
            let factor = a[row][col];
            if factor == 0.0 {
                continue;
            }
            for i in col..3 {
                a[row][i] -= factor * a[col][i];
            }
            b[row] -= factor * b[col];
        }
    }
    Some(b)
}

fn section_plane(solid: &MeshShape, plane: &Plane) -> Result<Profile2D, KernelError> {
    let n_length = norm(plane.normal);
    if n_length < 1e-12 {
        return Err(KernelError::Backend("section: plane normal is zero".into()));
    }
    let n = [
        plane.normal[0] / n_length,
        plane.normal[1] / n_length,
        plane.normal[2] / n_length,
    ];
    let reference = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let mut tangent = cross(reference, n);
    let t_length = norm(tangent);
    if t_length < 1e-12 {
        return Err(KernelError::Backend(
            "section: could not build a plane tangent".into(),
        ));
    }
    tangent = [
        tangent[0] / t_length,
        tangent[1] / t_length,
        tangent[2] / t_length,
    ];
    let bitangent = cross(n, tangent);
    let to_plane = |point: [f64; 3]| -> [f64; 2] {
        let d = sub(point, plane.origin);
        [dot(d, tangent), dot(d, bitangent)]
    };
    let mut segments: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for t in &solid.indices {
        let p = [
            solid.positions[t[0] as usize],
            solid.positions[t[1] as usize],
            solid.positions[t[2] as usize],
        ];
        let dist = [
            dot(sub(p[0], plane.origin), n),
            dot(sub(p[1], plane.origin), n),
            dot(sub(p[2], plane.origin), n),
        ];
        let mut hits: Vec<[f64; 3]> = Vec::new();
        for (i, j) in [(0usize, 1usize), (1, 2), (2, 0)] {
            let (di, dj) = (dist[i], dist[j]);
            if di == 0.0 && dj == 0.0 {
                hits.push(p[i]);
                hits.push(p[j]);
            } else if di == 0.0 {
                hits.push(p[i]);
            } else if dj == 0.0 {
                hits.push(p[j]);
            } else if (di > 0.0) != (dj > 0.0) {
                let factor = di / (di - dj);
                hits.push([
                    p[i][0] + (p[j][0] - p[i][0]) * factor,
                    p[i][1] + (p[j][1] - p[i][1]) * factor,
                    p[i][2] + (p[j][2] - p[i][2]) * factor,
                ]);
            }
        }
        if hits.len() < 2 {
            continue;
        }
        let start = hits[0];
        let mut far = hits[1];
        let mut far_dist = norm(sub(hits[1], start));
        for other in hits.iter().skip(2) {
            let d = norm(sub(*other, start));
            if d > far_dist {
                far = *other;
                far_dist = d;
            }
        }
        if far_dist > 1e-12 {
            segments.push((to_plane(start), to_plane(far)));
        }
    }
    if segments.is_empty() {
        return Ok(Profile2D { points: Vec::new() });
    }
    let eps = 1e-6;
    let mut used = vec![false; segments.len()];
    let mut best_loop: Vec<[f64; 2]> = Vec::new();
    for start_index in 0..segments.len() {
        if used[start_index] {
            continue;
        }
        used[start_index] = true;
        let (head, mut tail) = segments[start_index];
        let mut loop_points = vec![head, tail];
        loop {
            let mut found = false;
            for (index, segment) in segments.iter().enumerate() {
                if used[index] {
                    continue;
                }
                let (a, b) = *segment;
                let next = if close(tail, a, eps) {
                    Some(b)
                } else if close(tail, b, eps) {
                    Some(a)
                } else {
                    None
                };
                if let Some(point) = next {
                    used[index] = true;
                    if !close(point, head, eps) {
                        loop_points.push(point);
                    }
                    tail = point;
                    found = true;
                    break;
                }
            }
            if !found || close(tail, head, eps) {
                break;
            }
        }
        // reverse walk if the first chain was merged backwards
        if loop_points.len() > 2 && close(loop_points[0], loop_points[loop_points.len() - 1], eps) {
            loop_points.pop();
        }
        if loop_points.len() > best_loop.len() {
            best_loop = loop_points;
        }
    }
    Ok(Profile2D { points: best_loop })
}

fn close(a: [f64; 2], b: [f64; 2], eps: f64) -> bool {
    (a[0] - b[0]).abs() <= eps && (a[1] - b[1]).abs() <= eps
}
