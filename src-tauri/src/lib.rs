mod commands;

use launcher_core::auth::AccountStore;
use launcher_core::paths::LauncherPaths;
use tauri::Manager;
use tokio::sync::Mutex;

pub struct AppState {
    pub paths: LauncherPaths,
    pub http: reqwest::Client,
    pub accounts: Mutex<AccountStore>,
    /// Client ID de Azure. Se lee en tiempo de ejecución o se incrusta al compilar.
    pub ms_client_id: Option<String>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = LauncherPaths::from_system()?;
            let accounts =
                tauri::async_runtime::block_on(AccountStore::load(paths.accounts_file()))?;
            let ms_client_id = std::env::var("MC_LAUNCHER_MS_CLIENT_ID")
                .ok()
                .or(option_env!("MC_LAUNCHER_MS_CLIENT_ID").map(str::to_owned))
                .filter(|s| !s.trim().is_empty());
            let http = reqwest::Client::builder()
                .user_agent(concat!("rust-mc-launcher/", env!("CARGO_PKG_VERSION")))
                .build()?;

            app.manage(AppState {
                paths,
                http,
                accounts: Mutex::new(accounts),
                ms_client_id,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::add_offline_account,
            commands::start_microsoft_login,
            commands::finish_microsoft_login,
            commands::refresh_active_account,
            commands::remove_account,
            commands::set_active_account,
            commands::data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación");
}
