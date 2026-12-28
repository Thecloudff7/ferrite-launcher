//! Comandos del gestor de mods, resource packs y shaders de cada instancia.

use std::path::PathBuf;

use launcher_core::content::{self, ContentItem, ContentKind, RemoteInfo};
use launcher_core::instance::Instance;
use launcher_core::loader::LoaderKind;
use launcher_core::modrinth::VersionFile;
use launcher_core::usage::{Claim, Use};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Ejecuta E/S de disco fuera del hilo de la interfaz.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> launcher_core::Result<T> + Send + 'static,
) -> CmdResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(err)?
        .map_err(err)
}

async fn game_dir(state: &AppState, id: &str) -> CmdResult<PathBuf> {
    // Comprueba que la instancia existe (y que el id no es una ruta rara)
    state.instances.get(id).await.map_err(err)?;
    Ok(state.instances.game_dir(id))
}

/// Reserva la instancia para cambiar su contenido. Los mods no se tocan con el juego
/// abierto (en Windows los .jar están bloqueados); nada se toca durante una copia.
fn claim(state: &AppState, id: &str, kind: ContentKind) -> CmdResult<Claim> {
    let what = match kind {
        ContentKind::Mods => Use::Edit,
        _ => Use::LiveEdit,
    };
    state.usage.claim(id, what).map_err(err)
}

async fn listed(state: &AppState, id: &str, kind: ContentKind) -> CmdResult<Vec<ContentItem>> {
    let dir = game_dir(state, id).await?;
    blocking(move || content::list(&dir, kind)).await
}

#[tauri::command]
pub async fn list_content(
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
) -> CmdResult<Vec<ContentItem>> {
    listed(&state, &id, kind).await
}

/// Activa o desactiva varios a la vez. Devuelve la lista nueva.
#[tauri::command]
pub async fn set_content_enabled(
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
    files: Vec<String>,
    enabled: bool,
) -> CmdResult<Vec<ContentItem>> {
    let _claim = claim(&state, &id, kind)?;
    let dir = game_dir(&state, &id).await?;
    blocking(move || {
        for f in &files {
            content::set_enabled(&dir, kind, f, enabled)?;
        }
        Ok(())
    })
    .await?;
    listed(&state, &id, kind).await
}

#[tauri::command]
pub async fn remove_content(
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
    files: Vec<String>,
) -> CmdResult<Vec<ContentItem>> {
    let _claim = claim(&state, &id, kind)?;
    let dir = game_dir(&state, &id).await?;
    blocking(move || {
        for f in &files {
            content::remove(&dir, kind, f)?;
        }
        Ok(())
    })
    .await?;
    listed(&state, &id, kind).await
}

/// Copia archivos del disco (diálogo o arrastrar) a la carpeta de la instancia.
#[tauri::command]
pub async fn add_content_files(
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
    paths: Vec<PathBuf>,
) -> CmdResult<Vec<ContentItem>> {
    let _claim = claim(&state, &id, kind)?;
    let dir = game_dir(&state, &id).await?;
    blocking(move || content::add_files(&dir, kind, &paths)).await?;
    listed(&state, &id, kind).await
}

#[tauri::command]
pub async fn open_content_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
) -> CmdResult<()> {
    let dir = kind.dir(&game_dir(&state, &id).await?);
    tokio::fs::create_dir_all(&dir).await.map_err(err)?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(err)
}

/// Loader de la instancia, también en las importadas con perfil propio.
fn instance_loader(inst: &Instance) -> Option<LoaderKind> {
    if let Some(l) = &inst.loader {
        return Some(l.kind);
    }
    match inst.custom.as_ref()?.loader.as_deref()? {
        "Fabric" => Some(LoaderKind::Fabric),
        "Quilt" => Some(LoaderKind::Quilt),
        "Forge" => Some(LoaderKind::Forge),
        "NeoForge" => Some(LoaderKind::NeoForge),
        _ => None,
    }
}

/// Identifica los archivos en Modrinth y dice cuáles tienen versión nueva.
#[tauri::command]
pub async fn check_content_updates(
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
) -> CmdResult<Vec<RemoteInfo>> {
    let inst = state.instances.get(&id).await.map_err(err)?;
    let dir = state.instances.game_dir(&id);
    let hashes = blocking(move || content::hashes(&dir, kind)).await?;
    let loaders = content::modrinth_loaders(kind, instance_loader(&inst));
    content::check_updates(&state.http, &hashes, &inst.version, &loaders)
        .await
        .map_err(err)
}

#[derive(Deserialize)]
pub struct UpdateRequest {
    file_name: String,
    file: VersionFile,
}

#[derive(Clone, Serialize)]
struct ContentProgress<'a> {
    instance_id: &'a str,
    done: usize,
    total: usize,
}

/// Actualización de varios archivos.
#[derive(Serialize)]
pub struct UpdateResult {
    items: Vec<ContentItem>,
    /// Errores por archivo; los demás se actualizan igualmente.
    failed: Vec<(String, String)>,
}

#[tauri::command]
pub async fn update_content(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    kind: ContentKind,
    updates: Vec<UpdateRequest>,
) -> CmdResult<UpdateResult> {
    let _claim = claim(&state, &id, kind)?;
    let dir = game_dir(&state, &id).await?;
    let total = updates.len();
    let mut failed = Vec::new();
    for (i, u) in updates.iter().enumerate() {
        let _ = app.emit(
            "content-progress",
            ContentProgress {
                instance_id: &id,
                done: i,
                total,
            },
        );
        if let Err(e) = content::apply_update(&state.http, &dir, kind, &u.file_name, &u.file).await
        {
            failed.push((u.file_name.clone(), e.to_string()));
        }
    }
    let _ = app.emit(
        "content-progress",
        ContentProgress {
            instance_id: &id,
            done: total,
            total,
        },
    );
    Ok(UpdateResult {
        items: listed(&state, &id, kind).await?,
        failed,
    })
}
