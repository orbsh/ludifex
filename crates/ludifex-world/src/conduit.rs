//! References, affordances and offers: a target declares what it grants, a
//! reference names a target and the affordance it needs, and the reference is
//! refused before anything is evaluated.

use std::ops::BitOr;

use ludifex_op::{BoolOp, NodeId, Op};

use crate::chunk::ChunkId;

/// What a target can grant. The names of the shape affordances match the ops
/// that consume them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum Affordance {
    Bearing = 0,
    Walkable = 1,
    Diggable = 2,
    Attachable = 3,
    Loftable = 4,
    Sweepable = 5,
    Shellable = 6,
    Cuttable = 7,
}

impl Affordance {
    const fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// A set of affordances an offer grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Affordances(u16);

impl Affordances {
    pub const NONE: Self = Self(0);

    pub const fn of(affordance: Affordance) -> Self {
        Self(affordance.bit())
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, affordance: Affordance) -> bool {
        self.0 & affordance.bit() != 0
    }
}

impl BitOr for Affordances {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

/// Identifier of one referencable target.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct TargetId(pub u64);

/// What a target is: a terrain chunk, a wall segment, or a named feature or
/// anchor on a node.
#[derive(Debug, Clone, PartialEq)]
pub enum TargetKind {
    TerrainChunk,
    WallSegment,
    Feature { node: NodeId, name: String },
    Anchor { node: NodeId, name: String },
}

impl TargetKind {
    /// The node this target names and its name, when it names a node.
    pub fn named_node(&self) -> Option<(NodeId, &str)> {
        match self {
            TargetKind::Feature { node, name } | TargetKind::Anchor { node, name } => {
                Some((*node, name.as_str()))
            }
            TargetKind::TerrainChunk | TargetKind::WallSegment => None,
        }
    }
}

/// What a target grants: its id, its kind and the affordances it offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub target: TargetId,
    pub kind: TargetKind,
    pub affords: Affordances,
    pub chunk: ChunkId,
}

/// A reference: a target and the affordance the referrer needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    pub target: TargetId,
    pub affordance: Affordance,
}

/// The affordance an op consumes from the target it names. Ops whose names
/// match a shape affordance declare it; the rest consume none.
pub fn consumed_affordance(op: &Op) -> Option<Affordance> {
    match op {
        Op::Boolean {
            op: BoolOp::Cut, ..
        } => Some(Affordance::Cuttable),
        Op::Loft { .. } => Some(Affordance::Loftable),
        Op::Sweep { .. } => Some(Affordance::Sweepable),
        Op::Shell { .. } => Some(Affordance::Shellable),
        _ => None,
    }
}
