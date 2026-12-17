//! Instancias: cada una es una carpeta con su propio `.minecraft`.
//!
//! ```text
//! instances/
//!   mi-survival/
//!     instance.json
//!     .minecraft/      <- saves, mods, config, resourcepacks...
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::loader::LoaderSpec;
use crate::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Instance {
    /// Nombre de la carpeta; no cambia aunque se renombre la instancia.
    pub id: String,
    pub name: String,
    /// Grupo en el que se muestra (p. ej. "Modpacks", "Vanilla"). `None` = sin grupo.
    #[serde(default)]
    pub group: Option<String>,
    /// Versión de Minecraft (`1.21.1`).
    pub version: String,
    /// Fabric/Quilt; `None` = vanilla.
    #[serde(default)]
    pub loader: Option<LoaderSpec>,
    #[serde(default)]
    pub settings: InstanceSettings,
    /// Segundos UNIX.
    pub created_at: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstanceSettings {
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    /// Ruta a un `java` propio; `None` = runtime automático de Mojang.
    pub java_path: Option<PathBuf>,
    #[serde(default)]
    pub extra_jvm_args: Vec<String>,
}

impl Default for InstanceSettings {
    fn default() -> Self {
        Self {
            min_memory_mb: 512,
            max_memory_mb: 4096,
            java_path: None,
            extra_jvm_args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstanceManager {
    root: PathBuf,
}

impl InstanceManager {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.dir(id).join(".minecraft")
    }

    pub async fn list(&self) -> Result<Vec<Instance>> {
        let mut out = Vec::new();
        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e.into()),
        };
        while let Some(entry) = entries.next_entry().await? {
            let file = entry.path().join("instance.json");
            // Una instancia rota no debe impedir ver las demás.
            if let Ok(bytes) = tokio::fs::read(&file).await
                && let Ok(inst) = serde_json::from_slice::<Instance>(&bytes)
            {
                out.push(inst);
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    }

    pub async fn get(&self, id: &str) -> Result<Instance> {
        let bytes = tokio::fs::read(self.dir(id).join("instance.json"))
            .await
            .map_err(|_| Error::UnknownInstance(id.to_owned()))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn save(&self, inst: &Instance) -> Result<()> {
        let path = self.dir(&inst.id).join("instance.json");
        crate::download::write_atomic(&path, &serde_json::to_vec_pretty(inst)?).await
    }

    pub async fn create(
        &self,
        name: &str,
        version: &str,
        loader: Option<LoaderSpec>,
        group: Option<String>,
    ) -> Result<Instance> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Other("la instancia necesita un nombre".into()));
        }
        let id = self.unique_id(&slugify(name)).await;
        let inst = Instance {
            id,
            name: name.to_owned(),
            group: group.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty()),
            version: version.to_owned(),
            loader,
            settings: InstanceSettings::default(),
            created_at: crate::auth::now_secs(),
            last_played: None,
        };
        tokio::fs::create_dir_all(self.game_dir(&inst.id)).await?;
        self.save(&inst).await?;
        Ok(inst)
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        let dir = self.dir(id);
        // Comprobación de seguridad: solo borrar carpetas con instance.json dentro del root.
        if !dir.starts_with(&self.root) || id.contains("..") || !dir.join("instance.json").exists()
        {
            return Err(Error::UnknownInstance(id.to_owned()));
        }
        tokio::fs::remove_dir_all(dir).await?;
        Ok(())
    }

    async fn unique_id(&self, base: &str) -> String {
        let base = if base.is_empty() { "instancia" } else { base };
        let mut id = base.to_owned();
        let mut n = 2;
        while exists(&self.dir(&id)).await {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }
}

async fn exists(p: &Path) -> bool {
    tokio::fs::try_exists(p).await.unwrap_or(false)
}

/// "Mi Survival 1.21!" -> "mi-survival-1-21"
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(48).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Mi Survival 1.21!"), "mi-survival-1-21");
        assert_eq!(slugify("¡¡¡"), "");
    }

    #[tokio::test]
    async fn create_list_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = InstanceManager::new(tmp.path());

        let a = mgr
            .create("Survival", "1.21.1", None, Some(" Vanilla ".into()))
            .await
            .unwrap();
        let b = mgr.create("Survival", "1.20.1", None, None).await.unwrap();
        assert_eq!(a.id, "survival");
        assert_eq!(b.id, "survival-2");
        assert_eq!(a.group.as_deref(), Some("Vanilla"));
        assert!(mgr.game_dir(&a.id).is_dir());

        assert_eq!(mgr.list().await.unwrap().len(), 2);
        mgr.delete(&a.id).await.unwrap();
        assert_eq!(mgr.list().await.unwrap(), vec![b]);
        assert!(mgr.delete("../etc").await.is_err());
    }
}
