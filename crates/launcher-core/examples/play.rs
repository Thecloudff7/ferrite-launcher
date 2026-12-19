//! Prueba del núcleo sin interfaz: instala una versión y la lanza en modo offline.
//!
//! ```sh
//! cargo run -p launcher-core --example play -- 1.21.1 Steve ./datos-prueba [fabric|quilt|forge|neoforge]
//! ```

use std::sync::Mutex;

use launcher_core::auth::Account;
use launcher_core::install::{Installer, Progress};
use launcher_core::instance::InstanceSettings;
use launcher_core::launch;
use launcher_core::loader::{self, LoaderKind, LoaderSpec};
use launcher_core::os::Env;
use launcher_core::paths::LauncherPaths;

#[tokio::main]
async fn main() -> launcher_core::Result<()> {
    let mut args = std::env::args().skip(1);
    let version = args.next().unwrap_or_else(|| "1.21.1".into());
    let user = args.next().unwrap_or_else(|| "Steve".into());
    let root = args.next().unwrap_or_else(|| "./datos-prueba".into());
    // Opcional: fabric, quilt, forge o neoforge (última versión estable del loader).
    let loader_kind = args.next();

    let paths = LauncherPaths::new(std::path::absolute(&root)?);
    let http = reqwest::Client::builder()
        .user_agent("ferrite-launcher-example")
        .build()?;
    let env = Env::current();
    let loader = match loader_kind.as_deref() {
        Some("fabric") => Some(LoaderKind::Fabric),
        Some("quilt") => Some(LoaderKind::Quilt),
        Some("forge") => Some(LoaderKind::Forge),
        Some("neoforge") => Some(LoaderKind::NeoForge),
        _ => None,
    };
    let loader = match loader {
        Some(kind) => Some(LoaderSpec {
            kind,
            version: loader::latest_stable(&http, kind, &version).await?,
        }),
        None => None,
    };
    let game_dir = paths.instances_dir().join("prueba").join(".minecraft");
    tokio::fs::create_dir_all(&game_dir).await?;

    let last = Mutex::new(None);
    let progress = |p: Progress| {
        let mut last = last.lock().unwrap();
        let pct = (p.done * 100).checked_div(p.total).unwrap_or(100);
        if *last != Some((p.stage, pct)) {
            eprintln!("{:?}: {}/{} ({pct}%)", p.stage, p.done, p.total);
            *last = Some((p.stage, pct));
        }
    };

    let prepared = Installer {
        http: &http,
        paths: &paths,
        env: &env,
    }
    .install(&version, loader.as_ref(), &game_dir, None, &progress)
    .await?;

    let account = Account::offline(&user)?;
    let cmd = launch::build(
        &prepared,
        &account,
        &InstanceSettings::default(),
        &game_dir,
        &env,
    );
    eprintln!("\n{}\n", cmd.redacted("0"));

    // Aquí heredamos la consola para ver la salida del juego directamente.
    let status = tokio::process::Command::new(&cmd.java)
        .args(&cmd.args)
        .current_dir(&cmd.game_dir)
        .status()
        .await?;
    eprintln!("el juego terminó con {status}");
    Ok(())
}
