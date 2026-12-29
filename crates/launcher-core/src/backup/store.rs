use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::Mutex;

use super::ProviderKind;
use super::oauth::OAuthSession;
use crate::secret::Vault;
use crate::{Error, Result};

/// Proveedores conectados en este PC, en `backup_accounts.json`.
#[derive(Debug, Clone)]
pub struct ProviderStore {
    path: PathBuf,
    vault: Vault,
}

pub type Sessions = BTreeMap<ProviderKind, OAuthSession>;

impl ProviderStore {
    pub fn new(path: impl Into<PathBuf>, vault: Vault) -> Self {
        let path = path.into();
        Self { path, vault }
    }

    pub async fn load(&self) -> Sessions {
        let merge = |new: &mut Sessions, old| {
            for (kind, session) in old {
                new.entry(kind).or_insert(session);
            }
        };
        let loaded = self.vault.load(&self.path, merge).await;
        loaded.ok().flatten().unwrap_or_default()
    }

    pub async fn save(&self, sessions: &Sessions) -> Result<()> {
        self.vault.save(&self.path, sessions).await
    }
}

/// Lo máximo que se espera al proveedor: mientras tanto las sesiones están bloqueadas.
const REFRESH_TIMEOUT: Duration = Duration::from_secs(30);

/// Token válido de `kind`, renovado con `refresh` si hacía falta. El bloqueo dura hasta
/// guardar la sesión nueva: si dos copias lo piden a la vez, solo se renueva una vez.
pub async fn valid_token(
    store: &ProviderStore,
    sessions: &Mutex<Sessions>,
    kind: ProviderKind,
    now: u64,
    refresh: impl AsyncFnOnce(&OAuthSession) -> Result<OAuthSession>,
) -> Result<String> {
    let mut sessions = sessions.lock().await;
    let current = sessions
        .get(&kind)
        .ok_or_else(|| Error::Other(format!("conecta {} primero", kind.label())))?;
    if !current.needs_refresh(now) {
        return Ok(current.access_token.clone());
    }
    let result = tokio::time::timeout(REFRESH_TIMEOUT, refresh(current))
        .await
        .unwrap_or_else(|_| Err(Error::Other(format!("{} no responde", kind.label()))));
    match result {
        Ok(fresh) => {
            let token = fresh.access_token.clone();
            sessions.insert(kind, fresh);
            store.save(&sessions).await?;
            Ok(token)
        }
        Err(e) => {
            // El proveedor ya no acepta la sesión: hay que volver a conectar
            if e.to_string() == kind.expired_message() {
                sessions.remove(&kind);
                store.save(&sessions).await?;
            }
            Err(e)
        }
    }
}

/// Olvida la sesión si sigue siendo la de `token`. Si otra operación ya la renovó o el
/// usuario volvió a conectar, la nueva se conserva.
pub async fn forget_token(
    store: &ProviderStore,
    sessions: &Mutex<Sessions>,
    kind: ProviderKind,
    token: &str,
) -> Result<()> {
    let mut sessions = sessions.lock().await;
    if sessions.get(&kind).is_some_and(|s| s.access_token == token) {
        sessions.remove(&kind);
        store.save(&sessions).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const KIND: ProviderKind = ProviderKind::GoogleDrive;

    fn session(token: &str, expires_at: u64) -> OAuthSession {
        OAuthSession {
            access_token: token.into(),
            refresh_token: "r".into(),
            expires_at,
            email: String::new(),
        }
    }

    #[tokio::test]
    async fn simultaneous_requests_refresh_once() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProviderStore::new(tmp.path().join("b.json"), Vault::default());
        let sessions = Mutex::new(Sessions::from([(KIND, session("viejo", 10))]));
        let calls = AtomicU32::new(0);
        let get = || {
            valid_token(&store, &sessions, KIND, 100, async |_| {
                calls.fetch_add(1, Ordering::Relaxed);
                tokio::time::sleep(Duration::from_millis(20)).await;
                Ok(session("nuevo", 10_000))
            })
        };
        let (a, b) = tokio::join!(get(), get());
        assert_eq!((a.unwrap(), b.unwrap()), ("nuevo".into(), "nuevo".into()));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(store.load().await[&KIND].access_token, "nuevo");
    }

    #[tokio::test]
    async fn only_a_rejected_session_is_forgotten() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProviderStore::new(tmp.path().join("b.json"), Vault::default());
        let sessions = Mutex::new(Sessions::from([(KIND, session("viejo", 10))]));
        let fail = async |msg: &str| {
            valid_token(&store, &sessions, KIND, 100, async |_| {
                Err(Error::Other(msg.into()))
            })
            .await
        };
        assert!(fail("sin conexión").await.is_err());
        assert!(sessions.lock().await.contains_key(&KIND));
        assert!(fail(KIND.expired_message()).await.is_err());
        assert!(sessions.lock().await.is_empty());
    }

    #[tokio::test]
    async fn late_rejection_keeps_the_new_session() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProviderStore::new(tmp.path().join("b.json"), Vault::default());
        let sessions = Mutex::new(Sessions::from([(KIND, session("nuevo", 10))]));
        forget_token(&store, &sessions, KIND, "viejo")
            .await
            .unwrap();
        assert!(sessions.lock().await.contains_key(&KIND));
        forget_token(&store, &sessions, KIND, "nuevo")
            .await
            .unwrap();
        assert!(sessions.lock().await.is_empty());
    }

    #[tokio::test]
    async fn roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProviderStore::new(tmp.path().join("b.json"), Vault::default());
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
