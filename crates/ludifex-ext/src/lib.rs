//! The module extension contract: manifests, selection resolution and the kernel schedule sets.
//!
//! A module is a Bevy plugin with an identity and a dependency list. The kernel
//! builds one `App` per match from a selected [`ModuleSet`]; selection is
//! resolved before any plugin is installed, so a missing module fails loudly instead
//! of producing a half-configured app. See ADR-0006.

mod manifest;
mod registry;
mod schedule;

pub use manifest::{Module, ModuleId, ModuleManifest};
pub use registry::{ModuleRegistry, ModuleSet, RegistryError, ResolveError, ResolvedModules};
pub use schedule::{CommandOut, LudifexSet, Snapshot, configure_kernel_schedule};
