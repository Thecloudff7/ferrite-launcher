use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::{Error, Result};

/// Carpetas donde el launcher guarda sus datos.
///
/// Windows: `%APPDATA%\RustLauncher\data`
/// macOS:   `~/Library/Application Support/dev.thecloud.RustLauncher`
/// Linux:   `~/.local/share/rustlauncher`
#[derive(Debug, Clone)]
pub struct LauncherPaths {
    root: PathBuf,
}

impl LauncherPaths {
    pub fn from_system() -> Result<Self> {
        let dirs = ProjectDirs::from("dev", "thecloud", "RustLauncher").ok_or(Error::NoDataDir)?;
        Ok(Self::new(dirs.data_dir()))
    }

    /// Útil para tests o para un modo "portable".
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn accounts_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    /// Clave de la API de CurseForge que pega el usuario en Ajustes.
    pub fn curseforge_key_file(&self) -> PathBuf {
        self.root.join("curseforge_key")
    }

    /// Sesión de la cuenta del launcher (sincronización de instancias).
    pub fn cloud_file(&self) -> PathBuf {
        self.root.join("cloud.json")
    }

    /// Tokens de Google Drive y demás proveedores de copias. Solo en este PC.
    pub fn backup_accounts_file(&self) -> PathBuf {
        self.root.join("backup_accounts.json")
    }

    /// Zips temporales de las copias mientras se suben o se descargan.
    pub fn backup_temp_dir(&self) -> PathBuf {
        self.root.join("tmp").join("backups")
    }

    pub fn instances_dir(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn shared_dir(&self) -> PathBuf {
        // librerías, assets y versiones compartidas entre instancias
        self.root.join("meta")
    }
}
