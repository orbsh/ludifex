//! Root origins and the permission table: which origin may root which tree in
//! which mode, and what a recipe costs.

use ludifex_op::{NodeId, Op, OpError};
use thiserror::Error;

use crate::tree::{TreeId, TreeKind, TreeMode};
use crate::world::World;

/// Identifier of a published blueprint (the blueprint of an item tree).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct BlueprintId(pub u64);

/// Identifier of a material in the world inventory.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct MaterialId(pub u64);

/// A workshop recipe: which material a root costs and how much.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recipe {
    pub material: MaterialId,
    pub cost: f64,
}

/// Where a tree's root came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RootOrigin {
    WorldSeed,
    Recipe(BlueprintId),
    Author,
    Import,
}

/// Why `spawn_root` refused.
#[derive(Debug, Error, PartialEq)]
pub enum SpawnRefusal {
    #[error("the running world refuses an author root")]
    AuthorRootInWorld,
    #[error("an item tree root requires a recipe")]
    RecipeRequired,
    #[error("the world tree root requires a world seed")]
    SeedRequired,
    #[error("tree does not exist")]
    UnknownTree,
    #[error("the root op cannot be appended: {0}")]
    InvalidOp(#[from] OpError),
    #[error("materials short by {short}")]
    MissingMaterial { short: f64 },
}

/// Appends a root node to a tree when the origin is allowed for its kind and
/// mode. A world tree in the running world accepts only a world seed; an item
/// tree accepts a recipe (spending the recipe's material from the inventory and
/// requiring the blueprint), and Author / Import only in an author-mode tree.
pub fn spawn_root(
    world: &mut World,
    tree: TreeId,
    origin: RootOrigin,
    op: Op,
) -> Result<NodeId, SpawnRefusal> {
    let (kind, mode) = {
        let tree = world.tree(tree).ok_or(SpawnRefusal::UnknownTree)?;
        (tree.kind(), tree.mode())
    };
    let runtime = mode == TreeMode::Runtime;
    let mut spent = None;

    match (kind, origin) {
        (TreeKind::World, RootOrigin::WorldSeed) => {}
        (TreeKind::World, RootOrigin::Author | RootOrigin::Import) => {
            if runtime {
                return Err(SpawnRefusal::AuthorRootInWorld);
            }
        }
        (TreeKind::World, RootOrigin::Recipe(_)) => return Err(SpawnRefusal::SeedRequired),
        (TreeKind::Item, RootOrigin::Author) => {
            if runtime {
                return Err(SpawnRefusal::AuthorRootInWorld);
            }
        }
        (TreeKind::Item, RootOrigin::Import) => {
            if runtime {
                return Err(SpawnRefusal::RecipeRequired);
            }
        }
        (TreeKind::Item, RootOrigin::WorldSeed) => return Err(SpawnRefusal::RecipeRequired),
        (TreeKind::Item, RootOrigin::Recipe(blueprint)) => {
            let recipe = world
                .recipe(blueprint)
                .ok_or(SpawnRefusal::RecipeRequired)?;
            let have = world.material(recipe.material);
            if have < recipe.cost {
                return Err(SpawnRefusal::MissingMaterial {
                    short: recipe.cost - have,
                });
            }
            spent = Some(recipe);
        }
    }

    if let Some(recipe) = spent {
        world.spend(recipe.material, recipe.cost);
    }
    let tree = world.tree_mut(tree).ok_or(SpawnRefusal::UnknownTree)?;
    let node = tree.dag.append(op).map_err(SpawnRefusal::InvalidOp)?;
    tree.origin = Some(origin);
    Ok(node)
}
