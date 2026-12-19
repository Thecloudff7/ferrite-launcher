//! Copias de los mundos y la configuración de las instancias en la nube del usuario
//! (Google Drive; OneDrive y Dropbox irían como otra variante de [`Provider`]).
//!
//! Los archivos pesados van a la cuenta del propio usuario, no a Supabase. Cada copia
//! lleva la clave de la instancia (`Instance::cloud_key`), la misma que usa la cuenta
//! del launcher: al instalar la instancia en otro PC, sus copias aparecen con ella.
//! Los tokens de los proveedores solo se guardan en este PC.

pub mod archive;
pub mod google;
pub mod oauth;
pub mod store;

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use archive::{BackupMeta, BackupScope, RestoreReport, WorldInfo};
pub use oauth::{OAuthSession, PendingLogin};
pub use store::{ProviderStore, Sessions};

use crate::Result;

/// `progress(hechos, total)` en bytes.
pub type Progress<'a> = &'a (dyn Fn(u64, u64) + Send + Sync);

/// Servicios donde se pueden guardar copias.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    GoogleDrive,
}

impl ProviderKind {
    pub const ALL: &[ProviderKind] = &[ProviderKind::GoogleDrive];

    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::GoogleDrive => "Google Drive",
        }
    }

    /// Mensaje de error que significa "hay que volver a conectar".
    pub fn expired_message(self) -> &'static str {
        match self {
            ProviderKind::GoogleDrive => google::SESSION_EXPIRED,
        }
    }
}

/// Una copia guardada en la nube.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RemoteBackup {
    /// Id del archivo en el proveedor.
    pub id: String,
    pub name: String,
    /// Tamaño comprimido.
    pub size: u64,
    #[serde(flatten)]
    pub meta: BackupMeta,
}

/// Un proveedor configurado. Todos ofrecen lo mismo: login en el navegador,
/// listar, subir, descargar y borrar archivos.
#[derive(Debug, Clone)]
pub enum Provider {
    GoogleDrive(google::GoogleDrive),
}

impl Provider {
    pub fn kind(&self) -> ProviderKind {
        match self {
            Provider::GoogleDrive(_) => ProviderKind::GoogleDrive,
        }
    }

    pub async fn begin_login(&self) -> Result<PendingLogin> {
        match self {
            Provider::GoogleDrive(g) => g.begin_login().await,
        }
    }

    pub async fn finish_login(&self, pending: &PendingLogin, now: u64) -> Result<OAuthSession> {
        match self {
            Provider::GoogleDrive(g) => g.finish_login(pending, now).await,
        }
    }

    pub async fn refresh(&self, s: &OAuthSession, now: u64) -> Result<OAuthSession> {
        match self {
            Provider::GoogleDrive(g) => g.refresh(s, now).await,
        }
    }

    pub async fn revoke(&self, s: &OAuthSession) {
        match self {
            Provider::GoogleDrive(g) => g.revoke(s).await,
        }
    }

    pub async fn list(&self, token: &str) -> Result<Vec<RemoteBackup>> {
        match self {
            Provider::GoogleDrive(g) => g.list(token).await,
        }
    }

    pub async fn upload(
        &self,
        token: &str,
        path: &Path,
        name: &str,
        meta: &BackupMeta,
        progress: Progress<'_>,
    ) -> Result<RemoteBackup> {
        match self {
            Provider::GoogleDrive(g) => g.upload(token, path, name, meta, progress).await,
        }
    }

    pub async fn download(
        &self,
        token: &str,
        id: &str,
        dest: &Path,
        progress: Progress<'_>,
    ) -> Result<()> {
        match self {
            Provider::GoogleDrive(g) => g.download(token, id, dest, progress).await,
        }
    }

    pub async fn delete(&self, token: &str, id: &str) -> Result<()> {
        match self {
            Provider::GoogleDrive(g) => g.delete(token, id).await,
        }
    }
}

/// Nombre del archivo en la nube: «Mi survival 2026-12-18 23.40.zip».
/// `stamp` es la fecha local que manda la interfaz; se limpian los caracteres raros.
pub fn file_name(instance_name: &str, stamp: &str) -> String {
    let clean = |s: &str| {
        s.chars()
            .map(|c| {
                if c.is_control() || "/\\:*?\"<>|".contains(c) {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let stamp = clean(stamp);
    let name = clean(instance_name);
    if stamp.is_empty() {
        format!("{name}.zip")
    } else {
        format!("{name} {stamp}.zip")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            file_name("Mi: pack", "2026-12-18 23.40"),
            "Mi- pack 2026-12-18 23.40.zip"
        );
        assert_eq!(file_name("A", " "), "A.zip");
        assert_eq!(
            serde_json::to_string(&ProviderKind::GoogleDrive).unwrap(),
            "\"google_drive\""
        );
    }
}
