//! Núcleo del launcher.
//!
//! Todo lo que no es interfaz vive aquí (cuentas, descargas, instancias),
//! para poder probarlo sin Tauri y reutilizarlo con otra UI en el futuro.

pub mod auth;
pub mod backup;
pub mod cloud;
pub mod content;
pub mod curseforge;
pub mod download;
pub mod error;
pub mod forge;
pub mod install;
pub mod instance;
pub mod java;
mod keychain;
pub mod launch;
pub mod loader;
pub mod manual;
pub mod meta;
pub mod modrinth;
pub mod os;
pub mod packs;
pub mod paths;
pub mod prism;
pub mod secret;
pub mod servers;
pub mod stats;
pub mod usage;

pub use error::{Error, Result};
