//! Comandos que la interfaz llama con `invoke(...)`.

use launcher_core::auth::{Account, AccountKind, DeviceCode, MicrosoftAuth};
use serde::Serialize;
use tauri::State;
use uuid::Uuid;

use crate::AppState;

/// Los errores viajan a la interfaz como texto legible.
type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Lo que ve la interfaz de una cuenta: nunca incluye tokens.
#[derive(Serialize)]
pub struct AccountView {
    uuid: Uuid,
    username: String,
    kind: &'static str,
    active: bool,
}

#[derive(Serialize)]
pub struct AccountsView {
    accounts: Vec<AccountView>,
    microsoft_available: bool,
}

async fn view(state: &AppState) -> AccountsView {
    let store = state.accounts.lock().await;
    AccountsView {
        accounts: store
            .accounts
            .iter()
            .map(|a| AccountView {
                uuid: a.uuid,
                username: a.username.clone(),
                kind: match a.kind {
                    AccountKind::Microsoft { .. } => "microsoft",
                    AccountKind::Offline => "offline",
                },
                active: store.active == Some(a.uuid),
            })
            .collect(),
        microsoft_available: state.ms_client_id.is_some(),
    }
}

fn ms_auth(state: &AppState) -> CmdResult<MicrosoftAuth> {
    let id = state.ms_client_id.clone().unwrap_or_default();
    MicrosoftAuth::new(state.http.clone(), id).map_err(err)
}

async fn save_account(state: &AppState, account: Account) -> CmdResult<()> {
    let mut store = state.accounts.lock().await;
    store.upsert(account);
    store.save().await.map_err(err)
}

#[tauri::command]
pub async fn list_accounts(state: State<'_, AppState>) -> CmdResult<AccountsView> {
    Ok(view(&state).await)
}

#[tauri::command]
pub async fn add_offline_account(
    state: State<'_, AppState>,
    username: String,
) -> CmdResult<AccountsView> {
    let account = Account::offline(username.trim()).map_err(err)?;
    save_account(&state, account).await?;
    Ok(view(&state).await)
}

#[tauri::command]
pub async fn start_microsoft_login(state: State<'_, AppState>) -> CmdResult<DeviceCode> {
    ms_auth(&state)?.start_device_login().await.map_err(err)
}

/// Bloquea hasta que el usuario acepta en el navegador (o caduca el código).
#[tauri::command]
pub async fn finish_microsoft_login(
    state: State<'_, AppState>,
    code: DeviceCode,
) -> CmdResult<AccountsView> {
    let account = ms_auth(&state)?
        .finish_device_login(&code)
        .await
        .map_err(err)?;
    save_account(&state, account).await?;
    Ok(view(&state).await)
}

/// Renueva el token de la cuenta activa si está a punto de caducar.
#[tauri::command]
pub async fn refresh_active_account(state: State<'_, AppState>) -> CmdResult<AccountsView> {
    let active = state.accounts.lock().await.active().cloned();
    if let Some(account) = active {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if account.is_microsoft() && account.needs_refresh(now) {
            let refreshed = ms_auth(&state)?.refresh(&account).await.map_err(err)?;
            save_account(&state, refreshed).await?;
        }
    }
    Ok(view(&state).await)
}

#[tauri::command]
pub async fn remove_account(state: State<'_, AppState>, uuid: Uuid) -> CmdResult<AccountsView> {
    {
        let mut store = state.accounts.lock().await;
        store.remove(uuid);
        store.save().await.map_err(err)?;
    }
    Ok(view(&state).await)
}

#[tauri::command]
pub async fn set_active_account(state: State<'_, AppState>, uuid: Uuid) -> CmdResult<AccountsView> {
    {
        let mut store = state.accounts.lock().await;
        if !store.set_active(uuid) {
            return Err("esa cuenta no existe".into());
        }
        store.save().await.map_err(err)?;
    }
    Ok(view(&state).await)
}

#[tauri::command]
pub fn data_dir(state: State<'_, AppState>) -> String {
    state.paths.root().display().to_string()
}
