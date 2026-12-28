//! The geometry op vocabulary and its canonical hash encoding.

use serde::{Deserialize, Serialize};

use crate::id::{NodeId, SubtreeHash};

/// A principal axis of the local frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// A plane given by an origin and a normal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
}

/// The boolean operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoolOp {
    Union,
    Cut,
    Intersect,
}

/// Primitive solids a tree can start from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Primitive {
    Box { size: [f64; 3] },
    Cylinder { radius: f64, height: f64 },
    Sphere { radius: f64 },
}

/// A decoration node: a presentation attachment (material, foliage, light).
/// It never takes part in shape evaluation and is never a shape input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decor {
    Material,
    Foliage,
    Light,
}

/// One node's operation. Fillet, chamfer and draft do not exist here (ADR-0005).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Op {
    Primitive(Primitive),
    Boolean {
        op: BoolOp,
        a: NodeId,
        b: NodeId,
    },
    Extrude {
        base: NodeId,
        distance: f64,
    },
    Revolve {
        profile: NodeId,
        axis: Axis,
        angle: f64,
    },
    Sweep {
        profile: NodeId,
        path: NodeId,
    },
    Loft {
        sections: Vec<NodeId>,
    },
    Shell {
        solid: NodeId,
        thickness: f64,
        open: Vec<String>,
    },
    Offset {
        solid: NodeId,
        distance: f64,
    },
    Section {
        solid: NodeId,
        plane: Plane,
    },
    Decor(Decor),
    Instance(Instance),
}

/// A placement of an item tree (a blueprint) inside this tree: the blueprint's
/// tree id, the anchor it sits on and its transform relative to the anchor
/// (translation in world units, rotation quaternion `[x, y, z, w]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    pub blueprint: u64,
    pub anchor: String,
    pub translation: [f64; 3],
    pub rotation: [f64; 4],
}

impl Op {
    /// Whether the node is a decoration attachment rather than a shape.
    pub fn is_decoration(&self) -> bool {
        matches!(self, Op::Decor(_))
    }

    /// Whether the node is a placement of another tree rather than a shape.
    pub fn is_instance(&self) -> bool {
        matches!(self, Op::Instance(_))
    }

    /// Whether the node is a shape op: neither a decoration nor an instance.
    pub fn is_shape(&self) -> bool {
        !self.is_decoration() && !self.is_instance()
    }

    /// The shape inputs in declaration order; duplicates stay as written.
    pub fn shape_inputs(&self) -> Vec<NodeId> {
        match self {
            Op::Primitive(_) | Op::Decor(_) | Op::Instance(_) => Vec::new(),
            Op::Boolean { a, b, .. } => vec![*a, *b],
            Op::Extrude { base, .. } => vec![*base],
            Op::Revolve { profile, .. } => vec![*profile],
            Op::Sweep { profile, path } => vec![*profile, *path],
            Op::Loft { sections } => sections.clone(),
            Op::Shell { solid, .. } => vec![*solid],
            Op::Offset { solid, .. } => vec![*solid],
            Op::Section { solid, .. } => vec![*solid],
        }
    }

    /// The canonical subtree hash: blake3 over the op tag, the parameters (f64
    /// as little-endian `to_bits`; strings as length-prefixed bytes), then the
    /// input hashes in order.
    pub(crate) fn subtree_hash(&self, input_hashes: &[SubtreeHash]) -> SubtreeHash {
        let mut hasher = blake3::Hasher::new();
        match self {
            Op::Primitive(p) => match p {
                Primitive::Box { size } => {
                    tag(&mut hasher, "primitive.box");
                    for v in size {
                        f64_value(&mut hasher, *v);
                    }
                }
                Primitive::Cylinder { radius, height } => {
                    tag(&mut hasher, "primitive.cylinder");
                    f64_value(&mut hasher, *radius);
                    f64_value(&mut hasher, *height);
                }
                Primitive::Sphere { radius } => {
                    tag(&mut hasher, "primitive.sphere");
                    f64_value(&mut hasher, *radius);
                }
            },
            Op::Boolean { op, .. } => {
                tag(&mut hasher, "boolean");
                tag(
                    &mut hasher,
                    match op {
                        BoolOp::Union => "union",
                        BoolOp::Cut => "cut",
                        BoolOp::Intersect => "intersect",
                    },
                );
            }
            Op::Extrude { distance, .. } => {
                tag(&mut hasher, "extrude");
                f64_value(&mut hasher, *distance);
            }
            Op::Revolve { axis, angle, .. } => {
                tag(&mut hasher, "revolve");
                tag(
                    &mut hasher,
                    match axis {
                        Axis::X => "x",
                        Axis::Y => "y",
                        Axis::Z => "z",
                    },
                );
                f64_value(&mut hasher, *angle);
            }
            Op::Sweep { .. } => tag(&mut hasher, "sweep"),
            Op::Loft { .. } => tag(&mut hasher, "loft"),
            Op::Shell {
                thickness, open, ..
            } => {
                tag(&mut hasher, "shell");
                f64_value(&mut hasher, *thickness);
                count(&mut hasher, open.len());
                for name in open {
                    tag(&mut hasher, name);
                }
            }
            Op::Offset { distance, .. } => {
                tag(&mut hasher, "offset");
                f64_value(&mut hasher, *distance);
            }
            Op::Section { plane, .. } => {
                tag(&mut hasher, "section");
                for v in plane.origin {
                    f64_value(&mut hasher, v);
                }
                for v in plane.normal {
                    f64_value(&mut hasher, v);
                }
            }
            Op::Decor(decor) => {
                tag(&mut hasher, "decor");
                tag(
                    &mut hasher,
                    match decor {
                        Decor::Material => "material",
                        Decor::Foliage => "foliage",
                        Decor::Light => "light",
                    },
                );
            }
            Op::Instance(instance) => {
                tag(&mut hasher, "instance");
                u64_value(&mut hasher, instance.blueprint);
                tag(&mut hasher, &instance.anchor);
                for v in instance.translation {
                    f64_value(&mut hasher, v);
                }
                for v in instance.rotation {
                    f64_value(&mut hasher, v);
                }
            }
        }
        count(&mut hasher, input_hashes.len());
        for hash in input_hashes {
            hasher.update(&hash.0);
        }
        SubtreeHash(*hasher.finalize().as_bytes())
    }
}

fn count(hasher: &mut blake3::Hasher, n: usize) {
    hasher.update(&(n as u64).to_le_bytes());
}

fn tag(hasher: &mut blake3::Hasher, name: &str) {
    count(hasher, name.len());
    hasher.update(name.as_bytes());
}

fn f64_value(hasher: &mut blake3::Hasher, value: f64) {
    hasher.update(&value.to_bits().to_le_bytes());
}

fn u64_value(hasher: &mut blake3::Hasher, value: u64) {
    hasher.update(&value.to_le_bytes());
}
