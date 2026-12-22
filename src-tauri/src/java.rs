//! Comandos de la gestión de Java: proveedores, Javas instalados y detectados.

use std::path::PathBuf;

use launcher_core::java::detect::{self, JavaInfo};
use launcher_core::java::managed::{JavaManager, ManagedJava};
use launcher_core::java::provider::{self, Available};
use launcher_core::java::{JavaConfig, Provider};
use launcher_core::os::Env;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct ProviderView {
    id: Provider,
    label: &'static str,
    open_source: bool,
    /// Versiones que se pueden descargar desde Ajustes.
    majors: &'static [u32],
}

#[derive(Serialize)]
pub struct JavaOverview {
    config: JavaConfig,
    providers: Vec<ProviderView>,
    managed: Vec<ManagedJava>,
}

#[derive(Serialize, Clone)]
struct InstallProgress {
    provider: Provider,
    major: u32,
    done: u64,
    total: u64,
}

fn manager<'a>(state: &'a AppState, env: &'a Env) -> JavaManager<'a> {
    JavaManager {
        http: &state.http,
        paths: &state.paths,
        env,
    }
}

/// Preferencias, proveedores y Javas instalados por el launcher (rápido, sin ejecutar nada).
#[tauri::command]
pub async fn java_overview(state: State<'_, AppState>) -> CmdResult<JavaOverview> {
    let env = Env::current();
    Ok(JavaOverview {
        config: JavaConfig::load(&state.paths.java_config_file()).await,
        providers: Provider::ALL
            .iter()
            .map(|p| ProviderView {
                id: *p,
                label: p.label(),
                open_source: p.open_source(),
                majors: p.majors(),
            })
            .collect(),
        managed: manager(&state, &env).list().await,
    })
}

#[tauri::command]
pub async fn java_set_config(
    state: State<'_, AppState>,
    config: JavaConfig,
) -> CmdResult<JavaConfig> {
    config
        .save(&state.paths.java_config_file())
        .await
        .map_err(err)?;
    Ok(config)
}

/// Javas del sistema. Ejecuta cada candidato, así que puede tardar un poco.
#[tauri::command]
pub async fn java_detect() -> CmdResult<Vec<JavaInfo>> {
    Ok(detect::detect_system().await)
}

/// Comprueba una ruta a mano: devuelve su versión o un error si no es un Java.
#[tauri::command]
pub async fn java_probe(path: String) -> CmdResult<JavaInfo> {
    detect::probe(&PathBuf::from(path.trim()))
        .await
        .ok_or_else(|| "esa ruta no es un Java que funcione".to_owned())
}

/// Todas las versiones que ofrece un proveedor para este sistema (consulta su API).
#[tauri::command]
pub async fn java_available(
    state: State<'_, AppState>,
    provider: Provider,
) -> CmdResult<Vec<Available>> {
    provider::list_available(&state.http, provider, &Env::current())
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn java_install(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: Provider,
    major: u32,
) -> CmdResult<ManagedJava> {
    let env = Env::current();
    let progress = |done, total| {
        let _ = app.emit(
            "java-install-progress",
            InstallProgress {
                provider,
                major,
                done,
                total,
            },
        );
    };
    manager(&state, &env)
        .install(provider, major, &progress)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn java_remove(
    state: State<'_, AppState>,
    provider: Provider,
    major: u32,
) -> CmdResult<()> {
    let env = Env::current();
    manager(&state, &env)
        .remove(provider, major)
        .await
        .map_err(err)
}
