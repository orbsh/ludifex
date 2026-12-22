//! The module extension contract: manifests, selection resolution and the kernel schedule sets.
//!
//! A module is a Bevy plugin with an identity and a dependency list. A world's
//! app is assembled once; a domain selects the [`ModuleSet`] in effect within it,
//! resolved before it enters the world so a missing module fails loudly instead
//! of producing a half-configured world. See ADR-0006.

mod manifest;
mod registry;
mod schedule;

pub use manifest::{Module, ModuleId, ModuleManifest};
pub use registry::{ModuleRegistry, ModuleSet, RegistryError, ResolveError, ResolvedModules};
pub use schedule::{CommandOut, LudifexSet, Snapshot, configure_kernel_schedule};
