//! Construye la línea de comandos de Java y arranca el juego.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;

use crate::Result;
use crate::auth::{Account, AccountKind};
use crate::install::Prepared;
use crate::instance::InstanceSettings;
use crate::meta::version::resolve_args;
use crate::os::{Env, OsName};

pub const LAUNCHER_NAME: &str = "ferrite-launcher";

#[derive(Debug, Clone)]
pub struct LaunchCommand {
    pub java: std::path::PathBuf,
    pub args: Vec<String>,
    pub game_dir: std::path::PathBuf,
}

impl LaunchCommand {
    /// Versión para logs: oculta el token de acceso.
    pub fn redacted(&self, token: &str) -> String {
        let mut line = self.java.display().to_string();
        for a in &self.args {
            line.push(' ');
            if !token.is_empty() && a == token {
                line.push_str("<token>");
            } else {
                line.push_str(a);
            }
        }
        line
    }

    pub fn spawn(&self) -> Result<tokio::process::Child> {
        let mut cmd = tokio::process::Command::new(&self.java);
        cmd.args(&self.args)
            .current_dir(&self.game_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(false);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        Ok(cmd.spawn()?)
    }
}

/// Token que se pasa al juego. Las cuentas offline usan un valor de relleno.
pub fn access_token(account: &Account) -> &str {
    match &account.kind {
        AccountKind::Microsoft { access_token, .. } => access_token,
        AccountKind::Offline => "0",
    }
}

pub fn build(
    prepared: &Prepared,
    account: &Account,
    settings: &InstanceSettings,
    game_dir: &Path,
    env: &Env,
) -> LaunchCommand {
    let v = &prepared.version;
    let sep = env.os.classpath_separator();
    let classpath = prepared
        .classpath
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(sep);

    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", account.username.clone()),
        ("auth_uuid", account.uuid.simple().to_string()),
        ("auth_access_token", access_token(account).to_owned()),
        ("auth_session", access_token(account).to_owned()),
        ("auth_xuid", String::new()),
        ("clientid", String::new()),
        (
            "user_type",
            if account.is_microsoft() {
                "msa"
            } else {
                "legacy"
            }
            .to_owned(),
        ),
        ("user_properties", "{}".to_owned()),
        ("version_name", v.id.clone()),
        (
            "version_type",
            v.kind.clone().unwrap_or_else(|| "release".into()),
        ),
        ("game_directory", game_dir.display().to_string()),
        ("assets_root", prepared.assets_root.display().to_string()),
        ("game_assets", prepared.game_assets.display().to_string()),
        ("assets_index_name", v.assets_id().to_owned()),
        (
            "natives_directory",
            prepared.natives_dir.display().to_string(),
        ),
        (
            "library_directory",
            prepared.libraries_dir.display().to_string(),
        ),
        ("classpath_separator", sep.to_owned()),
        ("classpath", classpath),
        ("launcher_name", LAUNCHER_NAME.to_owned()),
        ("launcher_version", env!("CARGO_PKG_VERSION").to_owned()),
    ]);

    let (jvm, game) = match &v.arguments {
        Some(a) => (resolve_args(&a.jvm, env), resolve_args(&a.game, env)),
        None => {
            // Formato antiguo: JVM fija + cadena de argumentos del juego.
            let mut jvm = Vec::new();
            if env.os == OsName::Osx {
                jvm.push("-XstartOnFirstThread".to_owned());
            }
            jvm.extend([
                "-Djava.library.path=${natives_directory}".to_owned(),
                "-cp".to_owned(),
                "${classpath}".to_owned(),
            ]);
            let game = v
                .minecraft_arguments
                .as_deref()
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            (jvm, game)
        }
    };

    let mut args = vec![
        format!("-Xms{}M", settings.min_memory_mb),
        format!("-Xmx{}M", settings.max_memory_mb),
    ];
    args.extend(settings.extra_jvm_args.iter().cloned());
    args.extend(jvm.iter().map(|a| substitute(a, &vars)));
    args.push(v.main_class.clone());
    args.extend(game.iter().map(|a| substitute(a, &vars)));

    LaunchCommand {
        java: prepared.java.clone(),
        args,
        game_dir: game_dir.to_path_buf(),
    }
}

/// Reemplaza cada `${clave}` por su valor. Las claves desconocidas se dejan tal cual.
fn substitute(arg: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        match rest[start..].find('}') {
            Some(end) => {
                let key = &rest[start + 2..start + end];
                match vars.get(key) {
                    Some(val) => out.push_str(val),
                    None => out.push_str(&rest[start..start + end + 1]),
                }
                rest = &rest[start + end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::meta::VersionInfo;
    use crate::os::Arch;

    fn prepared(json: &str) -> Prepared {
        Prepared {
            version: serde_json::from_str::<VersionInfo>(json).unwrap(),
            java: PathBuf::from("/java/bin/java"),
            client_jar: PathBuf::from("/v/1.jar"),
            classpath: vec![PathBuf::from("/l/a.jar"), PathBuf::from("/v/1.jar")],
            natives_dir: PathBuf::from("/n"),
            libraries_dir: PathBuf::from("/l"),
            assets_root: PathBuf::from("/a"),
            game_assets: PathBuf::from("/a"),
        }
    }

    fn linux() -> Env {
        Env {
            os: OsName::Linux,
            arch: Arch::X86_64,
            features: HashMap::new(),
        }
    }

    #[test]
    fn substitutes_vars() {
        let vars = HashMap::from([("a", "1".to_owned())]);
        assert_eq!(substitute("x=${a},y=${b}", &vars), "x=1,y=${b}");
        assert_eq!(substitute("${a", &vars), "${a");
    }

    #[test]
    fn modern_command() {
        let p = prepared(
            r#"{"id":"1.21.1","type":"release","mainClass":"net.minecraft.client.main.Main",
            "assetIndex":{"id":"17","sha1":"a","size":1,"url":"u"},
            "arguments":{"game":["--username","${auth_player_name}","--assetIndex","${assets_index_name}",
                {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],
              "jvm":["-Djava.library.path=${natives_directory}","-cp","${classpath}"]}}"#,
        );
        let acc = Account::offline("Steve").unwrap();
        let cmd = build(
            &p,
            &acc,
            &InstanceSettings::default(),
            Path::new("/g"),
            &linux(),
        );
        assert_eq!(
            cmd.args,
            [
                "-Xms512M",
                "-Xmx4096M",
                "-Djava.library.path=/n",
                "-cp",
                "/l/a.jar:/v/1.jar",
                "net.minecraft.client.main.Main",
                "--username",
                "Steve",
                "--assetIndex",
                "17",
            ]
        );
    }

    #[test]
    fn legacy_command() {
        let p = prepared(
            r#"{"id":"1.8.9","mainClass":"net.minecraft.client.main.Main",
            "minecraftArguments":"--username ${auth_player_name} --accessToken ${auth_access_token} --userType ${user_type}"}"#,
        );
        let acc = Account::offline("Alex").unwrap();
        let cmd = build(
            &p,
            &acc,
            &InstanceSettings::default(),
            Path::new("/g"),
            &linux(),
        );
        assert!(cmd.args.ends_with(&[
            "--username".into(),
            "Alex".into(),
            "--accessToken".into(),
            "0".into(),
            "--userType".into(),
            "legacy".into(),
        ]));
        assert!(cmd.args.contains(&"-cp".to_owned()));
    }
}
