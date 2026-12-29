//! Write domains: which client may mutate which trees.
//!
//! A write domain names one owner and the trees that owner may change. The
//! issuer is checked before any command runs: a remote issuer must own every
//! tree the command mutates, while `ClientId::LOCAL` (the local player) has
//! full authority. The envelope keeps the issuer so replay and remote clients
//! take the same path.

use std::collections::BTreeSet;

use crate::command::{Command, CommandOutcome};
use crate::envelope::ClientId;
use crate::tree::TreeId;
use crate::world::{World, WorldError};

/// A write domain's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WriteDomainId(pub u64);

/// One owner and the trees that owner may mutate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteDomain {
    pub owner: ClientId,
    pub trees: BTreeSet<TreeId>,
}

impl WriteDomain {
    pub fn new(owner: ClientId) -> Self {
        Self {
            owner,
            trees: BTreeSet::new(),
        }
    }

    pub fn with_tree(mut self, tree: TreeId) -> Self {
        self.trees.insert(tree);
        self
    }
}

/// The trees a command mutates. World-level commands (scopes, reactions) name
/// no tree.
pub(crate) fn mutated_trees(command: &Command) -> Vec<TreeId> {
    match command {
        Command::SpawnRoot { tree, .. }
        | Command::EditNode { tree, .. }
        | Command::CutRegion { tree, .. }
        | Command::Attach { tree, .. }
        | Command::Detach { tree, .. }
        | Command::Decorate { tree, .. }
        | Command::PublishAnchors { tree, .. } => vec![*tree],
        Command::AddScope { .. }
        | Command::MoveScope { .. }
        | Command::RemoveScope { .. }
        | Command::Act { .. }
        | Command::SetVoxel { .. }
        | Command::SculptTerrain { .. } => Vec::new(),
    }
}

/// Applies a command on behalf of an issuer. The local issuer has full
/// authority; any other issuer must own every tree the command mutates.
pub fn apply_from(
    world: &mut World,
    issuer: ClientId,
    command: Command,
) -> Result<CommandOutcome, WorldError> {
    if issuer != ClientId::LOCAL {
        for tree in mutated_trees(&command) {
            if !world.owns_tree(issuer, tree) {
                return Err(WorldError::NotYourWriteDomain { issuer, tree });
            }
        }
    }
    crate::command::apply_as(world, issuer, command)
}
