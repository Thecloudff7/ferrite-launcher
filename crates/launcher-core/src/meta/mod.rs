//! Metadatos de Mojang: lista de versiones y JSON de cada versión.

pub mod manifest;
pub mod rules;
pub mod version;

pub use manifest::{VersionManifest, VersionSummary, VersionType};
pub use version::VersionInfo;
