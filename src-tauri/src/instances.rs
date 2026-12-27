//! Comandos de versiones, instancias y lanzamiento.

use launcher_core::auth::{Account, MicrosoftAuth};
use launcher_core::install::{Installer, Progress};
use launcher_core::instance::{Instance, InstancePatch, InstanceSettings, PackSource};
use launcher_core::loader::{self, LoaderKind, LoaderSpec, LoaderVersion};
use launcher_core::meta::{VersionManifest, VersionSummary, VersionType};
use launcher_core::os::Env;
use launcher_core::servers::{self, Server, ServerInput};
use launcher_core::{Error, launch, modrinth, packs};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// `include_old` añade las beta y alpha antiguas; `refresh` vuelve a descargar el manifiesto.
#[tauri::command]
pub async fn list_versions(
    state: State<'_, AppState>,
    include_snapshots: bool,
    include_old: Option<bool>,
    refresh: Option<bool>,
) -> CmdResult<Vec<VersionSummary>> {
    let include_old = include_old.unwrap_or(false);
    let mut cache = state.manifest.lock().await;
    if cache.is_none() || refresh.unwrap_or(false) {
        *cache = Some(VersionManifest::fetch(&state.http).await.map_err(err)?);
    }
    let manifest = cache.as_ref().expect("recién cargado");
    Ok(manifest
        .versions
        .iter()
        .filter(|v| match v.kind {
            VersionType::Release => true,
            VersionType::Snapshot => include_snapshots,
            VersionType::OldBeta | VersionType::OldAlpha => include_old,
        })
        .cloned()
        .collect())
}

#[tauri::command]
pub async fn list_instances(state: State<'_, AppState>) -> CmdResult<Vec<Instance>> {
    state.instances.list().await.map_err(err)
}

/// Icono (logo del modpack) de una instancia como `data:` URL; `None` si no tiene.
#[tauri::command]
pub async fn instance_icon(state: State<'_, AppState>, id: String) -> CmdResult<Option<String>> {
    Ok(state.instances.icon_data_url(&id).await)
}

/// Busca el logo de una instancia que no tiene: el de otra del mismo modpack o, si no hay,
/// el que publica la plataforma. A internet solo va el id del modpack, nunca el nombre que
/// le haya puesto el usuario. `None` si no se reconoce o si el usuario quitó el icono.
#[tauri::command]
pub async fn find_instance_icon(
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<Option<String>> {
    let inst = state.instances.get(&id).await.map_err(err)?;
    if state.instances.wants_icon(&id).await {
        let icon = match packs::sibling_icon(&state.instances, &inst).await {
            Some(icon) => Some(icon),
            None => published_icon(&state, &inst).await,
        };
        // Mientras se descargaba, el usuario ha podido elegir otro
        if let Some(icon) = icon
            && state.instances.wants_icon(&id).await
        {
            state.instances.set_icon(&id, &icon).await.map_err(err)?;
        }
    }
    Ok(state.instances.icon_data_url(&id).await)
}

async fn published_icon(state: &AppState, inst: &Instance) -> Option<Vec<u8>> {
    match &inst.source {
        Some(PackSource::Modrinth { project_id, .. }) => {
            modrinth::project_icon(&state.http, project_id).await
        }
        Some(PackSource::Curseforge { mod_id, .. }) => {
            state.curseforge.as_ref()?.mod_icon(*mod_id).await
        }
        None => {
            let slug = packs::known_slug(&inst.name)?;
            state.curseforge.as_ref()?.icon_by_slug(slug).await
        }
    }
}

/// Icono con el que llegó la instancia (modpack o Prism), si lo hay.
#[tauri::command]
pub async fn instance_original_icon(
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<Option<String>> {
    Ok(state.instances.original_icon_data_url(&id).await)
}

/// Cambia el icono. `data` es una imagen en base64 (con o sin prefijo `data:`);
/// `None` quita el icono y `"original"` vuelve al que traía la instancia.
#[tauri::command]
pub async fn set_instance_icon(
    state: State<'_, AppState>,
    id: String,
    data: Option<String>,
) -> CmdResult<Option<String>> {
    use base64::Engine;
    state.instances.get(&id).await.map_err(err)?;
    match data.as_deref() {
        None => state.instances.clear_icon(&id).await.map_err(err)?,
        Some("original") => state.instances.restore_icon(&id).await.map_err(err)?,
        Some(d) => {
            let b64 = d.split_once(',').map_or(d, |(_, rest)| rest);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|_| "la imagen no es válida".to_string())?;
            state
                .instances
                .set_custom_icon(&id, &bytes)
                .await
                .map_err(err)?;
        }
    }
    Ok(state.instances.icon_data_url(&id).await)
}

/// Servidores guardados en `servers.dat` de la instancia.
#[tauri::command]
pub async fn list_servers(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Server>> {
    let path = state.instances.game_dir(&id).join("servers.dat");
    servers::load(&path).await.map_err(err)
}

/// Guarda la lista (orden, nombres y direcciones). El juego reescribe el archivo al
/// cerrarse, así que con la instancia en marcha no se toca.
#[tauri::command]
pub async fn save_servers(
    state: State<'_, AppState>,
    id: String,
    servers: Vec<ServerInput>,
) -> CmdResult<Vec<Server>> {
    state.instances.get(&id).await.map_err(err)?;
    if state.running.lock().await.contains(&id) {
        return Err("cierra el juego antes de editar los servidores".into());
    }
    let path = state.instances.game_dir(&id).join("servers.dat");
    servers::save(&path, &servers).await.map_err(err)
}

#[tauri::command]
pub async fn list_loader_versions(
    state: State<'_, AppState>,
    kind: LoaderKind,
    mc: String,
) -> CmdResult<Vec<LoaderVersion>> {
    loader::versions_for(&state.http, kind, &mc)
        .await
        .map_err(err)
}

/// `loader_version` vacío = última versión estable.
#[tauri::command]
pub async fn create_instance(
    state: State<'_, AppState>,
    name: String,
    version: String,
    loader: Option<LoaderKind>,
    loader_version: Option<String>,
    group: Option<String>,
) -> CmdResult<Vec<Instance>> {
    let loader = match loader {
        None => None,
        Some(kind) => {
            let v = match loader_version.filter(|v| !v.trim().is_empty()) {
                Some(v) => v,
                None => loader::latest_stable(&state.http, kind, &version)
                    .await
                    .map_err(err)?,
            };
            Some(LoaderSpec { kind, version: v })
        }
    };
    state
        .instances
        .create(&name, &version, loader, group)
        .await
        .map_err(err)?;
    state.instances.list().await.map_err(err)
}

#[tauri::command]
pub async fn delete_instance(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Instance>> {
    if state.running.lock().await.contains(&id) {
        return Err("cierra el juego antes de borrar la instancia".into());
    }
    state.instances.delete(&id).await.map_err(err)?;
    state.instances.list().await.map_err(err)
}

#[tauri::command]
pub async fn open_instance_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<()> {
    let dir = state.instances.game_dir(&id);
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(err)
}

/// Abre una subcarpeta conocida de la instancia (se crea si aún no existe).
#[tauri::command]
pub async fn open_instance_subfolder(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    sub: String,
) -> CmdResult<()> {
    if ![
        "mods",
        "resourcepacks",
        "shaderpacks",
        "saves",
        "screenshots",
        "logs",
    ]
    .contains(&sub.as_str())
    {
        return Err("carpeta desconocida".into());
    }
    let dir = state.instances.game_dir(&id).join(&sub);
    tokio::fs::create_dir_all(&dir).await.map_err(err)?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(err)
}

/// Fuerza el cierre del juego de esa instancia.
#[tauri::command]
pub async fn kill_instance(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    match state.killers.lock().await.remove(&id) {
        Some(tx) => {
            let _ = tx.send(());
            Ok(())
        }
        None => Err("el juego no está en marcha".into()),
    }
}

#[derive(Clone, Serialize)]
struct ProgressEvent<'a> {
    instance_id: &'a str,
    #[serde(flatten)]
    progress: Progress,
}

#[derive(Clone, Serialize)]
struct LogEvent<'a> {
    instance_id: &'a str,
    line: String,
}

#[derive(Clone, Serialize)]
struct ExitEvent<'a> {
    instance_id: &'a str,
    code: Option<i32>,
}

/// Cuenta activa con el token renovado si hacía falta.
async fn active_account(state: &AppState) -> CmdResult<Account> {
    let account = state
        .accounts
        .lock()
        .await
        .active()
        .cloned()
        .ok_or("añade o elige una cuenta antes de jugar")?;
    if !account.is_microsoft() || !account.needs_refresh(crate::now_secs()) {
        return Ok(account);
    }
    let id = state.ms_client_id.clone().unwrap_or_default();
    let refreshed = MicrosoftAuth::new(state.http.clone(), id)
        .map_err(err)?
        .refresh(&account)
        .await
        .map_err(|e| format!("no se pudo renovar la sesión, vuelve a iniciar sesión: {e}"))?;
    let mut store = state.accounts.lock().await;
    store.upsert(refreshed.clone());
    store.save().await.map_err(err)?;
    Ok(refreshed)
}

/// Descarga lo que falte y arranca el juego. Vuelve en cuanto el proceso ha arrancado;
/// los logs llegan como eventos `game-log` y el cierre como `game-exit`.
#[tauri::command]
pub async fn launch_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<()> {
    if !state.running.lock().await.insert(id.clone()) {
        return Err("esta instancia ya está en marcha".into());
    }
    let result = prepare_and_spawn(&app, &state, &id).await;
    if result.is_err() {
        state.running.lock().await.remove(&id);
    }
    result
}

async fn prepare_and_spawn(app: &AppHandle, state: &AppState, id: &str) -> CmdResult<()> {
    let account = active_account(state).await?;
    let mut instance = state.instances.get(id).await.map_err(err)?;
    let game_dir = state.instances.game_dir(id);
    let env = Env::current();

    let progress = |p: Progress| {
        // Los assets son miles de archivos: no saturar la interfaz.
        if p.total < 200 || p.done.is_multiple_of(50) || p.done == p.total {
            let _ = app.emit(
                "launch-progress",
                ProgressEvent {
                    instance_id: id,
                    progress: p,
                },
            );
        }
    };
    let installer = Installer {
        http: &state.http,
        paths: &state.paths,
        env: &env,
    };
    let prepared = if instance.custom.is_some() {
        // Importada de Prism/MultiMC: se lanza con su propio perfil
        let path = state.instances.profile_path(id);
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|e| format!("no se pudo leer el perfil de la instancia: {e}"))?;
        let profile = serde_json::from_slice(&bytes).map_err(err)?;
        installer
            .install_profile(
                profile,
                &format!("custom-{id}"),
                &game_dir,
                instance.settings.java_path.as_deref(),
                &progress,
            )
            .await
            .map_err(|e: Error| err(e))?
    } else {
        installer
            .install(
                &instance.version,
                instance.loader.as_ref(),
                &game_dir,
                instance.settings.java_path.as_deref(),
                &progress,
            )
            .await
            .map_err(|e: Error| err(e))?
    };

    let cmd = launch::build(&prepared, &account, &instance.settings, &game_dir, &env);
    let _ = app.emit(
        "game-log",
        LogEvent {
            instance_id: id,
            line: format!(
                "[launcher] {}",
                cmd.redacted(launch::access_token(&account))
            ),
        },
    );
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("no se pudo arrancar Java: {e}"))?;

    let started = crate::now_secs();
    let clock = std::time::Instant::now();
    let stats_key = instance.cloud_key().to_owned();
    let stats_name = instance.name.clone();
    instance.last_played = Some(started);
    let _ = state.instances.save(&instance).await;

    let (kill_tx, kill_rx) = tokio::sync::oneshot::channel::<()>();
    state.killers.lock().await.insert(id.to_owned(), kill_tx);

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app = app.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn(async move {
        let pipe = |reader: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>| {
            let app = app.clone();
            let id = id.clone();
            async move {
                let Some(reader) = reader else { return };
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = app.emit(
                        "game-log",
                        LogEvent {
                            instance_id: &id,
                            line,
                        },
                    );
                }
            }
        };
        let out = pipe(stdout.map(|s| Box::new(s) as _));
        let errs = pipe(stderr.map(|s| Box::new(s) as _));
        let wait = async {
            tokio::select! {
                status = child.wait() => status,
                // Si el canal se cierra sin enviar nada, el juego sigue su curso
                Ok(()) = kill_rx => {
                    let _ = child.kill().await;
                    child.wait().await
                }
            }
        };
        let (_, _, status) = tokio::join!(out, errs, wait);
        let code = status.ok().and_then(|s| s.code());
        // Duración del proceso de Minecraft, de que arrancó a que terminó
        crate::stats::record(
            &app,
            &stats_key,
            &stats_name,
            started,
            clock.elapsed().as_secs(),
        )
        .await;
        app.state::<AppState>().running.lock().await.remove(&id);
        app.state::<AppState>().killers.lock().await.remove(&id);
        let _ = app.emit(
            "game-exit",
            ExitEvent {
                instance_id: &id,
                code,
            },
        );
    });
    Ok(())
}

#[tauri::command]
pub async fn get_defaults(state: State<'_, AppState>) -> CmdResult<InstanceSettings> {
    Ok(state.instances.defaults().await)
}

#[tauri::command]
pub async fn set_defaults(
    state: State<'_, AppState>,
    settings: InstanceSettings,
) -> CmdResult<InstanceSettings> {
    state.instances.set_defaults(&settings).await.map_err(err)?;
    Ok(settings)
}

/// `group` vacío = quitar el grupo; ausente = no tocar.
#[tauri::command]
pub async fn update_instance(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    group: Option<String>,
    settings: Option<InstanceSettings>,
    favorite: Option<bool>,
    notes: Option<String>,
) -> CmdResult<Vec<Instance>> {
    let patch = InstancePatch {
        name,
        group: group.map(Some),
        settings,
        favorite,
        notes,
    };
    state.instances.update(&id, patch).await.map_err(err)?;
    state.instances.list().await.map_err(err)
}

/// `to` vacío = desagrupar sus instancias.
#[tauri::command]
pub async fn rename_group(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> CmdResult<Vec<Instance>> {
    state
        .instances
        .rename_group(&from, Some(to))
        .await
        .map_err(err)?;
    state.instances.list().await.map_err(err)
}

#[tauri::command]
pub async fn copy_instance(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CmdResult<Vec<Instance>> {
    if state.running.lock().await.contains(&id) {
        return Err("cierra el juego antes de copiar la instancia".into());
    }
    state.instances.copy(&id, &name).await.map_err(err)?;
    state.instances.list().await.map_err(err)
}
