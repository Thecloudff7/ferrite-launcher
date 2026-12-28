//! Prueba sin UI: instala la última versión compatible de un modpack de Modrinth.
//!
//! ```sh
//! cargo run -p launcher-core --example modpack -- fabulously-optimized ./datos-prueba
//! ```
//! Añade `--launch` al final para arrancarlo con una cuenta offline al terminar.

use launcher_core::auth::Account;
use launcher_core::install::Installer;
use launcher_core::instance::InstanceManager;
use launcher_core::launch;
use launcher_core::modrinth;
use launcher_core::os::Env;
use launcher_core::paths::{LauncherPaths, TempFile};

#[tokio::main]
async fn main() -> launcher_core::Result<()> {
    let mut args = std::env::args().skip(1);
    let project = args.next().unwrap_or_else(|| "fabulously-optimized".into());
    let root = args.next().unwrap_or_else(|| "./datos-prueba".into());
    let launch_after = args.next().as_deref() == Some("--launch");

    let paths = LauncherPaths::new(std::path::absolute(&root)?);
    let http = reqwest::Client::builder()
        .user_agent(concat!("ferrite-launcher/", env!("CARGO_PKG_VERSION")))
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

    let tmp = TempFile::new(&paths.pack_temp_dir())?;
    modrinth::download_mrpack(&http, version, tmp.path()).await?;
    let open = || std::fs::File::open(tmp.path()).map(std::io::BufReader::new);
    eprintln!("{:?}", modrinth::inspect(open()?)?);
    let inst = modrinth::import(
        &http,
        &instances,
        open()?,
        Some("Modpacks".into()),
        &|d, t| {
            if d == t || d % 20 == 0 {
                eprintln!("mods: {d}/{t}");
            }
        },
    )
    .await?;
    println!("{}", serde_json::to_string_pretty(&inst)?);

    if launch_after {
        let env = Env::current();
        let game_dir = instances.game_dir(&inst.id);
        let prepared = Installer {
            http: &http,
            paths: &paths,
            env: &env,
        }
        .install(
            &inst.version,
            inst.loader.as_ref(),
            &game_dir,
            None,
            &|_| {},
        )
        .await?;
        let account = Account::offline("Steve")?;
        let cmd = launch::build(&prepared, &account, &inst.settings, &game_dir, &env);
        let status = tokio::process::Command::new(&cmd.java)
            .args(&cmd.args)
            .current_dir(&cmd.game_dir)
            .status()
            .await?;
        eprintln!("el juego terminó con {status}");
    }
    Ok(())
}
