use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy::prelude::{App, Plugin};
use thiserror::Error;

use crate::manifest::{Module, ModuleId, ModuleManifest};

/// The modules selected for one domain. Order in the selection carries no meaning:
/// install order is derived from the manifests alone, so the same set always builds
/// the same order regardless of how the set was written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleSet {
    modules: BTreeSet<ModuleId>,
}

impl ModuleSet {
    pub fn new(ids: impl IntoIterator<Item = ModuleId>) -> Self {
        Self {
            modules: ids.into_iter().collect(),
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = ModuleId> + '_ {
        self.modules.iter().copied()
    }

    pub fn contains(&self, id: ModuleId) -> bool {
        self.modules.contains(&id)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("module `{id}` is already registered")]
    DuplicateModule { id: ModuleId },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ResolveError {
    #[error("selected module `{id}` is not registered")]
    UnknownModule { id: ModuleId },
    #[error("module `{module}` requires `{requires}`, which is not registered")]
    MissingRequirement {
        module: ModuleId,
        requires: ModuleId,
    },
    #[error("module requirements form a cycle among: {modules:?}")]
    RequirementCycle { modules: Vec<ModuleId> },
}

/// The modules to install, dependencies first. Produced by [`ModuleRegistry::resolve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedModules {
    order: Vec<ModuleId>,
}

impl ResolvedModules {
    pub fn order(&self) -> &[ModuleId] {
        &self.order
    }

    pub fn iter(&self) -> impl Iterator<Item = ModuleId> + '_ {
        self.order.iter().copied()
    }
}

impl std::fmt::Debug for ModuleRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleRegistry")
            .field("modules", &self.entries.keys().collect::<Vec<_>>())
            .finish()
    }
}

struct Entry {
    manifest: ModuleManifest,
    module: Arc<dyn Module>,
}

/// The compile-time module catalogue. Every linked module registers once; a domain
/// selects a [`ModuleSet`] out of it.
#[derive(Default)]
pub struct ModuleRegistry {
    entries: BTreeMap<ModuleId, Entry>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a module under its manifest id. A second module with the same id
    /// is refused by name; there is no silent shadowing.
    pub fn register<M: Module>(&mut self, module: M) -> Result<&mut Self, RegistryError> {
        let manifest = module.manifest();
        if self.entries.contains_key(&manifest.id) {
            return Err(RegistryError::DuplicateModule { id: manifest.id });
        }
        self.entries.insert(
            manifest.id,
            Entry {
                manifest,
                module: Arc::new(module),
            },
        );
        Ok(self)
    }

    pub fn contains(&self, id: ModuleId) -> bool {
        self.entries.contains_key(&id)
    }

    /// Close the selection over `requires`, then order it dependency-first with a
    /// lexical tie-break. `Ok(vec![a, b])` means `b` is installed after `a`.
    pub fn resolve(&self, set: &ModuleSet) -> Result<ResolvedModules, ResolveError> {
        let mut reachable: BTreeSet<ModuleId> = BTreeSet::new();
        let mut stack: Vec<ModuleId> = Vec::new();

        for id in set.ids() {
            if !self.entries.contains_key(&id) {
                return Err(ResolveError::UnknownModule { id });
            }
            if reachable.insert(id) {
                stack.push(id);
            }
        }

        while let Some(id) = stack.pop() {
            for &requires in self.entries[&id].manifest.requires {
                if !self.entries.contains_key(&requires) {
                    return Err(ResolveError::MissingRequirement {
                        module: id,
                        requires,
                    });
                }
                if reachable.insert(requires) {
                    stack.push(requires);
                }
            }
        }

        let mut indegree: BTreeMap<ModuleId, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<ModuleId, Vec<ModuleId>> = BTreeMap::new();
        for &id in &reachable {
            let requirements: BTreeSet<ModuleId> = self.entries[&id]
                .manifest
                .requires
                .iter()
                .copied()
                .collect();
            indegree.insert(id, requirements.len());
            for requires in requirements {
                dependents.entry(requires).or_default().push(id);
            }
        }

        let mut ready: BTreeSet<ModuleId> = indegree
            .iter()
            .filter(|&(_, count)| *count == 0)
            .map(|(&id, _)| id)
            .collect();
        let mut order = Vec::with_capacity(reachable.len());

        while let Some(id) = ready.pop_first() {
            order.push(id);
            if let Some(next) = dependents.get(&id) {
                for &dependent in next {
                    let count = indegree
                        .get_mut(&dependent)
                        .expect("every dependent is in the reachable set");
                    *count -= 1;
                    if *count == 0 {
                        ready.insert(dependent);
                    }
                }
            }
        }

        if order.len() != reachable.len() {
            let modules: Vec<ModuleId> = indegree
                .iter()
                .filter(|&(_, count)| *count > 0)
                .map(|(&id, _)| id)
                .collect();
            return Err(ResolveError::RequirementCycle { modules });
        }

        Ok(ResolvedModules { order })
    }

    /// Resolve the selection and install the modules as Bevy plugins, dependency
    /// first. On a resolve error the app is left untouched.
    pub fn apply(&self, app: &mut App, set: &ModuleSet) -> Result<ResolvedModules, ResolveError> {
        let resolved = self.resolve(set)?;
        for &id in &resolved.order {
            let entry = &self.entries[&id];
            app.add_plugins(ModulePlugin {
                name: format!("ludifex-module:{id}"),
                module: Arc::clone(&entry.module),
            });
        }
        Ok(resolved)
    }
}

/// Bevy's plugin registry wants a concrete `'static` type; this wrapper keeps the
/// manifest id as the plugin name and forwards the build hook to the module.
struct ModulePlugin {
    name: String,
    module: Arc<dyn Module>,
}

impl Plugin for ModulePlugin {
    fn build(&self, app: &mut App) {
        self.module.build(app);
    }

    fn name(&self) -> &str {
        &self.name
    }
}
