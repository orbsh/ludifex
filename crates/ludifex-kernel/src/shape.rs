//! Values a geometry backend reports about a shape and meshes it produces.

/// An axis-aligned bounding box in model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// The geometry-to-gameplay interface (ADR-0005): volume gives material,
/// centroid gives physics, area gives cost, distance gives queries.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    pub bounds: Bounds,
    pub volume: f64,
    pub area: f64,
    pub centroid: [f64; 3],
}

/// A closed planar polygon: a sketch, a sweep profile, a section result.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile2D {
    pub points: Vec<[f64; 2]>,
}
