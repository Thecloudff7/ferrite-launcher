use std::collections::BTreeMap;
use std::path::PathBuf;

use super::ProviderKind;
use super::oauth::OAuthSession;
use crate::Result;

/// Proveedores conectados en este PC, en `backup_accounts.json`.
#[derive(Debug, Clone)]
pub struct ProviderStore {
    path: PathBuf,
}

pub type Sessions = BTreeMap<ProviderKind, OAuthSession>;

impl ProviderStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub async fn load(&self) -> Sessions {
        match tokio::fs::read(&self.path).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => Sessions::new(),
        }
    }

    pub async fn save(&self, sessions: &Sessions) -> Result<()> {
        crate::download::write_atomic(&self.path, &serde_json::to_vec_pretty(sessions)?).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProviderStore::new(tmp.path().join("b.json"));
        assert!(store.load().await.is_empty());
        let mut s = Sessions::new();
        s.insert(
            ProviderKind::GoogleDrive,
            OAuthSession {
                access_token: "a".into(),
                refresh_token: "r".into(),
                expires_at: 10,
                email: "x@y.z".into(),
            },
        );
        store.save(&s).await.unwrap();
        assert_eq!(store.load().await, s);
    }
}
