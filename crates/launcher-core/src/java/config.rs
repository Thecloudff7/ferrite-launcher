//! Preferencias globales de Java.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Provider;
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JavaConfig {
    /// De dónde se descarga el Java cuando hace falta. Por defecto, Eclipse Temurin
    /// (código abierto).
    pub provider: Provider,
    /// Reutilizar un Java del sistema si su versión coincide con la que pide el juego,
    /// en vez de descargar otro.
    pub use_system: bool,
}

impl Default for JavaConfig {
    fn default() -> Self {
        Self {
            provider: Provider::default(),
            use_system: true,
        }
    }
}

impl JavaConfig {
    /// Si el archivo no existe o está corrupto se usan los valores por defecto.
    pub async fn load(path: &Path) -> Self {
        match tokio::fs::read(path).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub async fn save(&self, path: &Path) -> Result<()> {
        crate::download::write_atomic(path, &serde_json::to_vec_pretty(self)?).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_open_source_provider() {
        let c = JavaConfig::default();
        assert_eq!(c.provider, Provider::Temurin);
        assert!(c.use_system);
        // campos que faltan en el archivo -> valores por defecto
        let c: JavaConfig = serde_json::from_str(r#"{"provider":"zulu"}"#).unwrap();
        assert_eq!(c.provider, Provider::Zulu);
        assert!(c.use_system);
    }

    #[tokio::test]
    async fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("java.json");
        assert_eq!(JavaConfig::load(&path).await, JavaConfig::default());
        let cfg = JavaConfig {
            provider: Provider::Mojang,
            use_system: false,
        };
        cfg.save(&path).await.unwrap();
        assert_eq!(JavaConfig::load(&path).await, cfg);
        tokio::fs::write(&path, b"no es json").await.unwrap();
        assert_eq!(JavaConfig::load(&path).await, JavaConfig::default());
    }
}
