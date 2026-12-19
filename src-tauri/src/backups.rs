//! Copias de los mundos en la nube del usuario (Google Drive por ahora).
//!
//! Los tokens del proveedor se guardan solo en este PC. Las copias llevan la clave de
//! la instancia en la cuenta del launcher, así aparecen con ella en otro PC.

use std::path::PathBuf;
use std::sync::Arc;

use launcher_core::backup::{
    self, BackupMeta, BackupScope, OAuthSession, Provider, ProviderKind, RemoteBackup,
    RestoreReport, WorldInfo,
};
use launcher_core::instance::Instance;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Notify;

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct ProviderStatus {
    kind: ProviderKind,
    label: &'static str,
    /// `false` si esta versión se compiló sin cliente OAuth para el proveedor.
    available: bool,
    /// Cuenta conectada.
    connected: bool,
    email: Option<String>,
}

#[derive(Serialize, Clone)]
struct BackupProgress<'a> {
    instance_id: &'a str,
    /// compressing | uploading | downloading | extracting
    stage: &'a str,
    done: u64,
    total: u64,
}

fn provider(state: &AppState, kind: ProviderKind) -> CmdResult<&Provider> {
    state
        .backup_providers
        .iter()
        .find(|p| p.kind() == kind)
        .ok_or_else(|| {
            format!(
                "esta versión del launcher no tiene {} configurado",
                kind.label()
            )
        })
}

async fn statuses(state: &AppState) -> Vec<ProviderStatus> {
    let sessions = state.backup_sessions.lock().await;
    ProviderKind::ALL
        .iter()
        .map(|&kind| {
            let s = sessions.get(&kind);
            ProviderStatus {
                kind,
                label: kind.label(),
                available: provider(state, kind).is_ok(),
                connected: s.is_some(),
                email: s.map(|s| s.email.clone()).filter(|e| !e.is_empty()),
            }
        })
        .collect()
}

async fn forget_session(state: &AppState, kind: ProviderKind) -> CmdResult<()> {
    let mut sessions = state.backup_sessions.lock().await;
    sessions.remove(&kind);
    state.backup_store.save(&sessions).await.map_err(err)
}

/// Token válido, renovado si hacía falta.
async fn token(state: &AppState, kind: ProviderKind) -> CmdResult<String> {
    let p = provider(state, kind)?;
    let current = state
        .backup_sessions
        .lock()
        .await
        .get(&kind)
        .cloned()
        .ok_or_else(|| format!("conecta {} primero", kind.label()))?;
    let now = crate::now_secs();
    if !current.needs_refresh(now) {
        return Ok(current.access_token);
    }
    match p.refresh(&current, now).await {
        Ok(fresh) => {
            let mut sessions = state.backup_sessions.lock().await;
            sessions.insert(kind, fresh.clone());
            state.backup_store.save(&sessions).await.map_err(err)?;
            Ok(fresh.access_token)
        }
        Err(e) => {
            let msg = err(e);
            if msg == kind.expired_message() {
                forget_session(state, kind).await?;
            }
            Err(msg)
        }
    }
}

/// Si el proveedor rechaza el token, la conexión guardada ya no sirve.
async fn forget_if_expired<T>(
    state: &AppState,
    kind: ProviderKind,
    r: CmdResult<T>,
) -> CmdResult<T> {
    if r.as_ref().is_err_and(|e| e == kind.expired_message()) {
        forget_session(state, kind).await?;
    }
    r
}

#[tauri::command]
pub async fn backup_providers(state: State<'_, AppState>) -> CmdResult<Vec<ProviderStatus>> {
    Ok(statuses(&state).await)
}

/// Abre el navegador para conectar la cuenta y espera a que el usuario termine.
/// Emite `backup-login-url` con la dirección por si hay que abrirla a mano.
#[tauri::command]
pub async fn backup_connect(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ProviderKind,
) -> CmdResult<Vec<ProviderStatus>> {
    let p = provider(&state, kind)?.clone();
    let pending = p.begin_login().await.map_err(err)?;
    let cancel = Arc::new(Notify::new());
    if let Some(old) = state.backup_login.lock().await.replace(cancel.clone()) {
        old.notify_one();
    }
    let _ = app.emit("backup-login-url", &pending.url);
    let _ = app.opener().open_url(&pending.url, None::<&str>);

    let result: Option<launcher_core::Result<OAuthSession>> = tokio::select! {
        r = p.finish_login(&pending, crate::now_secs()) => Some(r),
        _ = cancel.notified() => None,
    };
    {
        let mut slot = state.backup_login.lock().await;
        if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
            *slot = None;
        }
    }
    let session = result
        .ok_or_else(|| backup::oauth::CANCELLED.to_string())?
        .map_err(err)?;
    {
        let mut sessions = state.backup_sessions.lock().await;
        sessions.insert(kind, session);
        state.backup_store.save(&sessions).await.map_err(err)?;
    }
    Ok(statuses(&state).await)
}

#[tauri::command]
pub async fn backup_cancel_connect(state: State<'_, AppState>) -> CmdResult<()> {
    if let Some(c) = state.backup_login.lock().await.take() {
        c.notify_one();
    }
    Ok(())
}

/// Desconecta la cuenta en este PC. Las copias siguen en la nube.
#[tauri::command]
pub async fn backup_disconnect(
    state: State<'_, AppState>,
    kind: ProviderKind,
) -> CmdResult<Vec<ProviderStatus>> {
    let old = state.backup_sessions.lock().await.get(&kind).cloned();
    if let (Some(s), Ok(p)) = (old, provider(&state, kind)) {
        p.revoke(&s).await;
    }
    forget_session(&state, kind).await?;
    Ok(statuses(&state).await)
}

#[tauri::command]
pub async fn list_worlds(state: State<'_, AppState>, id: String) -> CmdResult<Vec<WorldInfo>> {
    let dir = state.instances.game_dir(&id);
    tauri::async_runtime::spawn_blocking(move || backup::archive::list_worlds(&dir))
        .await
        .map_err(err)?
        .map_err(err)
}

/// Todas las copias de la cuenta, de todas las instancias.
#[tauri::command]
pub async fn backup_list(
    state: State<'_, AppState>,
    kind: ProviderKind,
) -> CmdResult<Vec<RemoteBackup>> {
    let token = token(&state, kind).await?;
    let r = provider(&state, kind)?.list(&token).await.map_err(err);
    forget_if_expired(&state, kind, r).await
}

fn loader_label(inst: &Instance) -> Option<String> {
    use launcher_core::loader::LoaderKind::*;
    if let Some(l) = &inst.loader {
        let name = match l.kind {
            Fabric => "Fabric",
            Quilt => "Quilt",
            Forge => "Forge",
            NeoForge => "NeoForge",
        };
        return Some(format!("{name} {}", l.version));
    }
    inst.custom.as_ref().and_then(|c| c.loader.clone())
}

/// Marca la instancia como ocupada mientras dura la copia; se libera al soltarla.
struct Busy<'a> {
    state: &'a AppState,
    id: String,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        if let Ok(mut set) = self.state.backup_busy.lock() {
            set.remove(&self.id);
        }
    }
}

async fn claim<'a>(state: &'a AppState, id: &str) -> CmdResult<Busy<'a>> {
    if state.running.lock().await.contains(id) {
        return Err("cierra el juego antes de hacer o restaurar una copia".into());
    }
    let fresh = state
        .backup_busy
        .lock()
        .map_err(|_| "error interno".to_string())?
        .insert(id.to_owned());
    if !fresh {
        return Err("ya hay una copia en marcha para esta instancia".into());
    }
    Ok(Busy {
        state,
        id: id.to_owned(),
    })
}

/// Zip temporal que se borra al terminar, vaya bien o mal.
struct TempZip(PathBuf);

impl Drop for TempZip {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn temp_zip(state: &AppState) -> CmdResult<TempZip> {
    let dir = state.paths.backup_temp_dir();
    std::fs::create_dir_all(&dir).map_err(err)?;
    Ok(TempZip(
        dir.join(format!("{}.zip", uuid::Uuid::new_v4().simple())),
    ))
}

fn emitter<'a>(
    app: &'a AppHandle,
    id: &'a str,
    stage: &'a str,
) -> impl Fn(u64, u64) + Send + Sync + 'a {
    move |done, total| {
        let _ = app.emit(
            "backup-progress",
            BackupProgress {
                instance_id: id,
                stage,
                done,
                total,
            },
        );
    }
}

/// Comprime los mundos elegidos (y la configuración) y los sube.
/// `stamp` es la fecha local para el nombre del archivo.
#[tauri::command]
pub async fn backup_create(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ProviderKind,
    id: String,
    worlds: Vec<String>,
    configs: bool,
    stamp: String,
) -> CmdResult<RemoteBackup> {
    let scope = BackupScope { worlds, configs };
    if scope.is_empty() {
        return Err("elige al menos un mundo o la configuración".into());
    }
    let inst = state.instances.get(&id).await.map_err(err)?;
    let _busy = claim(&state, &id).await?;
    let token = token(&state, kind).await?;

    let tmp = temp_zip(&state)?;
    let mut meta = BackupMeta {
        instance_key: inst.cloud_key().to_owned(),
        instance_name: inst.name.clone(),
        version: inst.version.clone(),
        loader: loader_label(&inst),
        worlds: vec![],
        configs: false,
        created_at: crate::now_secs(),
        raw_size: 0,
    };
    let meta = {
        let (game, dest, app, id) = (
            state.instances.game_dir(&id),
            tmp.0.clone(),
            app.clone(),
            id.clone(),
        );
        tauri::async_runtime::spawn_blocking(move || {
            let progress = emitter(&app, &id, "compressing");
            backup::archive::create(&game, &scope, &mut meta, &dest, &progress).map(|_| meta)
        })
        .await
        .map_err(err)?
        .map_err(err)?
    };

    let name = backup::file_name(&inst.name, &stamp);
    let r = provider(&state, kind)?
        .upload(
            &token,
            &tmp.0,
            &name,
            &meta,
            &emitter(&app, &id, "uploading"),
        )
        .await
        .map_err(err);
    forget_if_expired(&state, kind, r).await
}

/// Descarga una copia y la restaura en la instancia `id`. Los mundos que ya existen
/// se apartan con otro nombre; no se borra nada.
#[tauri::command]
pub async fn backup_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ProviderKind,
    backup_id: String,
    id: String,
) -> CmdResult<RestoreReport> {
    state.instances.get(&id).await.map_err(err)?;
    let _busy = claim(&state, &id).await?;
    let token = token(&state, kind).await?;

    let tmp = temp_zip(&state)?;
    let r = provider(&state, kind)?
        .download(
            &token,
            &backup_id,
            &tmp.0,
            &emitter(&app, &id, "downloading"),
        )
        .await
        .map_err(err);
    forget_if_expired(&state, kind, r).await?;

    let (game, src, app2, id2) = (
        state.instances.game_dir(&id),
        tmp.0.clone(),
        app.clone(),
        id.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let progress = emitter(&app2, &id2, "extracting");
        backup::archive::restore(&src, &game, &progress)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// Borra una copia de la nube.
#[tauri::command]
pub async fn backup_delete(
    state: State<'_, AppState>,
    kind: ProviderKind,
    backup_id: String,
) -> CmdResult<()> {
    let token = token(&state, kind).await?;
    let r = provider(&state, kind)?
        .delete(&token, &backup_id)
        .await
        .map_err(err);
    forget_if_expired(&state, kind, r).await
}
