//! Prueba sin UI: instala la última versión compatible de un modpack de Modrinth.
//!
//! ```sh
//! cargo run -p launcher-core --example modpack -- fabulously-optimized ./datos-prueba
//! ```
//! Después se puede lanzar con el ejemplo `play` usando la versión y el loader que imprime.

use launcher_core::instance::InstanceManager;
use launcher_core::modrinth;
use launcher_core::paths::LauncherPaths;

#[tokio::main]
async fn main() -> launcher_core::Result<()> {
    let mut args = std::env::args().skip(1);
    let project = args.next().unwrap_or_else(|| "fabulously-optimized".into());
    let root = args.next().unwrap_or_else(|| "./datos-prueba".into());

    let paths = LauncherPaths::new(std::path::absolute(&root)?);
    let http = reqwest::Client::builder()
        .user_agent(concat!("rust-mc-launcher/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let instances = InstanceManager::new(paths.instances_dir());

    let versions = modrinth::versions(&http, &project).await?;
    let version = versions
        .iter()
        .find(|v| v.supported())
        .ok_or_else(|| launcher_core::Error::Other("ninguna versión compatible".into()))?;
    eprintln!(
        "Instalando {project} {} (MC {:?})",
        version.version_number, version.game_versions
    );

    let bytes = modrinth::download_mrpack(&http, version).await?;
    eprintln!("{:?}", modrinth::inspect(&bytes)?);
    let inst = modrinth::import(
        &http,
        &instances,
        &bytes,
        Some("Modpacks".into()),
        &|d, t| {
            if d == t || d % 20 == 0 {
                eprintln!("mods: {d}/{t}");
            }
        },
    )
    .await?;
    println!("{}", serde_json::to_string_pretty(&inst)?);
    Ok(())
}
