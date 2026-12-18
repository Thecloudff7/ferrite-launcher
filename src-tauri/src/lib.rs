mod accounts;
mod content;
mod instances;
mod modpacks;

use std::collections::HashSet;

use launcher_core::auth::AccountStore;
use launcher_core::curseforge::{self, CurseForge};
use launcher_core::instance::InstanceManager;
use launcher_core::meta::VersionManifest;
use launcher_core::paths::LauncherPaths;
use tauri::Manager;
use tokio::sync::{Mutex, RwLock};

pub struct AppState {
    pub paths: LauncherPaths,
    pub http: reqwest::Client,
    pub accounts: Mutex<AccountStore>,
    pub instances: InstanceManager,
    /// Lista de versiones de Mojang, cacheada mientras la app está abierta.
    pub manifest: Mutex<Option<VersionManifest>>,
    /// Instancias con el juego abierto.
    pub running: Mutex<HashSet<String>>,
    /// Client ID de Azure. Se lee en tiempo de ejecución o se incrusta al compilar.
    pub ms_client_id: Option<String>,
    /// Cliente de CurseForge con la clave activa; `None` si no hay ninguna.
    pub curseforge: RwLock<Option<CurseForge>>,
    /// Clave incrustada al compilar o pasada por variable (no se muestra en la UI).
    pub builtin_cf_key: Option<String>,
}

/// Client ID de la app de Azure del proyecto. No es secreto: va dentro de la app.
/// Se puede cambiar con la variable `MC_LAUNCHER_MS_CLIENT_ID`.
const DEFAULT_MS_CLIENT_ID: &str = "1493a1ad-76e7-4b54-a896-e890f510ee42";

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let paths = LauncherPaths::from_system()?;
            let accounts =
                tauri::async_runtime::block_on(AccountStore::load(paths.accounts_file()))?;
            // Prioridad: variable al ejecutar > variable al compilar > ID del proyecto.
            // Una variable vacía cuenta como no definida.
            let non_empty = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
            let ms_client_id = std::env::var("MC_LAUNCHER_MS_CLIENT_ID")
                .ok()
                .and_then(|s| non_empty(&s))
                .or_else(|| option_env!("MC_LAUNCHER_MS_CLIENT_ID").and_then(non_empty))
                .or_else(|| non_empty(DEFAULT_MS_CLIENT_ID));
            let http = reqwest::Client::builder()
                .user_agent(concat!("rust-mc-launcher/", env!("CARGO_PKG_VERSION")))
                .build()?;

            // Clave de CurseForge. Prioridad: la que pega el usuario en Ajustes >
            // variable al ejecutar > incrustada al compilar (secreto del CI).
            let builtin_cf_key = std::env::var("CURSEFORGE_API_KEY")
                .ok()
                .and_then(|s| non_empty(&s))
                .or_else(|| option_env!("CURSEFORGE_API_KEY").and_then(non_empty));
            let user_cf_key = tauri::async_runtime::block_on(curseforge::load_user_key(
                &paths.curseforge_key_file(),
            ));
            let curseforge =
                CurseForge::new(http.clone(), user_cf_key.or_else(|| builtin_cf_key.clone()));

            app.manage(AppState {
                curseforge: RwLock::new(curseforge),
                builtin_cf_key,
                instances: InstanceManager::new(paths.instances_dir()),
                paths,
                http,
                accounts: Mutex::new(accounts),
                manifest: Mutex::new(None),
                running: Mutex::new(HashSet::new()),
                ms_client_id,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts::list_accounts,
            accounts::add_offline_account,
            accounts::start_microsoft_login,
            accounts::finish_microsoft_login,
            accounts::refresh_active_account,
            accounts::remove_account,
            accounts::set_active_account,
            accounts::data_dir,
            instances::list_versions,
            instances::list_instances,
            instances::list_loader_versions,
            instances::create_instance,
            instances::delete_instance,
            instances::update_instance,
            instances::get_defaults,
            instances::set_defaults,
            instances::rename_group,
            instances::copy_instance,
            instances::open_instance_folder,
            instances::launch_instance,
            content::list_content,
            content::set_content_enabled,
            content::remove_content,
            content::add_content_files,
            content::open_content_folder,
            content::check_content_updates,
            content::update_content,
            modpacks::modrinth_search,
            modpacks::modrinth_versions,
            modpacks::modrinth_install,
            modpacks::curseforge_available,
            modpacks::curseforge_key_status,
            modpacks::set_curseforge_key,
            modpacks::curseforge_search,
            modpacks::curseforge_files,
            modpacks::curseforge_install,
            modpacks::import_pack,
            modpacks::import_pack_file,
            modpacks::prism_detect,
            modpacks::prism_list,
            modpacks::prism_import,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación");
}
