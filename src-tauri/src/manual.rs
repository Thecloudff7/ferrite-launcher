//! Navegador interno para los mods que hay que descargar a mano de CurseForge.
//!
//! Abre la página de descarga de cada mod en una ventana aparte, detecta el archivo que
//! baja, lo pone en la instancia y pasa al siguiente. La web no puede usar los comandos de
//! la app: Tauri los rechaza en páginas externas sin un permiso `remote`.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use launcher_core::curseforge::BlockedFile;
use launcher_core::manual;
use launcher_core::paths::TempFile;
use launcher_core::usage::Use;
use serde::Serialize;
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{
    AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent,
};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

const LABEL: &str = "manual-downloads";
const MAIN: &str = "main";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Mods que se están bajando en la ventana.
struct Session {
    instance_id: String,
    /// Los que faltan; el primero es el que se ve en la ventana.
    pending: Vec<BlockedFile>,
    total: usize,
}

struct Active {
    url: Url,
    /// Nombre con el que lo ofrece la web.
    name: String,
    file: TempFile,
}

#[derive(Default)]
struct Inner {
    session: Option<Session>,
    active: Vec<Active>,
}

#[derive(Default)]
pub struct ManualDownloads(Mutex<Inner>);

impl ManualDownloads {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Progress {
    Open,
    Downloading,
    Done,
    Error,
    Closed,
}

#[derive(Clone, Serialize)]
struct ManualEvent {
    instance_id: String,
    file_name: Option<String>,
    state: Progress,
    message: Option<String>,
}

fn emit(
    app: &AppHandle,
    instance_id: &str,
    file: Option<&BlockedFile>,
    state: Progress,
    message: Option<String>,
) {
    let event = ManualEvent {
        instance_id: instance_id.to_owned(),
        file_name: file.map(|f| f.file_name.clone()),
        state,
        message,
    };
    let _ = app.emit_to(MAIN, "manual-download", event);
}

/// Abre el navegador interno con la página del primer archivo. Al terminar cada uno pasa al
/// siguiente. Si ya estaba abierto para esta instancia, estos pasan delante.
#[tauri::command]
pub async fn open_manual_downloads(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    files: Vec<BlockedFile>,
) -> CmdResult<()> {
    state.instances.get(&id).await.map_err(err)?;
    for f in &files {
        page_url(f)?;
    }
    // Los que ya estén (puestos a mano, por ejemplo) no se vuelven a pedir
    let dir = state.instances.game_dir(&id);
    let (installed, missing): (Vec<_>, Vec<_>) = tokio::task::spawn_blocking(move || {
        files
            .into_iter()
            .partition(|f| manual::is_installed(&dir, f))
    })
    .await
    .map_err(err)?;
    for f in &installed {
        emit(&app, &id, Some(f), Progress::Done, None);
    }
    if missing.is_empty() {
        return Ok(());
    }
    {
        let mut inner = state.manual.lock();
        let mut pending = missing;
        let mut finished = 0;
        if let Some(old) = inner.session.take().filter(|s| s.instance_id == id) {
            finished = old.total - old.pending.len();
            for f in old.pending {
                if !pending.iter().any(|p| p.file_name == f.file_name) {
                    pending.push(f);
                }
            }
        }
        inner.session = Some(Session {
            instance_id: id,
            total: finished + pending.len(),
            pending,
        });
    }
    show_current(&app)?;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_focus();
    }
    Ok(())
}

fn page_url(file: &BlockedFile) -> CmdResult<Url> {
    let url: Url = file.download_url.parse().map_err(err)?;
    if !manual::is_curseforge_url(&url) {
        return Err(format!("la página de {} no es de CurseForge", file.name));
    }
    Ok(url)
}

/// Lleva la ventana al primer mod pendiente, o la cierra si no queda ninguno. No la pone
/// delante: así se puede seguir con otra cosa mientras pasa de un mod a otro.
fn show_current(app: &AppHandle) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let current = state.manual.lock().session.as_ref().and_then(|s| {
        let file = s.pending.first()?.clone();
        Some((
            s.instance_id.clone(),
            s.total - s.pending.len() + 1,
            s.total,
            file,
        ))
    });
    let window = app.get_webview_window(LABEL);
    let Some((instance_id, n, total, file)) = current else {
        return window.map_or(Ok(()), |w| w.close().map_err(err));
    };
    let url = page_url(&file)?;
    let title = if total > 1 {
        format!("Descargar mods ({n} de {total}): {}", file.name)
    } else {
        format!("Descargar {}", file.name)
    };
    match window {
        Some(w) => {
            w.set_title(&title).map_err(err)?;
            w.navigate(url).map_err(err)?;
        }
        None => {
            let download_app = app.clone();
            let link_app = app.clone();
            let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
                .title(title)
                .inner_size(1100.0, 760.0)
                .data_directory(state.paths.browser_dir())
                // Los anuncios abren ventanas nuevas. Un enlace de CurseForge se sigue en esta
                .on_new_window(move |url, _| {
                    if manual::is_curseforge_link(&url)
                        && let Some(w) = link_app.get_webview_window(LABEL)
                    {
                        let _ = w.navigate(url);
                    }
                    NewWindowResponse::Deny
                })
                .on_download(move |_, event| on_download(&download_app, event))
                .build()
                .map_err(err)?;
            download_unsupported_files(&window)?;
        }
    }
    emit(app, &instance_id, Some(&file), Progress::Open, None);
    Ok(())
}

/// WebKitGTK solo descarga lo que el servidor marca como adjunto (`Content-Disposition`). Lo
/// demás que no sabe mostrar, como un `.jar` o un `.zip` sueltos, lo ignora sin avisar y la
/// página se queda en «Downloading...». Aquí se le pide que lo descargue. WebView2 y WKWebView
/// ya lo hacen.
#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
))]
fn download_unsupported_files(window: &tauri::WebviewWindow) -> CmdResult<()> {
    use webkit2gtk::glib::prelude::Cast;
    use webkit2gtk::{
        PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt,
        WebViewExt,
    };

    window
        .with_webview(|webview| {
            webview.inner().connect_decide_policy(|_, decision, kind| {
                if kind != PolicyDecisionType::Response {
                    return false;
                }
                let unsupported = decision
                    .downcast_ref::<ResponsePolicyDecision>()
                    .is_some_and(|r| !r.is_mime_type_supported());
                if unsupported {
                    decision.download();
                }
                unsupported
            });
        })
        .map_err(err)
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
)))]
fn download_unsupported_files(_window: &tauri::WebviewWindow) -> CmdResult<()> {
    Ok(())
}

/// Devuelve si se permite la descarga.
///
/// En Linux el perfil del navegador sigue vivo al cerrar la ventana, y al reabrirla se
/// registra otra vez: `Finished` puede llegar repetido. Por eso el estado está en `AppState`
/// y cada descarga se atiende una sola vez.
fn on_download(app: &AppHandle, event: DownloadEvent<'_>) -> bool {
    let state = app.state::<AppState>();
    match event {
        DownloadEvent::Requested { url, destination } => {
            let name = destination
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut inner = state.manual.lock();
            let Some(session) = &inner.session else {
                return false;
            };
            if !manual::is_expected_type(&name, &session.pending) {
                return false;
            }
            let Ok(file) = TempFile::new(&state.paths.pack_temp_dir()) else {
                return false;
            };
            *destination = file.path().to_owned();
            let instance_id = session.instance_id.clone();
            let current = session.pending.first().cloned();
            inner.active.push(Active { url, name, file });
            drop(inner);
            emit(
                app,
                &instance_id,
                current.as_ref(),
                Progress::Downloading,
                None,
            );
        }
        DownloadEvent::Finished { url, path, success } => {
            let Some(done) = take_active(&mut state.manual.lock().active, &url, path) else {
                return true;
            };
            let app = app.clone();
            tauri::async_runtime::spawn(async move { finish(&app, done, success).await });
        }
        _ => {}
    }
    true
}

/// macOS no dice la ruta al terminar: entonces se busca por la dirección.
fn take_active(active: &mut Vec<Active>, url: &Url, path: Option<PathBuf>) -> Option<Active> {
    let i = active
        .iter()
        .position(|a| path.as_deref() == Some(a.file.path()))
        .or_else(|| active.iter().position(|a| a.url == *url))?;
    Some(active.remove(i))
}

async fn finish(app: &AppHandle, done: Active, success: bool) {
    let state = app.state::<AppState>();
    let Some((id, pending)) = state
        .manual
        .lock()
        .session
        .as_ref()
        .map(|s| (s.instance_id.clone(), s.pending.clone()))
    else {
        return;
    };
    let current = pending.first().cloned();
    let result = if success {
        import(&state, &id, done, pending).await
    } else {
        Err("la descarga ha fallado; vuelve a intentarlo desde la página".into())
    };
    let file = match result {
        Ok(file) => file,
        Err(e) => return emit(app, &id, current.as_ref(), Progress::Error, Some(e)),
    };
    emit(app, &id, Some(&file), Progress::Done, None);
    {
        let mut inner = state.manual.lock();
        // Mientras tanto se pudo cerrar la ventana o abrirla para otra instancia
        let Some(session) = inner.session.as_mut().filter(|s| s.instance_id == id) else {
            return;
        };
        session.pending.retain(|f| f.file_name != file.file_name);
        // Si era otro de la lista, la página que se está viendo sigue haciendo falta
        if current.is_some_and(|c| c.file_name != file.file_name) {
            return;
        }
    }
    if let Err(e) = show_current(app) {
        emit(app, &id, None, Progress::Error, Some(e));
    }
}

async fn import(
    state: &AppState,
    id: &str,
    done: Active,
    pending: Vec<BlockedFile>,
) -> CmdResult<BlockedFile> {
    let _claim = state.usage.claim(id, Use::Edit).map_err(err)?;
    // Que la instancia siga existiendo: se pudo borrar con la ventana abierta
    state.instances.get(id).await.map_err(err)?;
    let dir = state.instances.game_dir(id);
    tokio::task::spawn_blocking(move || {
        manual::install(&dir, done.file.path(), &done.name, &pending)
            .map_err(err)?
            .ok_or_else(|| {
                format!(
                    "{} no es la versión que pide el modpack; descarga la que abre la página",
                    done.name
                )
            })
    })
    .await
    .map_err(err)?
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if !matches!(event, WindowEvent::Destroyed) {
        return;
    }
    let app = window.app_handle();
    match window.label() {
        LABEL => {
            let state = app.state::<AppState>();
            let inner = std::mem::take(&mut *state.manual.lock());
            if let Some(s) = inner.session {
                emit(app, &s.instance_id, None, Progress::Closed, None);
            }
        }
        // Sin la ventana principal, la del navegador no puede dejar la app abierta
        MAIN => {
            if let Some(w) = app.get_webview_window(LABEL) {
                let _ = w.close();
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_download_is_taken_once() {
        let tmp = std::env::temp_dir().join(format!("ferrite-manual-{}", std::process::id()));
        let url = |s: &str| -> Url { s.parse().unwrap() };
        let add = |u: &str| Active {
            url: url(u),
            name: "x.jar".into(),
            file: TempFile::new(&tmp).unwrap(),
        };
        let mut active = vec![add("https://x/a"), add("https://x/b")];
        let second = active[1].file.path().to_owned();
        // La ruta manda; sin ella (macOS), la dirección
        let got = take_active(&mut active, &url("https://x/otra"), Some(second)).unwrap();
        assert_eq!(got.url, url("https://x/b"));
        assert!(take_active(&mut active, &url("https://x/a"), None).is_some());
        assert!(take_active(&mut active, &url("https://x/a"), None).is_none());
        let _ = std::fs::remove_dir_all(tmp);
    }
}
