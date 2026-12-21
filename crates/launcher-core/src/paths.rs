use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::{Error, Result};

/// Carpetas donde el launcher guarda sus datos.
///
/// Windows: `%APPDATA%\thecloud\FerriteLauncher\data`
/// macOS:   `~/Library/Application Support/dev.thecloud.FerriteLauncher`
/// Linux:   `~/.local/share/ferritelauncher`
#[derive(Debug, Clone)]
pub struct LauncherPaths {
    root: PathBuf,
}

/// Mueve la carpeta de datos de `old` a `new`. Devuelve si lo ha conseguido.
fn migrate(old: &Path, new: &Path) -> bool {
    if let Some(parent) = new.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    std::fs::rename(old, new).is_ok()
}

impl LauncherPaths {
    pub fn from_system() -> Result<Self> {
        let dirs =
            ProjectDirs::from("dev", "thecloud", "FerriteLauncher").ok_or(Error::NoDataDir)?;
        let root = dirs.data_dir().to_path_buf();
        // El launcher se llamaba «Rust Launcher»: si solo existe la carpeta vieja, se
        // mueve a la nueva. Si no se puede mover, se sigue usando la vieja.
        if !root.exists()
            && let Some(old) = ProjectDirs::from("dev", "thecloud", "RustLauncher")
            && old.data_dir().exists()
            && !migrate(old.data_dir(), &root)
        {
            return Ok(Self::new(old.data_dir()));
        }
        Ok(Self::new(root))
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

    /// Tiempo jugado por instancia. Solo en este PC (la nube guarda una copia por PC).
    pub fn stats_file(&self) -> PathBuf {
        self.root.join("stats.json")
    }

    /// Tokens de Google Drive y demás proveedores de copias. Solo en este PC.
    pub fn backup_accounts_file(&self) -> PathBuf {
        self.root.join("backup_accounts.json")
    }

    /// Zips temporales de las copias mientras se suben o se descargan.
    pub fn backup_temp_dir(&self) -> PathBuf {
        self.root.join("tmp").join("backups")
    }

    /// Preferencias de Java (proveedor, usar el Java del sistema).
    pub fn java_config_file(&self) -> PathBuf {
        self.root.join("java.json")
    }

    /// Javas que descarga el propio launcher (Temurin, Zulu...).
    pub fn managed_java_dir(&self) -> PathBuf {
        self.root.join("java")
    }

    pub fn instances_dir(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn shared_dir(&self) -> PathBuf {
        // librerías, assets y versiones compartidas entre instancias
        self.root.join("meta")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_moves_old_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("RustLauncher").join("data");
        std::fs::create_dir_all(old.join("instances")).unwrap();
        std::fs::write(old.join("accounts.json"), "{}").unwrap();
        let new = tmp.path().join("FerriteLauncher").join("data");
        assert!(migrate(&old, &new));
        assert!(!old.exists());
        assert_eq!(
            std::fs::read_to_string(new.join("accounts.json")).unwrap(),
            "{}"
        );
        assert!(new.join("instances").is_dir());
    }
}
