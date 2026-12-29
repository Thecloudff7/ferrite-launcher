mod accounts;
mod appimage;
mod backups;
mod cloud;
mod content;
mod instances;
mod java;
mod manual;
mod modpacks;
mod stats;

use std::sync::Arc;

use launcher_core::auth::AccountStore;
use launcher_core::backup::google::{GoogleConfig, GoogleDrive};
use launcher_core::backup::{Provider, ProviderStore, Sessions};
use launcher_core::cloud::{Cloud, CloudConfig, Session, SessionStore};
use launcher_core::curseforge::CurseForge;
use launcher_core::instance::InstanceManager;
use launcher_core::meta::VersionManifest;
use launcher_core::paths::LauncherPaths;
use launcher_core::secret::Vault;
use launcher_core::stats::StatsStore;
use launcher_core::usage::InstanceUsage;
use tauri::Manager;
use tokio::sync::{Mutex, Notify};

pub struct AppState {
    pub paths: LauncherPaths,
    pub http: reqwest::Client,
    pub accounts: Mutex<AccountStore>,
    pub vault: Vault,
    pub instances: InstanceManager,
    /// Lista de versiones de Mojang, cacheada mientras la app está abierta.
    pub manifest: Mutex<Option<VersionManifest>>,
    /// Qué instancias están jugando, con una copia en marcha o cambiando archivos.
    pub usage: InstanceUsage,
    /// Para forzar el cierre del juego de una instancia.
    pub killers: Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Sender<()>>>,
    /// Client ID de Azure. Se lee en tiempo de ejecución o se incrusta al compilar.
    pub ms_client_id: Option<String>,
    /// Cliente de CurseForge; `None` si se compiló sin clave.
    pub curseforge: Option<CurseForge>,
    /// Cuenta del launcher en Supabase. `None` si se compiló sin proyecto.
    pub cloud: Option<Cloud>,
    pub cloud_store: SessionStore,
    pub cloud_session: Mutex<Option<Session>>,
    /// Tiempo jugado por instancia.
    pub stats: Mutex<StatsStore>,
    /// Servicios de copias con cliente OAuth configurado (Google Drive...).
    pub backup_providers: Vec<Provider>,
    /// Tokens de esos servicios, solo en este PC.
    pub backup_store: ProviderStore,
    pub backup_sessions: Mutex<Sessions>,
    /// Login en el navegador en curso, para poder cancelarlo.
    pub backup_login: Mutex<Option<Arc<Notify>>>,
    /// Descargas en el navegador interno.
    pub manual: manual::ManualDownloads,
}

/// Client ID de la app de Azure del proyecto. No es secreto: va dentro de la app.
/// Se puede cambiar con la variable `MC_LAUNCHER_MS_CLIENT_ID`.
const DEFAULT_MS_CLIENT_ID: &str = "1493a1ad-76e7-4b54-a896-e890f510ee42";

/// Proyecto de Supabase de la cuenta del launcher. Tampoco es secreto: la clave
/// publicable solo deja hacer lo que permiten las políticas RLS de `supabase/schema.sql`.
/// Se puede cambiar con `MC_LAUNCHER_SUPABASE_URL` y `MC_LAUNCHER_SUPABASE_KEY`.
const DEFAULT_SUPABASE_URL: &str = "https://bdqpgjhtkejhzzugxnrc.supabase.co";
const DEFAULT_SUPABASE_KEY: &str = "sb_publishable_SMFGZOXU8-vTh6YRQIvkjA_1LNLSFK1";

/// Cliente OAuth de Google (tipo «App de escritorio») para las copias en Drive.
/// El client ID no es secreto. El «secreto» de un cliente de escritorio tampoco lo es
/// de verdad (va dentro de la app), pero no se deja en el repo: se pasa con
/// `MC_LAUNCHER_GOOGLE_CLIENT_SECRET` al ejecutar o al compilar, o en `.env.local` (ver `build.rs`).
/// Sin secreto no se ofrece Google Drive, porque Google lo exige para canjear el código.
const DEFAULT_GOOGLE_CLIENT_ID: &str =
    "15778560687-8213ecr3207gfvaedvasakm0pvb1kni2.apps.googleusercontent.com";

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `true` si lo instaló un gestor de paquetes (AUR), que es quien trae las versiones nuevas.
/// Lo indica el script de `packaging/aur/ferrite-launcher.sh`.
#[tauri::command]
fn system_package() -> bool {
    std::env::var_os("FERRITE_SYSTEM_PACKAGE").is_some_and(|v| !v.is_empty())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Sin su manejo de enlaces: se mete también en el navegador interno, donde no tiene
        // permiso, y los que abren otra pestaña no harían nada. La interfaz usa `openUrl`
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let paths = LauncherPaths::from_system()?;
            let vault = tauri::async_runtime::block_on(Vault::open(&[
                paths.accounts_file(),
                paths.cloud_file(),
                paths.backup_accounts_file(),
            ]));
            let accounts = tauri::async_runtime::block_on(AccountStore::load(
                paths.accounts_file(),
                vault.clone(),
            ))?;
            // Prioridad: variable al ejecutar > variable al compilar > ID del proyecto.
            // Una variable vacía cuenta como no definida.
            let non_empty = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
            let ms_client_id = std::env::var("MC_LAUNCHER_MS_CLIENT_ID")
                .ok()
                .and_then(|s| non_empty(&s))
                .or_else(|| option_env!("MC_LAUNCHER_MS_CLIENT_ID").and_then(non_empty))
                .or_else(|| non_empty(DEFAULT_MS_CLIENT_ID));
            let http = reqwest::Client::builder()
                .user_agent(concat!("ferrite-launcher/", env!("CARGO_PKG_VERSION")))
                .build()?;

            // Clave de CurseForge: variable al ejecutar > incrustada al compilar (secreto del
            // CI). Sin ninguna, CurseForge queda desactivado.
            let cf_key = std::env::var("CURSEFORGE_API_KEY")
                .ok()
                .and_then(|s| non_empty(&s))
                .or_else(|| option_env!("CURSEFORGE_API_KEY").and_then(non_empty));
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
            let cloud_store = SessionStore::new(paths.cloud_file(), vault.clone());

            // Copias en la nube del usuario. Cliente propio sin redirecciones: la subida
            // reanudable de Drive responde 308 sin `Location`.
            let backup_http = reqwest::Client::builder()
                .user_agent(concat!("ferrite-launcher/", env!("CARGO_PKG_VERSION")))
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            let mut backup_providers = vec![];
            let google_id = env(
                "MC_LAUNCHER_GOOGLE_CLIENT_ID",
                option_env!("MC_LAUNCHER_GOOGLE_CLIENT_ID"),
                DEFAULT_GOOGLE_CLIENT_ID,
            );
            let google_secret = env(
                "MC_LAUNCHER_GOOGLE_CLIENT_SECRET",
                option_env!("MC_LAUNCHER_GOOGLE_CLIENT_SECRET"),
                "",
            );
            if let (Some(client_id), Some(secret)) = (google_id, google_secret) {
                backup_providers.push(Provider::GoogleDrive(GoogleDrive::new(
                    backup_http.clone(),
                    GoogleConfig {
                        client_id,
                        client_secret: Some(secret),
                    },
                )));
            }
            let backup_store = ProviderStore::new(paths.backup_accounts_file(), vault.clone());
            let backup_sessions = tauri::async_runtime::block_on(backup_store.load());
            let cloud_session = tauri::async_runtime::block_on(cloud_store.load());

            let stats = tauri::async_runtime::block_on(StatsStore::load(paths.stats_file()));

            app.manage(AppState {
                killers: Mutex::new(Default::default()),
                stats: Mutex::new(stats),
                curseforge,
                instances: InstanceManager::new(paths.instances_dir()),
                paths,
                http,
                accounts: Mutex::new(accounts),
                vault,
                manifest: Mutex::new(None),
                usage: InstanceUsage::default(),
                ms_client_id,
                cloud,
                cloud_store,
                cloud_session: Mutex::new(cloud_session),
                backup_providers,
                backup_store,
                backup_sessions: Mutex::new(backup_sessions),
                backup_login: Mutex::new(None),
                manual: Default::default(),
            });
            Ok(())
        })
        .on_window_event(manual::on_window_event)
        .invoke_handler(tauri::generate_handler![
            system_package,
            accounts::list_accounts,
            accounts::add_offline_account,
            accounts::start_microsoft_login,
            accounts::finish_microsoft_login,
            accounts::refresh_active_account,
            accounts::remove_account,
            accounts::set_active_account,
            accounts::data_dir,
            appimage::appimage_menu_should_ask,
            appimage::appimage_menu_answer,
            instances::list_versions,
            instances::list_instances,
            instances::instance_icon,
            instances::find_instance_icon,
            instances::instance_original_icon,
            instances::set_instance_icon,
            instances::list_servers,
            instances::save_servers,
            instances::list_loader_versions,
            instances::create_instance,
            instances::delete_instance,
            instances::update_instance,
            instances::get_defaults,
            instances::set_defaults,
            instances::rename_group,
            instances::copy_instance,
            instances::open_instance_folder,
            instances::open_instance_subfolder,
            instances::kill_instance,
            instances::launch_instance,
            java::java_overview,
            java::java_set_config,
            java::java_detect,
            java::java_probe,
            java::java_available,
            java::java_install,
            java::java_remove,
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
            modpacks::curseforge_search,
            modpacks::curseforge_files,
            modpacks::curseforge_install,
            modpacks::import_pack_file,
            manual::open_manual_downloads,
            manual::stop_manual_downloads,
            modpacks::prism_detect,
            modpacks::prism_list,
            modpacks::prism_import,
            cloud::cloud_status,
            cloud::cloud_sign_up,
            cloud::cloud_sign_in,
            cloud::cloud_sign_out,
            cloud::cloud_recover,
            cloud::cloud_reset_password,
            cloud::cloud_set_password,
            cloud::cloud_list,
            cloud::cloud_sync,
            cloud::cloud_forget,
            cloud::cloud_restore,
            stats::get_stats,
            backups::backup_providers,
            backups::backup_connect,
            backups::backup_cancel_connect,
            backups::backup_disconnect,
            backups::list_worlds,
            backups::backup_list,
            backups::backup_create,
            backups::backup_restore,
            backups::backup_delete,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación");
}
