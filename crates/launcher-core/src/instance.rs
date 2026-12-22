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
    /// Instancia importada de Prism/MultiMC con un perfil propio (`profile.json`)
    /// en vez de versión + loader. `None` en las normales.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<CustomProfile>,
    /// Segundos UNIX.
    pub created_at: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
    /// Marcada como favorita en la biblioteca.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    /// Modpack del que salió, para poder reinstalarlo en otro PC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PackSource>,
    /// Clave en la nube si se restauró desde allí con otro id. `None` = se usa `id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_id: Option<String>,
    /// Notas libres del usuario sobre la instancia.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

impl Instance {
    /// Clave con la que se guarda en la nube.
    pub fn cloud_key(&self) -> &str {
        self.cloud_id.as_deref().unwrap_or(&self.id)
    }
}

/// Origen de un modpack instalado desde una plataforma.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "platform", rename_all = "lowercase")]
pub enum PackSource {
    Modrinth {
        project_id: String,
        version_id: String,
    },
    Curseforge {
        mod_id: u64,
        file_id: u64,
    },
}

/// Lo que se muestra de una instancia con perfil propio.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomProfile {
    /// "Forge", "Fabric"... si el perfil incluye un loader conocido.
    pub loader: Option<String>,
    pub loader_version: Option<String>,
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

impl InstanceSettings {
    pub fn validate(&self) -> Result<()> {
        if self.min_memory_mb < 256 || self.max_memory_mb < 512 {
            return Err(Error::Other(
                "la memoria mínima es 256 MB y la máxima al menos 512 MB".into(),
            ));
        }
        if self.min_memory_mb > self.max_memory_mb {
            return Err(Error::Other(
                "la memoria mínima no puede ser mayor que la máxima".into(),
            ));
        }
        Ok(())
    }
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

const ICON_FILE: &str = "icon";
const MAX_ICON_BYTES: usize = 2 * 1024 * 1024;

/// Tipo MIME de una imagen por sus primeros bytes (PNG, JPEG, WebP o GIF).
pub fn image_mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else {
        None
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

    /// Perfil de lanzamiento de las instancias importadas de Prism/MultiMC.
    pub fn profile_path(&self, id: &str) -> PathBuf {
        self.dir(id).join("profile.json")
    }

    /// Icono de la instancia (el logo del modpack), si tiene.
    pub fn icon_path(&self, id: &str) -> PathBuf {
        self.dir(id).join(ICON_FILE)
    }

    /// Guarda el icono de una instancia. Ignora lo que no sea una imagen conocida
    /// o pese demasiado: el icono es un adorno y nunca debe romper una instalación.
    pub async fn set_icon(&self, id: &str, bytes: &[u8]) -> Result<()> {
        if bytes.len() > MAX_ICON_BYTES || image_mime(bytes).is_none() {
            return Err(Error::Other("el icono no es una imagen válida".into()));
        }
        crate::download::write_atomic(&self.icon_path(id), bytes).await
    }

    /// Icono como `data:` URL lista para un `<img>`; `None` si no hay.
    pub async fn icon_data_url(&self, id: &str) -> Option<String> {
        use base64::Engine;
        if id.contains("..") || id.contains(['/', '\\']) {
            return None;
        }
        let bytes = tokio::fs::read(self.icon_path(id)).await.ok()?;
        let mime = image_mime(&bytes)?;
        Some(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }

    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.dir(id).join(".minecraft")
    }

    fn defaults_path(&self) -> PathBuf {
        self.root.join("defaults.json")
    }

    /// Ajustes con los que nacen las instancias nuevas (los de Ajustes del launcher).
    pub async fn defaults(&self) -> InstanceSettings {
        match tokio::fs::read(self.defaults_path()).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => InstanceSettings::default(),
        }
    }

    pub async fn set_defaults(&self, settings: &InstanceSettings) -> Result<()> {
        settings.validate()?;
        tokio::fs::create_dir_all(&self.root).await?;
        crate::download::write_atomic(&self.defaults_path(), &serde_json::to_vec_pretty(settings)?)
            .await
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
            group: clean_group(group),
            version: version.to_owned(),
            loader,
            settings: self.defaults().await,
            custom: None,
            created_at: crate::auth::now_secs(),
            last_played: None,
            favorite: false,
            source: None,
            cloud_id: None,
            notes: String::new(),
        };
        tokio::fs::create_dir_all(self.game_dir(&inst.id)).await?;
        self.save(&inst).await?;
        Ok(inst)
    }

    /// Cambia nombre, grupo y ajustes. El id (carpeta) no cambia.
    pub async fn update(&self, id: &str, patch: InstancePatch) -> Result<Instance> {
        let mut inst = self.get(id).await?;
        if let Some(name) = patch.name {
            let name = name.trim();
            if name.is_empty() {
                return Err(Error::Other("la instancia necesita un nombre".into()));
            }
            inst.name = name.to_owned();
        }
        if let Some(group) = patch.group {
            inst.group = clean_group(group);
        }
        if let Some(settings) = patch.settings {
            settings.validate()?;
            inst.settings = settings;
        }
        if let Some(favorite) = patch.favorite {
            inst.favorite = favorite;
        }
        if let Some(notes) = patch.notes {
            inst.notes = notes;
        }
        self.save(&inst).await?;
        Ok(inst)
    }

    /// Renombra un grupo en todas sus instancias. `None` como destino = desagrupar.
    pub async fn rename_group(&self, from: &str, to: Option<String>) -> Result<()> {
        let to = clean_group(to);
        for mut inst in self.list().await? {
            if inst.group.as_deref() == Some(from) {
                inst.group = to.clone();
                self.save(&inst).await?;
            }
        }
        Ok(())
    }

    /// Copia una instancia entera (mundos, mods, config) con otro nombre.
    pub async fn copy(&self, id: &str, new_name: &str) -> Result<Instance> {
        let src = self.get(id).await?;
        let new_id = self.unique_id(&slugify(new_name)).await;
        let (from, to) = (self.dir(id), self.dir(&new_id));
        tokio::task::spawn_blocking(move || copy_dir(&from, &to))
            .await
            .map_err(|e| Error::Other(e.to_string()))??;
        let inst = Instance {
            id: new_id,
            name: new_name.trim().to_owned(),
            created_at: crate::auth::now_secs(),
            last_played: None,
            favorite: false,
            cloud_id: None,
            notes: String::new(),
            ..src
        };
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

/// Cambios parciales: `None` = no tocar. Para `group`, `Some(None)` = quitar el grupo.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct InstancePatch {
    pub name: Option<String>,
    pub group: Option<Option<String>>,
    pub settings: Option<InstanceSettings>,
    pub favorite: Option<bool>,
    pub notes: Option<String>,
}

fn clean_group(group: Option<String>) -> Option<String> {
    group.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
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

    #[tokio::test]
    async fn icon_roundtrip_and_rejects_non_images() {
        let tmp = tempfile::tempdir().unwrap();
        let m = InstanceManager::new(tmp.path());
        let inst = m.create("Pack", "1.21.1", None, None).await.unwrap();
        assert_eq!(m.icon_data_url(&inst.id).await, None);
        assert!(m.set_icon(&inst.id, b"<html>no</html>").await.is_err());
        let png = b"\x89PNG\r\n\x1a\n0000";
        m.set_icon(&inst.id, png).await.unwrap();
        let url = m.icon_data_url(&inst.id).await.unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(m.icon_data_url("../x").await, None);
    }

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

    #[tokio::test]
    async fn groups_update_and_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = InstanceManager::new(tmp.path());
        let a = mgr
            .create("A", "1.21.1", None, Some("PvP".into()))
            .await
            .unwrap();
        let b = mgr
            .create("B", "1.21.1", None, Some("PvP".into()))
            .await
            .unwrap();
        tokio::fs::write(mgr.game_dir(&a.id).join("options.txt"), "x")
            .await
            .unwrap();

        mgr.rename_group("PvP", Some("Competitivo".into()))
            .await
            .unwrap();
        assert_eq!(
            mgr.get(&b.id).await.unwrap().group.as_deref(),
            Some("Competitivo")
        );

        let patch = InstancePatch {
            group: Some(None),
            name: Some("A2".into()),
            ..Default::default()
        };
        let a = mgr.update(&a.id, patch).await.unwrap();
        assert_eq!((a.name.as_str(), a.group.clone()), ("A2", None));
        assert!(!a.favorite);

        let fav = InstancePatch {
            favorite: Some(true),
            ..Default::default()
        };
        assert!(mgr.update(&a.id, fav).await.unwrap().favorite);
        assert!(mgr.get(&a.id).await.unwrap().favorite);

        let bad = InstanceSettings {
            min_memory_mb: 8000,
            ..Default::default()
        };
        assert!(
            mgr.update(
                &a.id,
                InstancePatch {
                    settings: Some(bad),
                    ..Default::default()
                }
            )
            .await
            .is_err()
        );

        let defaults = InstanceSettings {
            max_memory_mb: 8192,
            ..Default::default()
        };
        mgr.set_defaults(&defaults).await.unwrap();
        let d = mgr
            .create("Con defaults", "1.21.1", None, None)
            .await
            .unwrap();
        assert_eq!(d.settings.max_memory_mb, 8192);
        assert!(
            mgr.list()
                .await
                .unwrap()
                .iter()
                .all(|i| i.id != "defaults.json")
        );

        let c = mgr.copy(&a.id, "Copia").await.unwrap();
        assert_eq!(c.id, "copia");
        assert!(mgr.game_dir(&c.id).join("options.txt").exists());
    }
}
