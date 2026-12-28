//! Cuentas de Minecraft: Microsoft (online) y offline.

mod microsoft;
mod offline;
mod store;

pub(crate) use microsoft::now_secs;
pub use microsoft::{DeviceCode, MicrosoftAuth};
pub use offline::offline_uuid;
pub use store::AccountStore;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Client ID de la app de Azure del proyecto. No es secreto: va dentro de la app.
/// Se puede cambiar con la variable `MC_LAUNCHER_MS_CLIENT_ID`.
pub const DEFAULT_MS_CLIENT_ID: &str = "1493a1ad-76e7-4b54-a896-e890f510ee42";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccountKind {
    Microsoft {
        /// Token de Minecraft que se pasa al juego como `--accessToken`.
        access_token: String,
        /// Segundos UNIX en los que caduca `access_token`.
        expires_at: u64,
        /// Refresh token de Microsoft para renovar sin volver a iniciar sesión.
        refresh_token: String,
    },
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Account {
    pub uuid: Uuid,
    pub username: String,
    #[serde(flatten)]
    pub kind: AccountKind,
}

impl Account {
    pub fn offline(username: &str) -> Result<Self, AuthError> {
        offline::validate_username(username)?;
        Ok(Self {
            uuid: offline_uuid(username),
            username: username.to_owned(),
            kind: AccountKind::Offline,
        })
    }

    pub fn is_microsoft(&self) -> bool {
        matches!(self.kind, AccountKind::Microsoft { .. })
    }

    /// `true` si el token caduca en menos de 5 minutos.
    pub fn needs_refresh(&self, now: u64) -> bool {
        match &self.kind {
            AccountKind::Microsoft { expires_at, .. } => now + 300 >= *expires_at,
            AccountKind::Offline => false,
        }
    }
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("nombre de usuario inválido: usa de 3 a 16 caracteres (letras, números o _)")]
    InvalidUsername,
    #[error("falta el client ID de Azure (variable MC_LAUNCHER_MS_CLIENT_ID)")]
    MissingClientId,
    #[error("el código de inicio de sesión caducó, vuelve a intentarlo")]
    DeviceCodeExpired,
    #[error("has cancelado el inicio de sesión")]
    Declined,
    #[error(
        "esta cuenta de Microsoft no tiene cuenta de Xbox; créala en xbox.com e inténtalo de nuevo"
    )]
    NoXboxAccount,
    #[error("Xbox Live no está disponible en tu país")]
    XboxUnavailableInRegion,
    #[error("cuenta infantil: un adulto debe añadirla a una familia de Microsoft")]
    ChildAccount,
    #[error("esta cuenta no tiene Minecraft: Java Edition")]
    NoMinecraftLicense,
    #[error(
        "la API de Minecraft rechazó el client ID (¿la app de Azure está aprobada por Mojang?)"
    )]
    AppNotApproved,
    #[error("error de autenticación: {0}")]
    Other(String),
}
