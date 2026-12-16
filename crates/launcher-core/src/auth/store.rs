use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Account;
use crate::Result;

/// Lista de cuentas guardada en `accounts.json`.
///
/// TODO: mover los tokens al llavero del sistema (crate `keyring`).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AccountStore {
    pub accounts: Vec<Account>,
    pub active: Option<Uuid>,
    #[serde(skip)]
    path: PathBuf,
}

impl AccountStore {
    pub async fn load(path: PathBuf) -> Result<Self> {
        let mut store = match tokio::fs::read(&path).await {
            Ok(bytes) => serde_json::from_slice::<Self>(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        store.path = path;
        Ok(store)
    }

    pub async fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        // Escribir a un temporal y renombrar para no dejar el archivo a medias.
        let tmp = self.path.with_extension("json.tmp");
        tokio::fs::write(&tmp, serde_json::to_vec_pretty(self)?).await?;
        tokio::fs::rename(&tmp, &self.path).await?;
        Ok(())
    }

    /// Añade o actualiza (mismo UUID) y la marca como activa.
    pub fn upsert(&mut self, account: Account) {
        let id = account.uuid;
        match self.accounts.iter_mut().find(|a| a.uuid == id) {
            Some(existing) => *existing = account,
            None => self.accounts.push(account),
        }
        self.active = Some(id);
    }

    pub fn remove(&mut self, id: Uuid) {
        self.accounts.retain(|a| a.uuid != id);
        if self.active == Some(id) {
            self.active = self.accounts.first().map(|a| a.uuid);
        }
    }

    pub fn set_active(&mut self, id: Uuid) -> bool {
        let exists = self.accounts.iter().any(|a| a.uuid == id);
        if exists {
            self.active = Some(id);
        }
        exists
    }

    pub fn active(&self) -> Option<&Account> {
        let id = self.active?;
        self.accounts.iter().find(|a| a.uuid == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn roundtrip_and_active_handling() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");

        let mut store = AccountStore::load(path.clone()).await.unwrap();
        assert!(store.accounts.is_empty());

        let steve = Account::offline("Steve").unwrap();
        let alex = Account::offline("Alex").unwrap();
        store.upsert(steve.clone());
        store.upsert(alex.clone());
        assert_eq!(store.active().unwrap().username, "Alex");
        store.save().await.unwrap();

        let mut loaded = AccountStore::load(path).await.unwrap();
        assert_eq!(loaded.accounts, vec![steve.clone(), alex.clone()]);
        loaded.remove(alex.uuid);
        assert_eq!(loaded.active, Some(steve.uuid));
    }
}
