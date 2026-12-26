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

/// Copia del cliente activo (barato: comparte el `reqwest::Client`).
pub(crate) async fn cf(state: &AppState) -> CmdResult<CurseForge> {
    state
        .curseforge
        .read()
        .await
        .clone()
        .ok_or_else(|| "falta la clave de CurseForge: añádela en Ajustes".into())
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
        if let Some(icon) = modrinth::project_icon(&state.http, &version.project_id).await {
            let _ = state.instances.set_icon(&instance.id, &icon).await;
        }
    }
    Ok(PackResult {
        instance,
        blocked: vec![],
    })
}

#[tauri::command]
pub async fn curseforge_available(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.curseforge.read().await.is_some())
}

/// De dónde sale la clave de CurseForge (nunca se devuelve la clave en sí).
#[derive(Serialize)]
pub struct CfKeyStatus {
    /// `"user"` (pegada en Ajustes), `"builtin"` (incluida en la app) o `"none"`.
    source: &'static str,
    builtin: bool,
}

#[tauri::command]
pub async fn curseforge_key_status(state: State<'_, AppState>) -> CmdResult<CfKeyStatus> {
    let user = curseforge::load_user_key(&state.paths.curseforge_key_file()).await;
    let builtin = state.builtin_cf_key.is_some();
    let source = match (user.is_some(), builtin) {
        (true, _) => "user",
        (false, true) => "builtin",
        _ => "none",
    };
    Ok(CfKeyStatus { source, builtin })
}

/// Guarda la clave del usuario tras comprobarla con la API, o la borra con
/// `None` (vuelve a la clave incluida, si la hay).
#[tauri::command]
pub async fn set_curseforge_key(
    state: State<'_, AppState>,
    key: Option<String>,
) -> CmdResult<CfKeyStatus> {
    let key = key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
    let client = match &key {
        Some(k) => {
            let client = CurseForge::new(state.http.clone(), Some(k.clone()))
                .ok_or("la clave está vacía")?;
            client.verify().await.map_err(err)?;
            Some(client)
        }
        None => CurseForge::new(state.http.clone(), state.builtin_cf_key.clone()),
    };
    curseforge::save_user_key(&state.paths.curseforge_key_file(), key.as_deref())
        .await
        .map_err(err)?;
    *state.curseforge.write().await = client;
    curseforge_key_status(state).await
}

#[tauri::command]
pub async fn curseforge_search(
    state: State<'_, AppState>,
    query: String,
    offset: Option<u32>,
) -> CmdResult<Vec<CfMod>> {
    cf(&state)
        .await?
        .search(&query, offset.unwrap_or(0))
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn curseforge_files(state: State<'_, AppState>, mod_id: u64) -> CmdResult<Vec<CfFile>> {
    cf(&state).await?.files(mod_id).await.map_err(err)
}

#[tauri::command]
pub async fn curseforge_install(
    app: AppHandle,
    state: State<'_, AppState>,
    file: CfFile,
) -> CmdResult<PackResult> {
    let cf = cf(&state).await?;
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
    if let Some(icon) = cf.mod_icon(file.mod_id).await {
        let _ = state.instances.set_icon(&instance.id, &icon).await;
    }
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
        let report = cf(state)
            .await?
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
    // Un .mrpack suelto no trae logo, pero si es de Modrinth se reconoce por su contenido
    let sha1 = launcher_core::download::sha1_hex(&bytes);
    if let Some(project) = modrinth::project_of_file(&state.http, &sha1).await
        && let Some(icon) = modrinth::project_icon(&state.http, &project).await
    {
        let _ = state.instances.set_icon(&instance.id, &icon).await;
    }
    Ok(PackResult {
        instance,
        blocked: vec![],
    })
}

/// Instalaciones de Prism Launcher encontradas en el sistema.
#[tauri::command]
pub async fn prism_detect() -> CmdResult<Vec<prism::PrismInstall>> {
    tokio::task::spawn_blocking(prism::detect)
        .await
        .map_err(err)
}

/// Instancias de Prism en una carpeta (datos de Prism, carpeta de instancias o una instancia).
#[tauri::command]
pub async fn prism_list(path: PathBuf) -> CmdResult<Vec<prism::PrismInstance>> {
    tokio::task::spawn_blocking(move || prism::list_instances(&path))
        .await
        .map_err(err)?
        .map_err(err)
}

/// Copia una instancia de Prism al launcher. La de Prism no se modifica.
#[tauri::command]
pub async fn prism_import(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    group: Option<String>,
) -> CmdResult<Instance> {
    prism::import_dir(
        &state.http,
        &state.instances,
        &state.paths,
        &path,
        group,
        &progress(&app),
    )
    .await
    .map_err(err)
}
