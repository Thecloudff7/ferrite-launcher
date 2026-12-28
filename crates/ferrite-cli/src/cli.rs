//! Órdenes directas: hacen una cosa y terminan. Con `--json` donde sirve para scripts.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};
use launcher_core::auth::Account;
use launcher_core::content::{self, ContentKind};
use launcher_core::instance::Instance;
use launcher_core::loader::LoaderKind;
use launcher_core::meta::VersionManifest;
use launcher_core::modrinth;
use launcher_core::stats::StatsStore;
use tokio::sync::oneshot;

use crate::ctx::{Ctx, PackResult, PlayEvent, Res, err, find_instance};
use crate::fmt;

#[derive(Subcommand)]
pub enum Command {
    /// Lista las instancias
    #[command(visible_alias = "ls")]
    Lista {
        /// Salida en JSON, para scripts
        #[arg(long)]
        json: bool,
    },
    /// Arranca una instancia (sin nombre, la última que jugaste)
    #[command(visible_alias = "play")]
    Jugar {
        /// Id o parte del nombre
        instancia: Option<String>,
        /// No enseña el registro del juego
        #[arg(short, long)]
        silencio: bool,
    },
    /// Crea una instancia
    #[command(visible_alias = "new")]
    Nueva {
        nombre: String,
        /// Versión de Minecraft (por defecto, la última)
        #[arg(long, value_name = "VERSIÓN")]
        mc: Option<String>,
        /// Loader (por defecto, ninguno)
        #[arg(long)]
        loader: Option<LoaderArg>,
        /// Versión del loader (por defecto, la última estable)
        #[arg(long, value_name = "VERSIÓN", requires = "loader")]
        loader_version: Option<String>,
        #[arg(long)]
        grupo: Option<String>,
    },
    /// Busca modpacks en Modrinth
    #[command(visible_alias = "search")]
    Buscar { texto: Vec<String> },
    /// Instala un modpack de Modrinth, un .mrpack, un .zip o una instancia de Prism
    #[command(visible_alias = "install")]
    Instalar {
        /// Nombre corto del modpack en Modrinth, archivo o carpeta
        origen: String,
    },
    /// Lista, activa, desactiva o actualiza los mods de una instancia
    Mods {
        /// Id o parte del nombre
        instancia: String,
        #[command(subcommand)]
        accion: Option<ModsAction>,
    },
    /// Cuentas de Minecraft
    #[command(visible_alias = "accounts")]
    Cuentas {
        #[command(subcommand)]
        accion: Option<AccountsAction>,
    },
    /// Tiempo jugado en este PC
    #[command(visible_alias = "stats")]
    Estadisticas,
    /// Abre la carpeta de una instancia
    #[command(visible_alias = "open")]
    Carpeta { instancia: String },
    /// Borra una instancia con sus mundos
    #[command(visible_alias = "rm")]
    Borrar {
        instancia: String,
        /// No pide confirmación
        #[arg(short = 'y', long)]
        si: bool,
    },
}

#[derive(Subcommand)]
pub enum ModsAction {
    /// Activa un mod
    Activar { nombre: String },
    /// Desactiva un mod sin borrarlo
    Desactivar { nombre: String },
    /// Busca versiones nuevas en Modrinth y las instala
    Actualizar {
        /// Solo dice cuáles hay
        #[arg(long)]
        ver: bool,
    },
}

#[derive(Subcommand)]
pub enum AccountsAction {
    /// Entra con una cuenta de Microsoft
    Entrar,
    /// Añade una cuenta sin conexión
    Offline { nombre: String },
    /// Elige la cuenta con la que se juega
    Usar { nombre: String },
    /// Quita una cuenta de este PC
    Quitar { nombre: String },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum LoaderArg {
    Fabric,
    Quilt,
    Forge,
    Neoforge,
}

impl From<LoaderArg> for LoaderKind {
    fn from(l: LoaderArg) -> Self {
        match l {
            LoaderArg::Fabric => Self::Fabric,
            LoaderArg::Quilt => Self::Quilt,
            LoaderArg::Forge => Self::Forge,
            LoaderArg::Neoforge => Self::NeoForge,
        }
    }
}

/// Escribe en la salida. Si quien la leía se ha ido (`ferrite lista | head`), termina en silencio.
fn say(text: impl std::fmt::Display) {
    if writeln!(std::io::stdout(), "{text}").is_err() {
        std::process::exit(0);
    }
}

fn paint(code: &str, text: &str) -> String {
    if std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

const GREEN: &str = "32";
const BOLD: &str = "1";
const DIM: &str = "2";

/// Barra de progreso en una línea de la salida de errores; sin terminal no dibuja nada.
fn bar(label: &str, done: u64, total: u64) {
    if !std::io::stderr().is_terminal() {
        return;
    }
    const WIDTH: usize = 28;
    let full = (done as usize * WIDTH).checked_div(total as usize);
    let full = full.unwrap_or(0).min(WIDTH);
    eprint!(
        "\r\x1b[K{label:<10} \x1b[32m{}\x1b[90m{}\x1b[0m {done}/{total}",
        "━".repeat(full),
        "━".repeat(WIDTH - full),
    );
    let _ = std::io::stderr().flush();
}

fn clear_bar() {
    if std::io::stderr().is_terminal() {
        eprint!("\r\x1b[K");
    }
}

/// Columna de ancho fijo contando letras.
fn col(text: &str, width: usize) -> String {
    let n = text.chars().count();
    if n > width {
        let cut: String = text.chars().take(width.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        format!("{text}{}", " ".repeat(width - n))
    }
}

async fn find(ctx: &Ctx, text: &str) -> Res<Instance> {
    let all = ctx.instances.list().await.map_err(err)?;
    find_instance(&all, text).cloned()
}

/// Devuelve el código de salida del programa.
pub async fn run(ctx: &Ctx, cmd: Command) -> Res<u8> {
    match cmd {
        Command::Lista { json } => list(ctx, json).await?,
        Command::Jugar {
            instancia,
            silencio,
        } => return play(ctx, instancia, silencio).await,
        Command::Nueva {
            nombre,
            mc,
            loader,
            loader_version,
            grupo,
        } => {
            let manifest = VersionManifest::fetch(&ctx.http).await.map_err(err)?;
            let mc = mc.unwrap_or_else(|| manifest.latest.release.clone());
            if manifest.find(&mc).is_none() {
                return Err(format!("la versión {mc} de Minecraft no existe"));
            }
            let loader = loader.map(LoaderKind::from);
            let i = ctx
                .create(&nombre, &mc, loader, loader_version, grupo)
                .await?;
            created(&i);
        }
        Command::Buscar { texto } => {
            let hits = modrinth::search(&ctx.http, &texto.join(" "), 0)
                .await
                .map_err(err)?;
            if hits.is_empty() {
                return Err("no hay modpacks que encajen".into());
            }
            for h in &hits {
                say(format_args!(
                    "{}  {}  {}",
                    paint(BOLD, &col(&h.title, 34)),
                    paint(GREEN, &col(&h.slug, 30)),
                    paint(DIM, &format!("{} descargas", fmt::count(h.downloads))),
                ));
            }
            say(format_args!(
                "\nPara instalar uno: ferrite instalar {}",
                hits[0].slug
            ));
        }
        Command::Instalar { origen } => {
            let progress = |done, total| bar("Mods", done, total);
            let path = PathBuf::from(&origen);
            let looks_like_file = origen.contains(['/', '\\'])
                || origen.ends_with(".zip")
                || origen.ends_with(".mrpack");
            let result = if path.exists() || looks_like_file {
                ctx.import_path(&path, &progress).await
            } else {
                ctx.install_modrinth(&origen, &progress).await
            };
            clear_bar();
            let PackResult { instance, blocked } = result?;
            created(&instance);
            if !blocked.is_empty() {
                say("\nCurseForge no deja descargar estos mods desde fuera de su web:");
                for b in &blocked {
                    say(format_args!("  {}\n    {}", b.name, b.url));
                }
            }
        }
        Command::Mods { instancia, accion } => mods(ctx, &instancia, accion).await?,
        Command::Cuentas { accion } => accounts(ctx, accion).await?,
        Command::Estadisticas => stats(ctx).await,
        Command::Carpeta { instancia } => {
            let i = find(ctx, &instancia).await?;
            let dir = ctx.instances.game_dir(&i.id);
            say(dir.display());
            crate::ctx::open_folder(&dir)?;
        }
        Command::Borrar { instancia, si } => {
            let i = find(ctx, &instancia).await?;
            if !si && !confirm(&format!("¿Borrar «{}» con sus mundos y mods?", i.name))? {
                say("No se ha borrado nada.");
                return Ok(1);
            }
            ctx.instances.delete(&i.id).await.map_err(err)?;
            say(format_args!("«{}» borrada.", i.name));
        }
    }
    Ok(0)
}

fn created(i: &Instance) {
    say(format_args!(
        "{} {} · Minecraft {} · {}",
        paint(GREEN, "✓"),
        paint(BOLD, &i.name),
        i.version,
        fmt::loader(i)
    ));
    say(format_args!("  Para jugar: ferrite jugar {}", i.id));
}

fn confirm(question: &str) -> Res<bool> {
    if !std::io::stdin().is_terminal() {
        return Err("hace falta confirmarlo: añade -y".into());
    }
    eprint!("{question} [s/N] ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(err)?;
    Ok(matches!(
        line.trim().to_lowercase().as_str(),
        "s" | "si" | "sí"
    ))
}

async fn list(ctx: &Ctx, json: bool) -> Res<()> {
    let mut all = ctx.instances.list().await.map_err(err)?;
    if json {
        say(serde_json::to_string_pretty(&all).map_err(err)?);
        return Ok(());
    }
    if all.is_empty() {
        say("Aún no hay instancias. Crea una con: ferrite nueva \"Mi mundo\"");
        return Ok(());
    }
    // Sin grupo, al final
    all.sort_by_key(|i| (i.group.is_none(), i.group.clone()));
    let stats = StatsStore::load(ctx.paths.stats_file()).await;
    let widest =
        |f: &dyn Fn(&Instance) -> usize, max| all.iter().map(f).max().unwrap_or(0).min(max);
    let name_w = widest(&|i| i.name.chars().count(), 40);
    let id_w = widest(&|i| i.id.chars().count(), 48);
    let now = fmt::now();
    let mut group = None;
    for i in &all {
        if group != Some(&i.group) {
            if group.is_some() {
                say("");
            }
            say(paint(BOLD, i.group.as_deref().unwrap_or("Sin grupo")));
            group = Some(&i.group);
        }
        let played = stats.get(i.cloud_key()).map_or(0, |s| s.total_secs);
        let loader = crate::ctx::loader_label(crate::ctx::loader_kind(i));
        say(format_args!(
            "{} {}  {}  {}  {}  {}  {}",
            if i.favorite { "★" } else { " " },
            col(&i.name, name_w),
            paint(GREEN, &col(&i.id, id_w)),
            col(&i.version, 8),
            col(loader, 8),
            col(&fmt::duration(played), 12),
            paint(DIM, &fmt::ago(i.last_played, now)),
        ));
    }
    Ok(())
}

async fn play(ctx: &Ctx, text: Option<String>, quiet: bool) -> Res<u8> {
    let inst = match text {
        Some(t) => find(ctx, &t).await?,
        None => ctx
            .instances
            .list()
            .await
            .map_err(err)?
            .into_iter()
            .filter(|i| i.last_played.is_some())
            .max_by_key(|i| i.last_played)
            .ok_or("todavía no has jugado a ninguna: di cuál, por ejemplo «ferrite jugar gtnh»")?,
    };
    eprintln!(
        "{} · Minecraft {} · {}",
        inst.name,
        inst.version,
        fmt::loader(&inst)
    );
    let on = |e: PlayEvent| match e {
        PlayEvent::Progress(p) => bar(fmt::stage(&p), p.done, p.total),
        PlayEvent::Started => {
            clear_bar();
            eprintln!("En marcha. Ctrl+C cierra el juego.");
        }
        PlayEvent::Log(line) if !quiet => {
            clear_bar();
            say(line);
        }
        PlayEvent::Log(_) => {}
    };
    let (kill_tx, kill_rx) = oneshot::channel();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            let _ = kill_tx.send(());
        }
    });
    let result = ctx.play(&inst.id, &on, kill_rx).await;
    clear_bar();
    match result? {
        Some(0) => Ok(0),
        Some(code) => {
            eprintln!("El juego terminó con el código {code}.");
            Ok(1)
        }
        // Lo ha cerrado una señal, normalmente el Ctrl+C de arriba
        None => Ok(130),
    }
}

async fn mods(ctx: &Ctx, text: &str, action: Option<ModsAction>) -> Res<()> {
    const KIND: ContentKind = ContentKind::Mods;
    let inst = find(ctx, text).await?;
    let dir = ctx.instances.game_dir(&inst.id);
    let items = content::list(&dir, KIND).map_err(err)?;
    let toggle = |name: &str, on: bool| {
        let q = name.to_lowercase();
        let hits: Vec<_> = items
            .iter()
            .filter(|m| m.name.to_lowercase() == q || m.file_name.to_lowercase() == q)
            .collect();
        let hits = if hits.is_empty() {
            items
                .iter()
                .filter(|m| m.name.to_lowercase().contains(&q))
                .collect()
        } else {
            hits
        };
        match hits[..] {
            [] => Err(format!("no hay ningún mod que se llame «{name}»")),
            [m] => {
                content::set_enabled(&dir, KIND, &m.file_name, on).map_err(err)?;
                let what = if on { "activado" } else { "desactivado" };
                say(format_args!("{} {what}.", m.name));
                Ok(())
            }
            _ => {
                let names: Vec<_> = hits.iter().map(|m| format!("  {}", m.name)).collect();
                Err(format!("«{name}» encaja con varios:\n{}", names.join("\n")))
            }
        }
    };
    match action {
        None if items.is_empty() => say(format_args!("«{}» no tiene mods.", inst.name)),
        None => {
            for m in &items {
                say(format_args!(
                    "{} {}  {}",
                    if m.enabled {
                        paint(GREEN, "●")
                    } else {
                        "○".into()
                    },
                    col(&m.name, 40),
                    paint(DIM, m.version.as_deref().unwrap_or("")),
                ));
            }
        }
        Some(ModsAction::Activar { nombre }) => toggle(&nombre, true)?,
        Some(ModsAction::Desactivar { nombre }) => toggle(&nombre, false)?,
        Some(ModsAction::Actualizar { ver }) => {
            let mut updates = ctx.check_updates(&inst, KIND).await?;
            updates.retain(|u| u.update.is_some());
            if updates.is_empty() {
                say("Todo está al día.");
                return Ok(());
            }
            for u in &updates {
                let new = u.update.as_ref().map_or("", |n| &n.version_number);
                say(format_args!(
                    "{}  {} → {}",
                    col(u.title.as_deref().unwrap_or(&u.file_name), 40),
                    u.current.as_deref().unwrap_or("?"),
                    paint(GREEN, new)
                ));
            }
            if ver {
                return Ok(());
            }
            let progress = |done, total| bar("Mods", done, total);
            let (ok, failed) = ctx.apply_updates(&inst.id, KIND, &updates, &progress).await;
            clear_bar();
            say(format_args!("{ok} actualizados."));
            if !failed.is_empty() {
                return Err(format!("no se pudieron actualizar:\n{}", failed.join("\n")));
            }
        }
    }
    Ok(())
}

async fn accounts(ctx: &Ctx, action: Option<AccountsAction>) -> Res<()> {
    let mut store = ctx.accounts().await?;
    let id_of = |name: &str| {
        store
            .accounts
            .iter()
            .find(|a| a.username.eq_ignore_ascii_case(name))
            .map(|a| a.uuid)
            .ok_or_else(|| format!("no hay ninguna cuenta «{name}»"))
    };
    match action {
        None if store.accounts.is_empty() => {
            say("Aún no hay cuentas. Entra con la tuya: ferrite cuentas entrar");
        }
        None => {
            for a in &store.accounts {
                say(format_args!(
                    "{} {}  {}",
                    if store.active == Some(a.uuid) {
                        paint(GREEN, "●")
                    } else {
                        "○".into()
                    },
                    col(&a.username, 16),
                    paint(
                        DIM,
                        if a.is_microsoft() {
                            "Microsoft"
                        } else {
                            "Sin conexión"
                        }
                    ),
                ));
            }
        }
        Some(AccountsAction::Entrar) => {
            let ms = ctx.microsoft()?;
            let code = ms.start_device_login().await.map_err(err)?;
            say(format_args!(
                "Abre {} y escribe este código: {}",
                code.verification_uri,
                paint(BOLD, &code.user_code)
            ));
            let account = ms.finish_device_login(&code).await.map_err(err)?;
            say(format_args!("Hola, {}.", account.username));
            ctx.add_account(account).await?;
        }
        Some(AccountsAction::Offline { nombre }) => {
            ctx.add_account(Account::offline(&nombre).map_err(err)?)
                .await?;
            say(format_args!("Cuenta sin conexión «{nombre}» añadida."));
        }
        Some(AccountsAction::Usar { nombre }) => {
            let id = id_of(&nombre)?;
            store.set_active(id);
            store.save().await.map_err(err)?;
            say(format_args!("Ahora juegas con {nombre}."));
        }
        Some(AccountsAction::Quitar { nombre }) => {
            let id = id_of(&nombre)?;
            store.remove(id);
            store.save().await.map_err(err)?;
            say(format_args!("{nombre} ya no está en este PC."));
        }
    }
    Ok(())
}

async fn stats(ctx: &Ctx) {
    let store = StatsStore::load(ctx.paths.stats_file()).await;
    let mut rows: Vec<_> = store.all().iter().collect();
    rows.sort_by_key(|(_, s)| std::cmp::Reverse(s.total_secs));
    let total: u64 = rows.iter().map(|(_, s)| s.total_secs).sum();
    let max = rows.first().map_or(1, |(_, s)| s.total_secs.max(1));
    say(format_args!(
        "Tiempo jugado: {}\n",
        paint(BOLD, &fmt::duration(total))
    ));
    for (key, s) in rows {
        let bar = "━".repeat((s.total_secs * 24 / max) as usize);
        say(format_args!(
            "{}  {}  {}",
            col(s.name.as_deref().unwrap_or(key), 32),
            paint(GREEN, &col(&bar, 24)),
            fmt::duration(s.total_secs)
        ));
    }
}
