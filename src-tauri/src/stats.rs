//! Estadísticas de juego: tiempo jugado por instancia, en este PC y en la cuenta del launcher.

use launcher_core::cloud::CloudStats;
use launcher_core::stats::InstanceStats;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::AppState;
use crate::cloud::{client, forget_if_expired, session};

type CmdResult<T> = Result<T, String>;

/// Anota una sesión terminada y, si hay cuenta del launcher, sube las cifras de esa
/// instancia. Todo es best-effort: unas estadísticas que fallan no deben molestar.
pub async fn record(app: &AppHandle, key: &str, name: &str, start: u64, secs: u64) {
    let state = app.state::<AppState>();
    let row = {
        let mut stats = state.stats.lock().await;
        if let Err(e) = stats.record(key, name, start, secs).await {
            eprintln!("no se pudieron guardar las estadísticas: {e}");
            return;
        }
        stats.get(key).map(|data| CloudStats {
            instance_key: key.to_owned(),
            device_id: stats.device_id().to_owned(),
            data: data.clone(),
        })
    };
    let Some(row) = row else { return };
    if state.cloud_session.lock().await.is_none() {
        return;
    }
    let Ok(s) = session(&state).await else { return };
    let Ok(cloud) = client(&state) else { return };
    let _ = cloud.upsert_stats(&s, &[row]).await;
}

#[derive(Serialize)]
pub struct StatsItem {
    key: String,
    #[serde(flatten)]
    stats: InstanceStats,
    /// Cuántos PCs de la cuenta han jugado a esta instancia.
    devices: usize,
}

#[derive(Serialize)]
pub struct StatsView {
    items: Vec<StatsItem>,
    /// Correo de la cuenta del launcher con la que se han sumado los PCs, si hay.
    email: Option<String>,
    /// La nube falló y solo se ven las cifras de este PC.
    sync_error: Option<String>,
}

/// Sube las cifras de este PC y baja las de toda la cuenta.
async fn sync(state: &AppState, mine: Vec<CloudStats>) -> CmdResult<Vec<CloudStats>> {
    let s = session(state).await?;
    let cloud = client(state)?;
    let r = async {
        cloud
            .upsert_stats(&s, &mine)
            .await
            .map_err(|e| e.to_string())?;
        cloud.list_stats(&s).await.map_err(|e| e.to_string())
    }
    .await;
    forget_if_expired(state, r).await
}

#[tauri::command]
pub async fn get_stats(state: State<'_, AppState>) -> CmdResult<StatsView> {
    let (device, local) = {
        let stats = state.stats.lock().await;
        (stats.device_id().to_owned(), stats.all().clone())
    };
    let signed_in = state.cloud_session.lock().await.is_some();
    let mut remote = vec![];
    let mut sync_error = None;
    if signed_in {
        let mine = local
            .iter()
            .map(|(k, v)| CloudStats {
                instance_key: k.clone(),
                device_id: device.clone(),
                data: v.clone(),
            })
            .collect();
        match sync(&state, mine).await {
            Ok(rows) => remote = rows,
            Err(e) => sync_error = Some(e),
        }
    }
    let email = state
        .cloud_session
        .lock()
        .await
        .as_ref()
        .map(|s| s.email.clone());

    let mut keys: Vec<&String> = local.keys().collect();
    keys.extend(remote.iter().map(|r| &r.instance_key));
    keys.sort();
    keys.dedup();
    let mut items: Vec<StatsItem> = keys
        .into_iter()
        .map(|key| {
            // Lo de este PC manda sobre lo que la nube tenga de él
            let others = remote
                .iter()
                .filter(|r| &r.instance_key == key && r.device_id != device)
                .map(|r| &r.data);
            let parts: Vec<&InstanceStats> = local.get(key).into_iter().chain(others).collect();
            StatsItem {
                key: key.clone(),
                devices: parts.len(),
                stats: InstanceStats::combine(parts),
            }
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.stats.total_secs));
    Ok(StatsView {
        items,
        email,
        sync_error,
    })
}
