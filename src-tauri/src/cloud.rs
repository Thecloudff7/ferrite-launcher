//! Comandos de la cuenta del launcher: guardar la lista de instancias en la nube
//! y reinstalarlas en otro PC.

use launcher_core::cloud::{self, CloudInstance, Session, SignUp};
use launcher_core::instance::{Instance, PackSource};
use launcher_core::loader::{self, LoaderKind, LoaderSpec};
use launcher_core::modrinth;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::AppState;
use crate::modpacks::{DEFAULT_GROUP, PackResult, cf, progress};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct CloudStatus {
    /// `false` si el launcher se compiló sin proyecto de Supabase.
    available: bool,
    /// Correo de la sesión iniciada.
    email: Option<String>,
}

#[derive(Serialize)]
pub struct CloudItem {
    #[serde(flatten)]
    data: CloudInstance,
    /// Ya existe en este PC.
    local: bool,
}

pub(crate) fn client(state: &AppState) -> CmdResult<&cloud::Cloud> {
    state
        .cloud
        .as_ref()
        .ok_or_else(|| "esta versión del launcher no tiene la nube configurada".into())
}

async fn status(state: &AppState) -> CloudStatus {
    CloudStatus {
        available: state.cloud.is_some(),
        email: state
            .cloud_session
            .lock()
            .await
            .as_ref()
            .map(|s| s.email.clone()),
    }
}

/// Sesión válida, renovada si hacía falta. Si ya no sirve, se borra.
pub(crate) async fn session(state: &AppState) -> CmdResult<Session> {
    let cloud = client(state)?;
    let mut guard = state.cloud_session.lock().await;
    let current = guard
        .clone()
        .ok_or("entra en tu cuenta del launcher primero")?;
    let now = crate::now_secs();
    if !current.needs_refresh(now) {
        return Ok(current);
    }
    match cloud.refresh(&current, now).await {
        Ok(fresh) => {
            state.cloud_store.save(&fresh).await.map_err(err)?;
            *guard = Some(fresh.clone());
            Ok(fresh)
        }
        Err(e) => {
            let msg = err(e);
            if msg == cloud::SESSION_EXPIRED {
                *guard = None;
                let _ = state.cloud_store.clear().await;
            }
            Err(msg)
        }
    }
}

async fn store_session(state: &AppState, s: Session) -> CmdResult<()> {
    state.cloud_store.save(&s).await.map_err(err)?;
    *state.cloud_session.lock().await = Some(s);
    Ok(())
}

/// Si la nube rechaza el token, la sesión guardada ya no sirve.
pub(crate) async fn forget_if_expired<T>(state: &AppState, r: CmdResult<T>) -> CmdResult<T> {
    if r.as_ref().is_err_and(|e| e == cloud::SESSION_EXPIRED) {
        *state.cloud_session.lock().await = None;
        let _ = state.cloud_store.clear().await;
    }
    r
}

#[tauri::command]
pub async fn cloud_status(state: State<'_, AppState>) -> CmdResult<CloudStatus> {
    Ok(status(&state).await)
}

/// Crea la cuenta. `confirm_email` = hay que pulsar el enlace del correo antes de entrar.
#[derive(Serialize)]
pub struct SignUpResult {
    status: CloudStatus,
    confirm_email: bool,
}

#[tauri::command]
pub async fn cloud_sign_up(
    state: State<'_, AppState>,
    email: String,
    password: String,
) -> CmdResult<SignUpResult> {
    let r = client(&state)?
        .sign_up(&email, &password, crate::now_secs())
        .await
        .map_err(err)?;
    let confirm_email = match r {
        SignUp::Session(s) => {
            store_session(&state, s).await?;
            false
        }
        SignUp::ConfirmEmail => true,
    };
    Ok(SignUpResult {
        status: status(&state).await,
        confirm_email,
    })
}

#[tauri::command]
pub async fn cloud_sign_in(
    state: State<'_, AppState>,
    email: String,
    password: String,
) -> CmdResult<CloudStatus> {
    let s = client(&state)?
        .sign_in(&email, &password, crate::now_secs())
        .await
        .map_err(err)?;
    store_session(&state, s).await?;
    Ok(status(&state).await)
}

/// Manda el correo para restablecer la contraseña.
#[tauri::command]
pub async fn cloud_recover(state: State<'_, AppState>, email: String) -> CmdResult<()> {
    client(&state)?.recover(&email).await.map_err(err)
}

/// Entra con el código (o el enlace) del correo de recuperación y pone la contraseña nueva.
#[tauri::command]
pub async fn cloud_reset_password(
    state: State<'_, AppState>,
    email: String,
    code: String,
    password: String,
) -> CmdResult<CloudStatus> {
    let cloud = client(&state)?;
    let s = cloud
        .verify_recovery(&email, &code, crate::now_secs())
        .await
        .map_err(err)?;
    cloud.set_password(&s, &password).await.map_err(err)?;
    store_session(&state, s).await?;
    Ok(status(&state).await)
}

/// Cambia la contraseña con la sesión iniciada.
#[tauri::command]
pub async fn cloud_set_password(state: State<'_, AppState>, password: String) -> CmdResult<()> {
    let s = session(&state).await?;
    let r = client(&state)?
        .set_password(&s, &password)
        .await
        .map_err(err);
    forget_if_expired(&state, r).await
}

#[tauri::command]
pub async fn cloud_sign_out(state: State<'_, AppState>) -> CmdResult<CloudStatus> {
    let old = state.cloud_session.lock().await.take();
    if let (Some(s), Some(c)) = (old, state.cloud.as_ref()) {
        c.sign_out(&s).await;
    }
    state.cloud_store.clear().await.map_err(err)?;
    Ok(status(&state).await)
}

async fn view(state: &AppState, s: &Session) -> CmdResult<Vec<CloudItem>> {
    let remote = client(state)?.list(s).await.map_err(err)?;
    let local = state.instances.list().await.map_err(err)?;
    Ok(remote
        .into_iter()
        .map(|data| CloudItem {
            local: local.iter().any(|i| i.cloud_key() == data.key),
            data,
        })
        .collect())
}

/// Lista de la nube sin subir nada.
#[tauri::command]
pub async fn cloud_list(state: State<'_, AppState>) -> CmdResult<Vec<CloudItem>> {
    let s = session(&state).await?;
    let r = view(&state, &s).await;
    forget_if_expired(&state, r).await
}

/// Sube todas las instancias de este PC y devuelve la lista completa de la nube.
#[tauri::command]
pub async fn cloud_sync(state: State<'_, AppState>) -> CmdResult<Vec<CloudItem>> {
    let s = session(&state).await?;
    let r = async {
        let now = crate::now_secs();
        let items: Vec<CloudInstance> = state
            .instances
            .list()
            .await
            .map_err(err)?
            .iter()
            .map(|i| CloudInstance::from_instance(i, now))
            .collect();
        client(&state)?.upsert(&s, &items).await.map_err(err)?;
        view(&state, &s).await
    }
    .await;
    forget_if_expired(&state, r).await
}

/// Quita una instancia de la nube (no la borra de este PC).
#[tauri::command]
pub async fn cloud_forget(state: State<'_, AppState>, key: String) -> CmdResult<Vec<CloudItem>> {
    let s = session(&state).await?;
    let r = async {
        client(&state)?.delete(&s, &key).await.map_err(err)?;
        view(&state, &s).await
    }
    .await;
    forget_if_expired(&state, r).await
}

/// Reinstala en este PC una instancia guardada en la nube: los modpacks se vuelven
/// a descargar en la misma versión y el resto se crea con su versión y loader.
#[tauri::command]
pub async fn cloud_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> CmdResult<PackResult> {
    let s = session(&state).await?;
    let listed = client(&state)?.list(&s).await.map_err(err);
    let remote = forget_if_expired(&state, listed).await?;
    let item = remote
        .into_iter()
        .find(|i| i.key == key)
        .ok_or("esa instancia ya no está en la nube")?;
    if state
        .instances
        .list()
        .await
        .map_err(err)?
        .iter()
        .any(|i| i.cloud_key() == key)
    {
        return Err("esa instancia ya está en este PC".into());
    }

    let group = item.group.clone().or_else(|| Some(DEFAULT_GROUP.into()));
    let (mut instance, blocked) = match &item.source {
        Some(PackSource::Modrinth { version_id, .. }) => {
            let version = modrinth::version(&state.http, version_id)
                .await
                .map_err(err)?;
            let bytes = modrinth::download_mrpack(&state.http, &version)
                .await
                .map_err(err)?;
            let inst = modrinth::import(
                &state.http,
                &state.instances,
                &bytes,
                group,
                &progress(&app),
            )
            .await
            .map_err(err)?;
            (inst, vec![])
        }
        Some(PackSource::Curseforge { mod_id, file_id }) => {
            let cf = cf(&state).await?;
            let file = cf.file(*mod_id, *file_id).await.map_err(err)?;
            let bytes = cf.download_pack(&file).await.map_err(err)?;
            let report = cf
                .import(&state.instances, &bytes, group, &progress(&app))
                .await
                .map_err(err)?;
            (report.instance, report.blocked)
        }
        None => {
            let loader = match &item.loader {
                Some(l) => Some(l.clone()),
                None => custom_loader(&state, &item).await,
            };
            let inst = state
                .instances
                .create(&item.name, &item.version, loader, item.group.clone())
                .await
                .map_err(err)?;
            (inst, vec![])
        }
    };

    adopt(&mut instance, &item);
    state.instances.save(&instance).await.map_err(err)?;
    Ok(PackResult { instance, blocked })
}

/// Deja la instancia restaurada como estaba en la nube.
fn adopt(inst: &mut Instance, item: &CloudInstance) {
    inst.name = item.name.clone();
    inst.group = item.group.clone();
    inst.settings = item.settings();
    inst.favorite = item.favorite;
    inst.source = item.source.clone();
    inst.cloud_id = (inst.id != item.key).then(|| item.key.clone());
}

/// Las importadas de Prism/MultiMC no se pueden reproducir tal cual: se crea una
/// instancia con el mismo loader para que solo haya que volver a poner los mods.
async fn custom_loader(state: &AppState, item: &CloudInstance) -> Option<LoaderSpec> {
    let kind = match item.custom_loader.as_deref()?.to_lowercase().as_str() {
        "fabric" => LoaderKind::Fabric,
        "quilt" => LoaderKind::Quilt,
        "forge" => LoaderKind::Forge,
        "neoforge" => LoaderKind::NeoForge,
        _ => return None,
    };
    let version = match item.custom_loader_version.clone() {
        Some(v) if !v.trim().is_empty() => v,
        _ => loader::latest_stable(&state.http, kind, &item.version)
            .await
            .ok()?,
    };
    Some(LoaderSpec { kind, version })
}
