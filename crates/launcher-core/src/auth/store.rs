use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Account;
use crate::Result;
use crate::secret::Vault;

/// Lista de cuentas, en `accounts.json` (o `accounts.json.enc`, ver [`Vault`]).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AccountStore {
    pub accounts: Vec<Account>,
    pub active: Option<Uuid>,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    vault: Vault,
}

impl AccountStore {
    pub async fn load(path: PathBuf, vault: Vault) -> Result<Self> {
        let mut store = vault.load(&path, Self::merge).await?.unwrap_or_default();
        store.path = path;
        store.vault = vault;
        Ok(store)
    }

    pub async fn save(&self) -> Result<()> {
        self.vault.save(&self.path, self).await
    }

    /// Añade las cuentas de `old` que no estén.
    fn merge(&mut self, old: Self) {
        for account in old.accounts {
            if !self.accounts.iter().any(|a| a.uuid == account.uuid) {
                self.accounts.push(account);
            }
        }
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

        let mut store = AccountStore::load(path.clone(), Vault::default())
            .await
            .unwrap();
        assert!(store.accounts.is_empty());

        let steve = Account::offline("Steve").unwrap();
        let alex = Account::offline("Alex").unwrap();
        store.upsert(steve.clone());
        store.upsert(alex.clone());
        assert_eq!(store.active().unwrap().username, "Alex");
        store.save().await.unwrap();

        let mut loaded = AccountStore::load(path, Vault::default()).await.unwrap();
        assert_eq!(loaded.accounts, vec![steve.clone(), alex.clone()]);
        loaded.remove(alex.uuid);
        assert_eq!(loaded.active, Some(steve.uuid));

        // Solo se añaden las que faltan y sigue activa la misma
        loaded.merge(store);
        assert_eq!(loaded.accounts, vec![steve.clone(), alex]);
        assert_eq!(loaded.active, Some(steve.uuid));
    }
}
