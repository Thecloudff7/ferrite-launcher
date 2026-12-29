//! Navegador interno para los mods que hay que descargar a mano de CurseForge.
//!
//! Abre la página de descarga de cada mod en una ventana aparte (hasta cuatro a la vez),
//! detecta el archivo que baja, lo pone en la instancia y pasa al siguiente. La web no puede
//! usar los comandos de la app: Tauri los rechaza en páginas externas sin un permiso `remote`.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use launcher_core::curseforge::BlockedFile;
use launcher_core::manual::{self, MAX_PAGES, Queue};
use launcher_core::paths::TempFile;
use launcher_core::usage::Use;
use serde::Serialize;
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{
    AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent,
};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

/// Cada ventana se llama `manual-downloads-<página>`.
const LABEL: &str = "manual-downloads-";
const MAIN: &str = "main";

fn label(page: usize) -> String {
    format!("{LABEL}{page}")
}

fn page_of(label: &str) -> Option<usize> {
    label.strip_prefix(LABEL)?.parse().ok()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Mods de una instancia que se están bajando.
struct Session {
    instance_id: String,
    queue: Queue,
}

struct Active {
    page: usize,
    /// Mod de la página desde la que se baja.
    page_file: Option<String>,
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
    file_name: Option<String>,
    state: Progress,
    message: Option<String>,
) {
    let event = ManualEvent {
        instance_id: instance_id.to_owned(),
        file_name,
        state,
        message,
    };
    let _ = app.emit_to(MAIN, "manual-download", event);
}

/// Abre en el navegador interno las páginas de los `files`, hasta `parallel` a la vez. Al
/// terminar uno, su ventana pasa al siguiente. Si ya había descargas de esta instancia, estos
/// pasan delante.
#[tauri::command]
pub async fn open_manual_downloads(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    files: Vec<BlockedFile>,
    parallel: usize,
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
    for f in installed {
        emit(&app, &id, Some(f.file_name), Progress::Done, None);
    }
    if missing.is_empty() {
        return Ok(());
    }
    let other = state
        .manual
        .lock()
        .session
        .as_ref()
        .is_some_and(|s| s.instance_id != id);
    if other {
        stop(&app);
    }
    let changed = {
        let mut inner = state.manual.lock();
        let session = inner.session.get_or_insert_with(|| Session {
            instance_id: id,
            queue: Queue::new(),
        });
        session.queue.add(missing, parallel)
    };
    for &page in &changed {
        show(&app, page)?;
    }
    if let Some(w) = changed
        .first()
        .and_then(|&p| app.get_webview_window(&label(p)))
    {
        let _ = w.set_focus();
    }
    Ok(())
}

/// Deja las descargas y cierra sus ventanas.
#[tauri::command]
pub async fn stop_manual_downloads(app: AppHandle) {
    stop(&app);
}

fn stop(app: &AppHandle) {
    let inner = std::mem::take(&mut *app.state::<AppState>().manual.lock());
    close_windows(app);
    if let Some(s) = inner.session {
        emit(app, &s.instance_id, None, Progress::Closed, None);
    }
}

fn close_windows(app: &AppHandle) {
    for page in 0..MAX_PAGES {
        if let Some(w) = app.get_webview_window(&label(page)) {
            let _ = w.close();
        }
    }
}

/// Si ya no queda ninguna página abierta, da la sesión por terminada.
fn end_if_over(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut inner = state.manual.lock();
    if let Some(s) = inner.session.take_if(|s| s.queue.is_over()) {
        drop(inner);
        emit(app, &s.instance_id, None, Progress::Closed, None);
    }
}

fn page_url(file: &BlockedFile) -> CmdResult<Url> {
    let url: Url = file.download_url.parse().map_err(err)?;
    if !manual::is_curseforge_url(&url) {
        return Err(format!("la página de {} no es de CurseForge", file.name));
    }
    Ok(url)
}

/// Lleva una ventana a la página que le toca, o la cierra si no le queda ninguna. No la pone
/// delante: así se puede seguir con otra cosa mientras pasa de un mod a otro.
fn show(app: &AppHandle, page: usize) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let current = state.manual.lock().session.as_ref().and_then(|s| {
        let file = s.queue.page(page)?.clone();
        Some((
            s.instance_id.clone(),
            file,
            s.queue.progress(),
            s.queue.limit(),
        ))
    });
    let window = app.get_webview_window(&label(page));
    let Some((instance_id, file, (n, total), limit)) = current else {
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
            let mut builder =
                WebviewWindowBuilder::new(app, label(page), WebviewUrl::External(url))
                    .title(title)
                    .inner_size(1100.0, 760.0)
                    // Un perfil por ventana: en Linux las descargas se avisan por perfil, y
                    // si lo compartieran no se sabría de qué ventana es cada una
                    .data_directory(state.paths.browser_dir(page))
                    // Los anuncios abren ventanas nuevas. Un enlace de CurseForge se sigue en esta
                    .on_new_window(move |url, _| {
                        if manual::is_curseforge_link(&url)
                            && let Some(w) = link_app.get_webview_window(&label(page))
                        {
                            let _ = w.navigate(url);
                        }
                        NewWindowResponse::Deny
                    })
                    .on_download(move |_, event| on_download(&download_app, page, event));
            if limit > 1
                && let Some((x, y, width, height)) = quarter(app, page)
            {
                builder = builder.position(x, y).inner_size(width, height);
            }
            let window = builder.build().map_err(err)?;
            download_unsupported_files(&window)?;
        }
    }
    emit(
        app,
        &instance_id,
        Some(file.file_name),
        Progress::Open,
        None,
    );
    Ok(())
}

/// Sitio de cada ventana cuando hay varias: un cuarto de la pantalla (x, y, ancho y alto).
fn quarter(app: &AppHandle, page: usize) -> Option<(f64, f64, f64, f64)> {
    /// Hueco para la barra de título, que no cuenta en el tamaño.
    const TITLE_BAR: f64 = 40.0;
    let monitor = app
        .get_webview_window(MAIN)?
        .current_monitor()
        .ok()
        .flatten()?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let origin = area.position.to_logical::<f64>(scale);
    let size = area.size.to_logical::<f64>(scale);
    let (w, h) = (size.width / 2.0, size.height / 2.0);
    let (col, row) = ((page % 2) as f64, (page / 2) as f64);
    Some((
        origin.x + col * w,
        origin.y + row * h,
        w,
        (h - TITLE_BAR).max(200.0),
    ))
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
fn on_download(app: &AppHandle, page: usize, event: DownloadEvent<'_>) -> bool {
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
            if !manual::is_expected_type(&name, &session.queue.pending()) {
                return false;
            }
            let Ok(file) = TempFile::new(&state.paths.pack_temp_dir()) else {
                return false;
            };
            *destination = file.path().to_owned();
            let instance_id = session.instance_id.clone();
            let page_file = session.queue.page(page).map(|f| f.file_name.clone());
            inner.active.push(Active {
                page,
                page_file: page_file.clone(),
                url,
                name,
                file,
            });
            drop(inner);
            emit(app, &instance_id, page_file, Progress::Downloading, None);
        }
        DownloadEvent::Finished { url, path, success } => {
            let Some(done) = take_active(&mut state.manual.lock().active, page, &url, path) else {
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
fn take_active(
    active: &mut Vec<Active>,
    page: usize,
    url: &Url,
    path: Option<PathBuf>,
) -> Option<Active> {
    let i = active
        .iter()
        .position(|a| path.as_deref() == Some(a.file.path()))
        .or_else(|| active.iter().position(|a| a.page == page && a.url == *url))?;
    Some(active.remove(i))
}

async fn finish(app: &AppHandle, done: Active, success: bool) {
    let state = app.state::<AppState>();
    let Some((id, pending)) = state
        .manual
        .lock()
        .session
        .as_ref()
        .map(|s| (s.instance_id.clone(), s.queue.pending()))
    else {
        return;
    };
    let page_file = done.page_file.clone();
    let result = if success {
        import(&state, &id, done, pending).await
    } else {
        Err("la descarga ha fallado; vuelve a intentarlo desde la página".into())
    };
    let file = match result {
        Ok(file) => file.file_name,
        Err(e) => return emit(app, &id, page_file, Progress::Error, Some(e)),
    };
    emit(app, &id, Some(file.clone()), Progress::Done, None);
    // Mientras tanto se pudo parar o empezar con otra instancia
    let changed = state
        .manual
        .lock()
        .session
        .as_mut()
        .filter(|s| s.instance_id == id)
        .and_then(|s| s.queue.finished(&file));
    if let Some(page) = changed
        && let Err(e) = show(app, page)
    {
        emit(app, &id, None, Progress::Error, Some(e));
    }
    end_if_over(app);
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
    if window.label() == MAIN {
        // Sin la ventana principal, las del navegador no pueden dejar la app abierta
        close_windows(app);
    } else if let Some(page) = page_of(window.label()) {
        let state = app.state::<AppState>();
        let closed = {
            let mut inner = state.manual.lock();
            inner.active.retain(|a| a.page != page);
            inner
                .session
                .as_mut()
                .and_then(|s| Some((s.instance_id.clone(), s.queue.close(page)?)))
        };
        if let Some((id, file)) = closed {
            emit(app, &id, Some(file.file_name), Progress::Closed, None);
        }
        end_if_over(app);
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
            page: 0,
            page_file: None,
            url: url(u),
            name: "x.jar".into(),
            file: TempFile::new(&tmp).unwrap(),
        };
        let mut active = vec![add("https://x/a"), add("https://x/b")];
        let second = active[1].file.path().to_owned();
        // La ruta manda; sin ella (macOS), la dirección
        let got = take_active(&mut active, 0, &url("https://x/otra"), Some(second)).unwrap();
        assert_eq!(got.url, url("https://x/b"));
        assert!(take_active(&mut active, 1, &url("https://x/a"), None).is_none());
        assert!(take_active(&mut active, 0, &url("https://x/a"), None).is_some());
        assert!(take_active(&mut active, 0, &url("https://x/a"), None).is_none());
        let _ = std::fs::remove_dir_all(tmp);
    }
}
