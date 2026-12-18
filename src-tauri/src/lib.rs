mod accounts;
mod cloud;
mod instances;
mod modpacks;

use std::collections::HashSet;

use launcher_core::auth::AccountStore;
use launcher_core::cloud::{Cloud, CloudConfig, Session, SessionStore};
use launcher_core::curseforge::CurseForge;
use launcher_core::instance::InstanceManager;
use launcher_core::meta::VersionManifest;
use launcher_core::paths::LauncherPaths;
use tauri::Manager;
use tokio::sync::Mutex;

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
    /// `None` si el launcher se compiló sin clave de CurseForge.
    pub curseforge: Option<CurseForge>,
    /// Cuenta del launcher en Supabase. `None` si se compiló sin proyecto.
    pub cloud: Option<Cloud>,
    pub cloud_store: SessionStore,
    pub cloud_session: Mutex<Option<Session>>,
}

/// Client ID de la app de Azure del proyecto. No es secreto: va dentro de la app.
/// Se puede cambiar con la variable `MC_LAUNCHER_MS_CLIENT_ID`.
const DEFAULT_MS_CLIENT_ID: &str = "1493a1ad-76e7-4b54-a896-e890f510ee42";

/// Proyecto de Supabase de la cuenta del launcher. Tampoco es secreto: la clave
/// publicable solo deja hacer lo que permiten las políticas RLS de `supabase/schema.sql`.
/// Se puede cambiar con `MC_LAUNCHER_SUPABASE_URL` y `MC_LAUNCHER_SUPABASE_KEY`.
const DEFAULT_SUPABASE_URL: &str = "https://bdqpgjhtkejhzzugxnrc.supabase.co";
const DEFAULT_SUPABASE_KEY: &str = "sb_publishable_SMFGZOXU8-vTh6YRQIvkjA_1LNLSFK1";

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

            // Clave de CurseForge: variable al ejecutar o incrustada al compilar (secreto del CI).
            let cf_key = std::env::var("CURSEFORGE_API_KEY")
                .ok()
                .or_else(|| option_env!("CURSEFORGE_API_KEY").map(str::to_owned));
            let curseforge = CurseForge::new(http.clone(), cf_key);

            // Proyecto de Supabase: variable al ejecutar > al compilar > el del proyecto.
            let env = |name: &str, built: Option<&str>, default: &str| {
                std::env::var(name)
                    .ok()
                    .and_then(|s| non_empty(&s))
                    .or_else(|| built.and_then(non_empty))
                    .or_else(|| non_empty(default))
            };
            let cloud = CloudConfig::new(
                env(
                    "MC_LAUNCHER_SUPABASE_URL",
                    option_env!("MC_LAUNCHER_SUPABASE_URL"),
                    DEFAULT_SUPABASE_URL,
                ),
                env(
                    "MC_LAUNCHER_SUPABASE_KEY",
                    option_env!("MC_LAUNCHER_SUPABASE_KEY"),
                    DEFAULT_SUPABASE_KEY,
                ),
            )
            .map(|cfg| Cloud::new(http.clone(), cfg));
            let cloud_store = SessionStore::new(paths.cloud_file());
            let cloud_session = tauri::async_runtime::block_on(cloud_store.load());

            app.manage(AppState {
                curseforge,
                instances: InstanceManager::new(paths.instances_dir()),
                paths,
                http,
                accounts: Mutex::new(accounts),
                manifest: Mutex::new(None),
                running: Mutex::new(HashSet::new()),
                ms_client_id,
                cloud,
                cloud_store,
                cloud_session: Mutex::new(cloud_session),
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
            modpacks::modrinth_search,
            modpacks::modrinth_versions,
            modpacks::modrinth_install,
            modpacks::curseforge_available,
            modpacks::curseforge_search,
            modpacks::curseforge_files,
            modpacks::curseforge_install,
            modpacks::import_pack,
            modpacks::import_pack_file,
            cloud::cloud_status,
            cloud::cloud_sign_up,
            cloud::cloud_sign_in,
            cloud::cloud_sign_out,
            cloud::cloud_list,
            cloud::cloud_sync,
            cloud::cloud_forget,
            cloud::cloud_restore,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación");
}
