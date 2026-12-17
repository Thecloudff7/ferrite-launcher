//! Comandos de modpacks de Modrinth.

use launcher_core::instance::Instance;
use launcher_core::modrinth::{self, ProjectVersion, SearchHit};
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

const DEFAULT_GROUP: &str = "Modpacks";

#[derive(Clone, Serialize)]
struct ModpackProgress {
    done: u64,
    total: u64,
}

fn progress(app: &AppHandle) -> impl Fn(u64, u64) + Send + Sync + '_ {
    move |done, total| {
        if total < 100 || done % 10 == 0 || done == total {
            let _ = app.emit("modpack-progress", ModpackProgress { done, total });
        }
    }
}

#[tauri::command]
pub async fn modrinth_search(
    state: State<'_, AppState>,
    query: String,
    offset: Option<u32>,
) -> CmdResult<Vec<SearchHit>> {
    modrinth::search(&state.http, &query, offset.unwrap_or(0))
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn modrinth_versions(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<Vec<ProjectVersion>> {
    modrinth::versions(&state.http, &project).await.map_err(err)
}

#[tauri::command]
pub async fn modrinth_install(
    app: AppHandle,
    state: State<'_, AppState>,
    version: ProjectVersion,
) -> CmdResult<Instance> {
    let bytes = modrinth::download_mrpack(&state.http, &version)
        .await
        .map_err(err)?;
    modrinth::import(
        &state.http,
        &state.instances,
        &bytes,
        Some(DEFAULT_GROUP.into()),
        &progress(&app),
    )
    .await
    .map_err(err)
}

/// Importa un `.mrpack` del disco. El archivo llega como cuerpo binario de la llamada.
#[tauri::command]
pub async fn import_mrpack(
    app: AppHandle,
    state: State<'_, AppState>,
    request: Request<'_>,
) -> CmdResult<Instance> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("se esperaba el archivo .mrpack".into());
    };
    modrinth::import(
        &state.http,
        &state.instances,
        bytes,
        Some(DEFAULT_GROUP.into()),
        &progress(&app),
    )
    .await
    .map_err(err)
}
