use bevy::prelude::App;
use std::fmt;

/// The stable name of a module. Compile-time modules carry a `'static` name; a
/// domain's module set written as data resolves its names against the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleId(pub &'static str);

impl ModuleId {
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// What a module declares before any of its systems exist: its name, its version
/// and the modules it requires. Requirements name other modules, never kernel crates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleManifest {
    pub id: ModuleId,
    pub version: &'static str,
    /// Modules that must be installed before this one. Selection is closed over
    /// this list; a requirement that is not registered refuses the whole selection.
    pub requires: &'static [ModuleId],
}

impl ModuleManifest {
    pub const fn new(id: &'static str, version: &'static str) -> Self {
        Self {
            id: ModuleId(id),
            version,
            requires: &[],
        }
    }

    pub const fn requiring(mut self, requires: &'static [ModuleId]) -> Self {
        self.requires = requires;
        self
    }
}

/// A playable module: gameplay rules, content bindings and presentation hooks
/// packaged as one Bevy plugin.
///
/// `build` runs once during app assembly, in resolved dependency order. It may
/// register components, resources, events and systems; it may not mutate the world
/// state directly — it emits commands through [`crate::CommandOut`].
pub trait Module: Send + Sync + 'static {
    fn manifest(&self) -> ModuleManifest;

    fn build(&self, app: &mut App);
}
