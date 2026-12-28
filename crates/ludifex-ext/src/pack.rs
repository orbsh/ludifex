//! The content pack publish/version contract shared by data packs and logic
//! extensions: an id, a version, a source and the host range it is compatible
//! with. Recall is a registry flag, not manifest data.

use std::fmt;

/// The id of a content pack or logic extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PackId(pub String);

impl PackId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

impl fmt::Display for PackId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A pack or host version: major, minor, patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PackVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl PackVersion {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl fmt::Display for PackVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// An inclusive version range of hosts a pack declares compatibility with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionRange {
    pub min: PackVersion,
    pub max: PackVersion,
}

impl VersionRange {
    pub const fn new(min: PackVersion, max: PackVersion) -> Self {
        Self { min, max }
    }

    pub fn contains(&self, version: &PackVersion) -> bool {
        *version >= self.min && *version <= self.max
    }
}

/// What a pack declares about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackManifest {
    pub id: PackId,
    pub version: PackVersion,
    pub source: String,
    pub compat: VersionRange,
}

/// Why a pack was refused at load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackRefusal {
    Incompatible {
        required: VersionRange,
        host: PackVersion,
    },
    Recalled,
    UnknownSource,
}

/// A pack that passed the publish/version contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admitted(pub PackManifest);

/// Admits a pack for a host: `recalled` is the registry flag, checked first;
/// then the source must be named and the host version must lie inside the
/// declared compatibility range.
pub fn admit(
    manifest: &PackManifest,
    host: &PackVersion,
    recalled: bool,
) -> Result<Admitted, PackRefusal> {
    if recalled {
        return Err(PackRefusal::Recalled);
    }
    if manifest.source.trim().is_empty() {
        return Err(PackRefusal::UnknownSource);
    }
    if !manifest.compat.contains(host) {
        return Err(PackRefusal::Incompatible {
            required: manifest.compat,
            host: *host,
        });
    }
    Ok(Admitted(manifest.clone()))
}
