//! Ferrite Launcher en la terminal. Sin argumentos abre la interfaz interactiva; con una
//! orden (`ferrite jugar gtnh`) la ejecuta y termina. Usa los mismos datos que la app.

mod cli;
mod ctx;
mod fmt;
mod tui;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser};

#[derive(Parser)]
#[command(
    name = "ferrite",
    version,
    disable_version_flag = true,
    about = "Ferrite Launcher en la terminal. Sin ninguna orden, abre la interfaz.",
    disable_help_subcommand = true
)]
struct Args {
    /// Carpeta de datos (por defecto, la misma que usa la app)
    #[arg(
        long,
        value_name = "CARPETA",
        env = "FERRITE_DATOS",
        hide_env = true,
        global = true
    )]
    datos: Option<PathBuf>,
    /// Enseña la versión
    #[arg(short = 'V', long, action = clap::ArgAction::Version)]
    version: Option<bool>,
    #[command(subcommand)]
    orden: Option<cli::Command>,
}

/// Los títulos de la ayuda de clap vienen en inglés.
fn in_spanish(cmd: clap::Command, parent: &str) -> clap::Command {
    let mut usage = format!("{parent}{} [OPCIONES]", cmd.get_name());
    for arg in cmd.get_positionals() {
        usage.push_str(&format!(" {arg}"));
    }
    if cmd.has_subcommands() {
        usage.push_str(" [ORDEN]");
    }
    let path = format!("{parent}{} ", cmd.get_name());
    let mut template = String::from("{about}\n\nUso: {usage}\n\n");
    if cmd.has_subcommands() {
        template.push_str("Órdenes:\n{subcommands}\n\n");
    }
    if cmd.get_positionals().next().is_some() {
        template.push_str("Argumentos:\n{positionals}\n\n");
    }
    template.push_str("Opciones:\n{options}\n");
    cmd.help_template(template)
        .override_usage(usage)
        .disable_help_flag(true)
        .arg(
            clap::Arg::new("ayuda")
                .short('h')
                .long("help")
                .visible_alias("ayuda")
                .help("Enseña esta ayuda")
                .action(clap::ArgAction::Help),
        )
        .disable_help_subcommand(true)
        .mut_subcommands(|c| in_spanish(c, &path))
}

#[tokio::main]
async fn main() -> ExitCode {
    let matches = in_spanish(Args::command(), "").get_matches();
    let args = Args::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let result = match (ctx::Ctx::new(args.datos), args.orden) {
        (Err(e), _) => Err(e),
        (Ok(ctx), Some(cmd)) => cli::run(&ctx, cmd).await,
        (Ok(_), None) if !std::io::stdout().is_terminal() => {
            Err("la interfaz necesita una terminal; mira las órdenes con: ferrite --help".into())
        }
        (Ok(ctx), None) => tui::run(ctx).await.map(|()| 0),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
