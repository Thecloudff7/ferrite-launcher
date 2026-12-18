//! Comandos de modpacks (Modrinth y CurseForge).

use launcher_core::curseforge::{self, BlockedFile, CfFile, CfMod, CurseForge};
use launcher_core::instance::{Instance, PackSource};
use launcher_core::modrinth::{self, ProjectVersion, SearchHit};
use launcher_core::prism;
use serde::Serialize;
use std::io::Cursor;
use std::path::PathBuf;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(crate) const DEFAULT_GROUP: &str = "Modpacks";

#[derive(Clone, Serialize)]
struct ModpackProgress {
    done: u64,
    total: u64,
}

/// Resultado de instalar un modpack. `blocked` = mods que hay que bajar a mano (CurseForge).
#[derive(Serialize)]
pub struct PackResult {
    pub(crate) instance: Instance,
    pub(crate) blocked: Vec<BlockedFile>,
}

pub(crate) fn progress(app: &AppHandle) -> impl Fn(u64, u64) + Send + Sync + '_ {
    move |done, total| {
        if total < 100 || done.is_multiple_of(10) || done == total {
            let _ = app.emit("modpack-progress", ModpackProgress { done, total });
        }
    }
}

pub(crate) fn cf(state: &AppState) -> CmdResult<&CurseForge> {
    state
        .curseforge
        .as_ref()
        .ok_or_else(|| "esta versión del launcher no tiene clave de CurseForge".into())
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
) -> CmdResult<PackResult> {
    let bytes = modrinth::download_mrpack(&state.http, &version)
        .await
        .map_err(err)?;
    let mut instance = modrinth::import(
        &state.http,
        &state.instances,
        &bytes,
        Some(DEFAULT_GROUP.into()),
        &progress(&app),
    )
    .await
    .map_err(err)?;
    if !version.project_id.is_empty() {
        instance.source = Some(PackSource::Modrinth {
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
        });
        state.instances.save(&instance).await.map_err(err)?;
    }
    Ok(PackResult {
        instance,
        blocked: vec![],
    })
}

#[tauri::command]
pub fn curseforge_available(state: State<'_, AppState>) -> bool {
    state.curseforge.is_some()
}

#[tauri::command]
pub async fn curseforge_search(
    state: State<'_, AppState>,
    query: String,
    offset: Option<u32>,
) -> CmdResult<Vec<CfMod>> {
    cf(&state)?
        .search(&query, offset.unwrap_or(0))
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn curseforge_files(state: State<'_, AppState>, mod_id: u64) -> CmdResult<Vec<CfFile>> {
    cf(&state)?.files(mod_id).await.map_err(err)
}

#[tauri::command]
pub async fn curseforge_install(
    app: AppHandle,
    state: State<'_, AppState>,
    file: CfFile,
) -> CmdResult<PackResult> {
    let cf = cf(&state)?;
    let bytes = cf.download_pack(&file).await.map_err(err)?;
    let report = cf
        .import(
            &state.instances,
            &bytes,
            Some(DEFAULT_GROUP.into()),
            &progress(&app),
        )
        .await
        .map_err(err)?;
    let mut instance = report.instance;
    instance.source = Some(PackSource::Curseforge {
        mod_id: file.mod_id,
        file_id: file.id,
    });
    state.instances.save(&instance).await.map_err(err)?;
    Ok(PackResult {
        instance,
        blocked: report.blocked,
    })
}

/// Importa un modpack que llega como cuerpo binario de la llamada
/// (`.mrpack`, `.zip` de CurseForge o exportación de Prism/MultiMC).
#[tauri::command]
pub async fn import_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    request: Request<'_>,
) -> CmdResult<PackResult> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("se esperaba el archivo del modpack".into());
    };
    import_bytes(&app, &state, bytes.clone()).await
}

/// Importa un modpack desde una ruta del disco. Los zips de Prism se leen sin
/// cargarlos enteros en memoria (GT New Horizons pesa más de 700 MB).
#[tauri::command]
pub async fn import_pack_file(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CmdResult<PackResult> {
    let open = || {
        std::fs::File::open(&path).map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))
    };
    if prism::is_prism_pack(open()?) {
        let instance = prism::import(
            &state.http,
            &state.instances,
            &state.paths,
            open()?,
            Some(DEFAULT_GROUP.to_owned()),
            &progress(&app),
        )
        .await
        .map_err(err)?;
        return Ok(PackResult {
            instance,
            blocked: vec![],
        });
    }
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| format!("no se pudo leer {}: {e}", path.display()))?;
    import_bytes(&app, &state, bytes).await
}

async fn import_bytes(app: &AppHandle, state: &AppState, bytes: Vec<u8>) -> CmdResult<PackResult> {
    let group = Some(DEFAULT_GROUP.to_owned());
    if prism::is_prism_pack(Cursor::new(&bytes)) {
        let instance = prism::import(
            &state.http,
            &state.instances,
            &state.paths,
            Cursor::new(bytes),
            group,
            &progress(app),
        )
        .await
        .map_err(err)?;
        return Ok(PackResult {
            instance,
            blocked: vec![],
        });
    }
    if curseforge::is_curseforge_pack(&bytes) {
        let report = cf(state)?
            .import(&state.instances, &bytes, group, &progress(app))
            .await
            .map_err(err)?;
        return Ok(PackResult {
            instance: report.instance,
            blocked: report.blocked,
        });
    }
    let instance = modrinth::import(&state.http, &state.instances, &bytes, group, &progress(app))
        .await
        .map_err(err)?;
    Ok(PackResult {
        instance,
        blocked: vec![],
    })
}
