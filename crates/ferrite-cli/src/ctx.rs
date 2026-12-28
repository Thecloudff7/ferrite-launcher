//! Lo que comparten las órdenes directas y la interfaz interactiva: rutas, red y operaciones
//! sobre el núcleo.

use std::path::{Path, PathBuf};

use launcher_core::auth::{Account, AccountStore, DEFAULT_MS_CLIENT_ID, MicrosoftAuth};
use launcher_core::content::{self, ContentKind, RemoteInfo};
use launcher_core::curseforge::{self, BlockedFile, CurseForge};
use launcher_core::install::{Installer, Progress};
use launcher_core::instance::{Instance, InstanceManager, PackSource};
use launcher_core::loader::{self, LoaderKind, LoaderSpec};
use launcher_core::modrinth::{self, ProjectVersion};
use launcher_core::os::Env;
use launcher_core::paths::LauncherPaths;
use launcher_core::stats::StatsStore;
use launcher_core::{launch, prism};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::oneshot;

/// Los errores se enseñan tal cual al usuario.
pub type Res<T> = Result<T, String>;

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Grupo de los modpacks instalados, el mismo que usa la app.
const PACK_GROUP: &str = "Modpacks";

pub struct Ctx {
    pub paths: LauncherPaths,
    pub http: reqwest::Client,
    pub instances: InstanceManager,
    curseforge: Option<CurseForge>,
    ms_client_id: String,
}

/// Lo que va pasando desde que se pide jugar hasta que se cierra el juego.
#[derive(Debug, Clone)]
pub enum PlayEvent {
    Progress(Progress),
    Started,
    Log(String),
}

/// Modpack recién instalado.
pub struct PackResult {
    pub instance: Instance,
    /// Mods que CurseForge solo deja bajar a mano.
    pub blocked: Vec<BlockedFile>,
}

/// Prioridad: variable al ejecutar > variable al compilar. Vacía cuenta como no definida.
fn setting(name: &str, built: Option<&str>) -> Option<String> {
    std::env::var(name)
        .ok()
        .or_else(|| built.map(str::to_owned))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

impl Ctx {
    pub fn new(data_dir: Option<PathBuf>) -> Res<Self> {
        let paths = match data_dir {
            // Absoluta: el juego arranca con otra carpeta de trabajo
            Some(dir) => LauncherPaths::new(std::path::absolute(dir).map_err(err)?),
            None => LauncherPaths::from_system().map_err(err)?,
        };
        let http = reqwest::Client::builder()
            .user_agent(concat!("ferrite-launcher/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(err)?;
        let cf_key = setting("CURSEFORGE_API_KEY", option_env!("CURSEFORGE_API_KEY"));
        Ok(Self {
            curseforge: CurseForge::new(http.clone(), cf_key),
            instances: InstanceManager::new(paths.instances_dir()),
            ms_client_id: setting(
                "MC_LAUNCHER_MS_CLIENT_ID",
                option_env!("MC_LAUNCHER_MS_CLIENT_ID"),
            )
            .unwrap_or_else(|| DEFAULT_MS_CLIENT_ID.to_owned()),
            paths,
            http,
        })
    }

    // ---------- Cuentas ----------

    /// Se lee del disco cada vez: la app puede haber cambiado las cuentas.
    pub async fn accounts(&self) -> Res<AccountStore> {
        AccountStore::load(self.paths.accounts_file())
            .await
            .map_err(err)
    }

    pub fn microsoft(&self) -> Res<MicrosoftAuth> {
        MicrosoftAuth::new(self.http.clone(), self.ms_client_id.clone()).map_err(err)
    }

    pub async fn add_account(&self, account: Account) -> Res<()> {
        let mut store = self.accounts().await?;
        store.upsert(account);
        store.save().await.map_err(err)
    }

    /// Cuenta activa con el token renovado si hacía falta.
    async fn active_account(&self) -> Res<Account> {
        let account = self
            .accounts()
            .await?
            .active()
            .cloned()
            .ok_or("añade o elige una cuenta antes de jugar")?;
        if !account.is_microsoft() || !account.needs_refresh(crate::fmt::now()) {
            return Ok(account);
        }
        let refreshed =
            self.microsoft()?.refresh(&account).await.map_err(|e| {
                format!("no se pudo renovar la sesión, vuelve a iniciar sesión: {e}")
            })?;
        self.add_account(refreshed.clone()).await?;
        Ok(refreshed)
    }

    // ---------- Instancias ----------

    /// `loader_version` ausente = última estable.
    pub async fn create(
        &self,
        name: &str,
        mc: &str,
        loader: Option<LoaderKind>,
        loader_version: Option<String>,
        group: Option<String>,
    ) -> Res<Instance> {
        let loader = match loader {
            None => None,
            Some(kind) => Some(LoaderSpec {
                kind,
                version: match loader_version {
                    Some(v) => v,
                    None => loader::latest_stable(&self.http, kind, mc)
                        .await
                        .map_err(err)?,
                },
            }),
        };
        self.instances
            .create(name, mc, loader, group)
            .await
            .map_err(err)
    }

    /// Prepara y arranca el juego, y espera a que se cierre. Devuelve su código de salida.
    /// `kill` fuerza el cierre; si se suelta sin enviar nada, el juego sigue su curso.
    pub async fn play(
        &self,
        id: &str,
        on: &(dyn Fn(PlayEvent) + Send + Sync),
        kill: oneshot::Receiver<()>,
    ) -> Res<Option<i32>> {
        let mut kill = std::pin::pin!(async move {
            if kill.await.is_err() {
                std::future::pending::<()>().await;
            }
        });
        let start = async {
            let account = self.active_account().await?;
            let mut instance = self.instances.get(id).await.map_err(err)?;
            let env = Env::current();
            let progress = |p: Progress| {
                // Los assets son miles de archivos: no saturar la interfaz
                if p.total < 200 || p.done.is_multiple_of(50) || p.done == p.total {
                    on(PlayEvent::Progress(p));
                }
            };
            let prepared = Installer {
                http: &self.http,
                paths: &self.paths,
                env: &env,
            }
            .install_instance(&self.instances, &instance, &progress)
            .await
            .map_err(err)?;
            let game_dir = self.instances.game_dir(id);
            let cmd = launch::build(&prepared, &account, &instance.settings, &game_dir, &env);
            on(PlayEvent::Log(format!(
                "[launcher] {}",
                cmd.redacted(launch::access_token(&account))
            )));
            let child = cmd
                .spawn()
                .map_err(|e| format!("no se pudo arrancar Java: {e}"))?;
            instance.last_played = Some(crate::fmt::now());
            let _ = self.instances.save(&instance).await;
            Ok::<_, String>((child, instance))
        };
        let (mut child, instance) = tokio::select! {
            r = start => r?,
            () = &mut kill => return Err("cancelado antes de arrancar".into()),
        };
        on(PlayEvent::Started);
        let started = crate::fmt::now();
        let clock = std::time::Instant::now();

        let out = pipe(child.stdout.take(), on);
        let errs = pipe(child.stderr.take(), on);
        let wait = async {
            tokio::select! {
                status = child.wait() => status,
                () = &mut kill => {
                    let _ = child.kill().await;
                    child.wait().await
                }
            }
        };
        let (_, _, status) = tokio::join!(out, errs, wait);
        let mut stats = StatsStore::load(self.paths.stats_file()).await;
        let secs = clock.elapsed().as_secs();
        if let Err(e) = stats
            .record(instance.cloud_key(), &instance.name, started, secs)
            .await
        {
            on(PlayEvent::Log(format!(
                "[launcher] no se pudieron guardar las estadísticas: {e}"
            )));
        }
        Ok(status.ok().and_then(|s| s.code()))
    }

    // ---------- Modpacks ----------

    /// Instala la última versión estable de un modpack de Modrinth (id o `slug`), o la última
    /// que haya si aún no tiene ninguna estable.
    pub async fn install_modrinth(
        &self,
        project: &str,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Res<PackResult> {
        let versions = modrinth::versions(&self.http, project)
            .await
            .map_err(|e| format!("no se encontró «{project}» en Modrinth: {e}"))?;
        let usable: Vec<_> = versions
            .iter()
            .filter(|v| v.supported() && v.mrpack().is_some())
            .collect();
        let version = usable
            .iter()
            .find(|v| v.version_type == "release")
            .or(usable.first())
            .ok_or("ese modpack no tiene ninguna versión que se pueda instalar")?;
        self.install_modrinth_version(version, progress).await
    }

    async fn install_modrinth_version(
        &self,
        version: &ProjectVersion,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Res<PackResult> {
        let bytes = modrinth::download_mrpack(&self.http, version)
            .await
            .map_err(err)?;
        let group = Some(PACK_GROUP.to_owned());
        let mut instance = modrinth::import(&self.http, &self.instances, &bytes, group, progress)
            .await
            .map_err(err)?;
        if !version.project_id.is_empty() {
            instance.source = Some(PackSource::Modrinth {
                project_id: version.project_id.clone(),
                version_id: version.id.clone(),
            });
            self.instances.save(&instance).await.map_err(err)?;
            self.modrinth_icon(&instance.id, &version.project_id).await;
        }
        Ok(PackResult {
            instance,
            blocked: vec![],
        })
    }

    /// Importa un `.mrpack`, un `.zip` de CurseForge o Prism, o la carpeta de una instancia
    /// de Prism/MultiMC (que se copia, sin tocar la original).
    pub async fn import_path(
        &self,
        path: &Path,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Res<PackResult> {
        let done = |instance| PackResult {
            instance,
            blocked: vec![],
        };
        let group = Some(PACK_GROUP.to_owned());
        if path.is_dir() {
            if !prism::is_instance_dir(path) {
                return Err(format!(
                    "{} no es una instancia de Prism ni de MultiMC",
                    path.display()
                ));
            }
            // Conserva el grupo que tuviera en Prism
            let listed = path.to_owned();
            let group = tokio::task::spawn_blocking(move || prism::list_instances(&listed))
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(|l| l.into_iter().next()?.group);
            return prism::import_dir(
                &self.http,
                &self.instances,
                &self.paths,
                path,
                group,
                progress,
            )
            .await
            .map(done)
            .map_err(err);
        }
        let open = || {
            std::fs::File::open(path)
                .map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))
        };
        // Los zips de Prism pueden pesar cientos de MB: se leen sin cargarlos enteros
        if prism::is_prism_pack(open()?) {
            return prism::import(
                &self.http,
                &self.instances,
                &self.paths,
                open()?,
                group,
                progress,
            )
            .await
            .map(done)
            .map_err(err);
        }
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| format!("no se pudo leer {}: {e}", path.display()))?;
        if curseforge::is_curseforge_pack(&bytes) {
            let report = self
                .curseforge
                .as_ref()
                .ok_or("esta compilación de Ferrite no lleva la clave de CurseForge")?
                .import(&self.instances, &bytes, group, progress)
                .await
                .map_err(err)?;
            return Ok(PackResult {
                instance: report.instance,
                blocked: report.blocked,
            });
        }
        let instance = modrinth::import(&self.http, &self.instances, &bytes, group, progress)
            .await
            .map_err(err)?;
        let sha1 = launcher_core::download::sha1_hex(&bytes);
        if let Some(project) = modrinth::project_of_file(&self.http, &sha1).await {
            self.modrinth_icon(&instance.id, &project).await;
        }
        Ok(done(instance))
    }

    async fn modrinth_icon(&self, id: &str, project: &str) {
        if let Some(icon) = modrinth::project_icon(&self.http, project).await {
            let _ = self.instances.set_icon(id, &icon).await;
        }
    }

    // ---------- Contenido ----------

    pub async fn check_updates(&self, inst: &Instance, kind: ContentKind) -> Res<Vec<RemoteInfo>> {
        let dir = self.instances.game_dir(&inst.id);
        let hashes = tokio::task::spawn_blocking(move || content::hashes(&dir, kind))
            .await
            .map_err(err)?
            .map_err(err)?;
        let loaders = content::modrinth_loaders(kind, loader_kind(inst));
        content::check_updates(&self.http, &hashes, &inst.version, &loaders)
            .await
            .map_err(err)
    }

    /// Instala las versiones nuevas. Devuelve cuántas y los errores por archivo.
    pub async fn apply_updates(
        &self,
        id: &str,
        kind: ContentKind,
        updates: &[RemoteInfo],
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> (usize, Vec<String>) {
        let dir = self.instances.game_dir(id);
        let (mut ok, mut failed) = (0, vec![]);
        let pending: Vec<_> = updates.iter().filter(|u| u.update.is_some()).collect();
        for (i, info) in pending.iter().enumerate() {
            progress(i as u64, pending.len() as u64);
            let Some(up) = &info.update else { continue };
            match content::apply_update(&self.http, &dir, kind, &info.file_name, &up.file).await {
                Ok(_) => ok += 1,
                Err(e) => failed.push(format!("{}: {e}", info.file_name)),
            }
        }
        (ok, failed)
    }
}

async fn pipe(reader: Option<impl AsyncRead + Unpin>, on: &(dyn Fn(PlayEvent) + Send + Sync)) {
    let Some(reader) = reader else { return };
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    // Por bytes y no con `lines()`: una línea que no sea UTF-8 no debe cortar la lectura
    while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
        on(PlayEvent::Log(line));
        buf.clear();
    }
}

/// Loader de la instancia, también en las importadas con perfil propio.
pub fn loader_kind(inst: &Instance) -> Option<LoaderKind> {
    if let Some(l) = &inst.loader {
        return Some(l.kind);
    }
    let name = inst.custom.as_ref()?.loader.as_deref()?.to_lowercase();
    LOADERS.into_iter().find(|k| k.name() == name)
}

pub const LOADERS: [LoaderKind; 4] = [
    LoaderKind::Fabric,
    LoaderKind::Quilt,
    LoaderKind::Forge,
    LoaderKind::NeoForge,
];

pub fn loader_label(kind: Option<LoaderKind>) -> &'static str {
    match kind {
        None => "Vanilla",
        Some(LoaderKind::Fabric) => "Fabric",
        Some(LoaderKind::Quilt) => "Quilt",
        Some(LoaderKind::Forge) => "Forge",
        Some(LoaderKind::NeoForge) => "NeoForge",
    }
}

/// Busca una instancia por id o por nombre, entero o en parte.
pub fn find_instance<'a>(all: &'a [Instance], text: &str) -> Res<&'a Instance> {
    let q = text.trim().to_lowercase();
    if let Some(i) = all.iter().find(|i| i.id == q) {
        return Ok(i);
    }
    let tests: [&dyn Fn(&str) -> bool; 3] = [
        &|n: &str| n == q,
        &|n: &str| n.starts_with(&q),
        &|n: &str| n.contains(&q),
    ];
    for test in tests {
        let found: Vec<_> = all
            .iter()
            .filter(|i| test(&i.name.to_lowercase()) || test(&i.id))
            .collect();
        match found[..] {
            [] => {}
            [one] => return Ok(one),
            _ => {
                let names: Vec<_> = found
                    .iter()
                    .map(|i| format!("  {}  ({})", i.id, i.name))
                    .collect();
                return Err(format!(
                    "«{text}» encaja con varias instancias, usa el id:\n{}",
                    names.join("\n")
                ));
            }
        }
    }
    Err(format!("no hay ninguna instancia que se llame «{text}»"))
}

/// Abre una carpeta con el explorador de archivos del sistema.
pub fn open_folder(dir: &Path) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(err)?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let null = std::process::Stdio::null;
    let mut child = std::process::Command::new(program)
        .arg(dir)
        .stdin(null())
        .stdout(null())
        .stderr(null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir {}: {e}", dir.display()))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// `~/algo` -> carpeta personal. La consola lo hace sola, pero en la interfaz se escribe a mano.
pub fn expand_home(text: &str) -> PathBuf {
    let text = text.trim().trim_matches(['"', '\'']);
    match text.strip_prefix("~/").zip(std::env::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => PathBuf::from(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(id: &str, name: &str) -> Instance {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "version": "1.21.1", "created_at": 0
        }))
        .unwrap()
    }

    #[test]
    fn finds_instances_by_part_of_the_name() {
        let all = [
            inst("gtnh", "GT New Horizons"),
            inst("gtnh-copia", "GT New Horizons (copia)"),
            inst("atm10", "All the Mods 10"),
        ];
        let id = |q: &str| find_instance(&all, q).map(|i| i.id.as_str());
        assert_eq!(id("mods 10"), Ok("atm10"));
        // El nombre exacto gana aunque también sea el principio de otro
        assert_eq!(id("gt new horizons"), Ok("gtnh"));
        assert_eq!(id("GTNH"), Ok("gtnh"));
        assert!(id("horizons").unwrap_err().contains("gtnh-copia"));
        assert!(id("nada").is_err());
    }

    #[test]
    fn custom_profiles_have_loader() {
        let mut i = inst("a", "A");
        assert_eq!(loader_kind(&i), None);
        i.custom = Some(launcher_core::instance::CustomProfile {
            loader: Some("NeoForge".into()),
            loader_version: None,
        });
        assert_eq!(loader_kind(&i), Some(LoaderKind::NeoForge));
    }
}
