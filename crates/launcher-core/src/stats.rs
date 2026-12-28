//! Estadísticas de juego: cuánto se juega cada instancia.
//!
//! El tiempo se mide desde que arranca el proceso de Minecraft hasta que termina.
//! Se guarda en `stats.json` de este PC. Si hay sesión de la cuenta del launcher,
//! cada PC sube sus propias cifras (una fila por instancia y PC) y al consultarlas
//! se suman las de todos los PCs, así nada se cuenta dos veces ni se pisa.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::Result;

/// Sesiones recientes que se conservan por instancia y PC.
pub const MAX_SESSIONS: usize = 30;

/// Una sesión de juego.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlaySession {
    /// Segundos UNIX en los que arrancó el juego.
    pub start: u64,
    /// Duración en segundos.
    pub secs: u64,
}

/// Cifras de una instancia (en un PC, o sumadas de varios).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstanceStats {
    /// Nombre de la instancia la última vez que se jugó (para las que ya no están en este PC).
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub launches: u64,
    #[serde(default)]
    pub total_secs: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
    /// Las más recientes al final.
    #[serde(default)]
    pub sessions: Vec<PlaySession>,
}

impl InstanceStats {
    fn record(&mut self, start: u64, secs: u64) {
        self.launches += 1;
        self.total_secs += secs;
        self.last_played = Some(self.last_played.map_or(start, |l| l.max(start)));
        self.sessions.push(PlaySession { start, secs });
        trim(&mut self.sessions);
    }

    /// Suma las cifras de varios PCs.
    pub fn combine<'a>(parts: impl IntoIterator<Item = &'a InstanceStats>) -> Self {
        let mut out = Self::default();
        let mut newest = None;
        for p in parts {
            if p.name.is_some() && (newest.is_none() || p.last_played >= newest) {
                newest = p.last_played;
                out.name = p.name.clone();
            }
            out.launches += p.launches;
            out.total_secs += p.total_secs;
            out.last_played = out.last_played.max(p.last_played);
            out.sessions.extend_from_slice(&p.sessions);
        }
        trim(&mut out.sessions);
        out
    }
}

fn trim(sessions: &mut Vec<PlaySession>) {
    sessions.sort_by_key(|s| s.start);
    if sessions.len() > MAX_SESSIONS {
        sessions.drain(..sessions.len() - MAX_SESSIONS);
    }
}

/// Lo que hay en `stats.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatsFile {
    /// Identifica este PC en la nube.
    #[serde(default)]
    pub device_id: String,
    /// Por clave de nube de la instancia.
    #[serde(default)]
    pub instances: BTreeMap<String, InstanceStats>,
}

/// Estadísticas guardadas en disco.
#[derive(Debug)]
pub struct StatsStore {
    path: PathBuf,
    data: StatsFile,
}

impl StatsStore {
    /// Lee el archivo; si no existe o está roto empieza de cero.
    pub async fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut data: StatsFile = match tokio::fs::read(&path).await {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => StatsFile::default(),
        };
        if data.device_id.is_empty() {
            data.device_id = uuid::Uuid::new_v4().to_string();
        }
        Self { path, data }
    }

    pub fn device_id(&self) -> &str {
        &self.data.device_id
    }

    pub fn all(&self) -> &BTreeMap<String, InstanceStats> {
        &self.data.instances
    }

    pub fn get(&self, key: &str) -> Option<&InstanceStats> {
        self.data.instances.get(key)
    }

    /// Anota una sesión y guarda el archivo. Antes lo vuelve a leer: la app y la versión de
    /// terminal comparten `stats.json` y ninguna debe pisar lo que haya anotado la otra.
    pub async fn record(&mut self, key: &str, name: &str, start: u64, secs: u64) -> Result<()> {
        if let Ok(bytes) = tokio::fs::read(&self.path).await
            && let Ok(disk) = serde_json::from_slice::<StatsFile>(&bytes)
            && !disk.device_id.is_empty()
        {
            self.data = disk;
        }
        let entry = self.data.instances.entry(key.to_owned()).or_default();
        entry.name = Some(name.to_owned());
        entry.record(start, secs);
        self.save().await
    }

    pub async fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        crate::download::write_atomic(&self.path, &serde_json::to_vec_pretty(&self.data)?).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_and_persists() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("stats.json");
        let mut store = StatsStore::load(&path).await;
        let id = store.device_id().to_owned();
        assert!(!id.is_empty());
        store.record("pack", "Pack", 100, 60).await.unwrap();
        store.record("pack", "Pack", 500, 30).await.unwrap();
        store.record("otro", "Otro", 50, 5).await.unwrap();

        let again = StatsStore::load(&path).await;
        assert_eq!(again.device_id(), id);
        let s = again.get("pack").unwrap();
        assert_eq!(
            (s.launches, s.total_secs, s.last_played),
            (2, 90, Some(500))
        );
        assert_eq!(s.sessions.len(), 2);
        assert_eq!(s.name.as_deref(), Some("Pack"));
        assert_eq!(again.all().len(), 2);
    }

    #[tokio::test]
    async fn two_open_stores_do_not_overwrite_each_other() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("stats.json");
        let mut app = StatsStore::load(&path).await;
        let mut terminal = StatsStore::load(&path).await;
        terminal.record("pack", "Pack", 100, 60).await.unwrap();
        app.record("pack", "Pack", 500, 30).await.unwrap();

        let s = StatsStore::load(&path).await;
        assert_eq!(s.get("pack").unwrap().total_secs, 90);
    }

    #[tokio::test]
    async fn broken_file_starts_fresh() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("stats.json");
        tokio::fs::write(&path, b"{no es json").await.unwrap();
        assert!(StatsStore::load(&path).await.all().is_empty());
    }

    #[test]
    fn keeps_only_recent_sessions() {
        let mut s = InstanceStats::default();
        for i in 0..(MAX_SESSIONS as u64 + 5) {
            s.record(i * 10, 1);
        }
        assert_eq!(s.launches, MAX_SESSIONS as u64 + 5);
        assert_eq!(s.sessions.len(), MAX_SESSIONS);
        assert_eq!(s.sessions[0].start, 50);
    }

    #[test]
    fn combines_devices() {
        let named = |name: &str| InstanceStats {
            name: Some(name.into()),
            ..Default::default()
        };
        let mut a = named("Viejo");
        a.record(100, 60);
        let mut b = named("Nuevo");
        b.record(300, 40);
        b.record(50, 10);
        let c = InstanceStats::combine([&a, &b]);
        assert_eq!(
            (c.launches, c.total_secs, c.last_played),
            (3, 110, Some(300))
        );
        let starts: Vec<_> = c.sessions.iter().map(|s| s.start).collect();
        assert_eq!(starts, [50, 100, 300]);
        assert_eq!(c.name.as_deref(), Some("Nuevo"));
        assert_eq!(InstanceStats::combine([]), InstanceStats::default());
    }

    #[test]
    fn old_files_without_fields_load() {
        let s: InstanceStats = serde_json::from_str("{}").unwrap();
        assert_eq!(s, InstanceStats::default());
    }
}
