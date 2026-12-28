//! The reaction table: `action tag × scope tag × evaluation point → reaction`.
//!
//! Content data loaded into the world. Overlap resolution is veto-first: any
//! matching `Deny` refuses the action, whatever else matched. Counter rules are
//! explicit `Suppress` rows: a suppressed tag stops being a rule source, so no
//! hidden priority numbers exist. `Modify` rows stack in table order.

use crate::scope::Tag;

/// What a rule does when its action and source tags both match.
#[derive(Debug, Clone, PartialEq)]
pub enum Reaction {
    Allow,
    Deny,
    Modify { stat: String, delta: f64 },
    Suppress { tag: Tag },
}

/// Where a rule judges the action. The stand-in `Act` command samples one
/// point, so every variant resolves to that point until commands carry a
/// separate actor and target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluationPoint {
    Actor,
    Target,
    Both,
}

/// One row of the reaction table.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub action: Tag,
    pub source: Tag,
    pub at: EvaluationPoint,
    pub reaction: Reaction,
}

/// The reaction table, in a fixed row order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReactionTable {
    pub rows: Vec<Rule>,
}

impl ReactionTable {
    pub fn new(rows: Vec<Rule>) -> Self {
        Self { rows }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// One numeric change a matching `Modify` row contributes.
#[derive(Debug, Clone, PartialEq)]
pub struct Modifier {
    pub stat: String,
    pub delta: f64,
}

/// What an allowed action carries out of the authority check.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Verdict {
    pub modifiers: Vec<Modifier>,
}
