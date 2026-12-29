//! Prueba sin UI de CurseForge: busca un modpack, lo importa y deja listo el
//! loader (sin abrir el juego). Necesita la variable `CURSEFORGE_API_KEY`.
//!
//! ```sh
//! CURSEFORGE_API_KEY=... cargo run -p launcher-core --example curseforge -- "all the mods" ./datos-prueba
//! ```

use launcher_core::curseforge::CurseForge;
use launcher_core::install::Installer;
use launcher_core::instance::InstanceManager;
use launcher_core::os::Env;
use launcher_core::paths::{LauncherPaths, TempFile};
use launcher_core::{Error, Result};

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let query = args.next().unwrap_or_default();
    let root = args.next().unwrap_or_else(|| "./datos-prueba".into());

    let http = reqwest::Client::builder()
        .user_agent(concat!("ferrite-launcher/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let cf = CurseForge::new(http.clone(), std::env::var("CURSEFORGE_API_KEY").ok())
        .ok_or_else(|| Error::Other("falta CURSEFORGE_API_KEY".into()))?;
    let paths = LauncherPaths::new(std::path::absolute(&root)?);
    let instances = InstanceManager::new(paths.instances_dir());

    let hits = cf.search(&query, 0).await?;
    eprintln!("{} resultados:", hits.len());
    for h in hits.iter().take(5) {
        eprintln!("  {} ({:.0} descargas)", h.name, h.download_count);
    }

    // El primer resultado con un archivo descargable
    for hit in &hits {
        let files = cf.files(hit.id).await?;
        let Some(file) = files.iter().find(|f| f.download_url.is_some()) else {
            continue;
        };
        eprintln!("\nInstalando {} — {}", hit.name, file.display_name);
        let tmp = TempFile::new(&paths.pack_temp_dir())?;
        cf.download_pack(file, tmp.path()).await?;
        let pack = std::io::BufReader::new(std::fs::File::open(tmp.path())?);
        let report = cf
            .import(&instances, pack, Some("Modpacks".into()), &|d, t| {
                if d == t || d % 50 == 0 {
                    eprintln!("  archivos: {d}/{t}");
                }
            })
            .await?;
        let inst = &report.instance;
        eprintln!(
            "Instancia {} (MC {}, loader {:?})",
            inst.name, inst.version, inst.loader
        );
        eprintln!("{} mods hay que bajarlos a mano", report.blocked.len());
        for f in &report.blocked {
            eprintln!("  {}", f.file_name);
        }

        let env = Env::current();
        Installer {
            http: &http,
            paths: &paths,
            env: &env,
        }
        .install(
            &inst.version,
            inst.loader.as_ref(),
            &instances.game_dir(&inst.id),
            None,
            &|p| {
                if p.done == p.total {
                    eprintln!("  {:?} listo ({})", p.stage, p.total);
                }
            },
        )
        .await?;
        eprintln!("\nOK: modpack instalado y listo para jugar");
        return Ok(());
    }
    Err(Error::Other(
        "ningún resultado tenía archivos descargables".into(),
    ))
}
