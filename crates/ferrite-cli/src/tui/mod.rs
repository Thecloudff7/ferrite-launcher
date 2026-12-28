//! Interfaz interactiva. Un solo bucle recibe teclas y resultados de tareas por un canal,
//! cambia el estado (`App`) y vuelve a dibujar (`ui`).

mod keys;
mod logo;
mod theme;
mod ui;

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::RgbImage;
use launcher_core::auth::{AccountStore, DeviceCode};
use launcher_core::content::{self, ContentItem, ContentKind, RemoteInfo};
use launcher_core::install::Progress;
use launcher_core::instance::{Instance, InstancePatch, InstanceSettings};
use launcher_core::java::JavaConfig;
use launcher_core::meta::{VersionManifest, VersionSummary, VersionType};
use launcher_core::modrinth::{self, SearchHit};
use launcher_core::prism::{self, PrismInstance};
use launcher_core::stats::StatsStore;
use ratatui::crossterm::{self, event::Event};
use ratatui::layout::Rect;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use crate::ctx::{Ctx, LOADERS, PackResult, PlayEvent, Res, err};
use theme::{THEMES, Theme};

const MAX_LOG: usize = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Instances,
    Log,
    Stats,
    Settings,
    Mods,
    New,
}

/// Lo elegido en el árbol: un grupo o una instancia.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sel {
    Group(Option<String>),
    Inst(String),
}

pub enum Row {
    Group {
        name: Option<String>,
        count: usize,
    },
    /// Posición en `App::instances`.
    Inst(usize),
}

/// Una partida: en preparación, en marcha o ya terminada (se conserva su registro).
pub struct Run {
    pub log: VecDeque<String>,
    pub progress: Option<Progress>,
    pub started: Option<Instant>,
    pub active: bool,
    kill: Option<oneshot::Sender<()>>,
}

pub enum Confirm {
    Delete(String),
    RemoveMod(String),
    Quit,
}

pub struct EditForm {
    pub id: String,
    pub name: String,
    pub group: String,
    pub settings: InstanceSettings,
    pub field: usize,
}

pub enum Popup {
    Help,
    Confirm(String, Confirm),
    Edit(EditForm),
    Accounts(usize),
    Offline(String),
    /// Sin código mientras Microsoft responde.
    Login(Option<DeviceCode>),
}

/// Línea de abajo cuando se escribe en ella.
#[derive(PartialEq, Eq)]
pub enum Prompt {
    None,
    Filter,
    Command(String),
}

pub struct ModsState {
    pub id: String,
    pub name: String,
    pub kind: ContentKind,
    pub items: Vec<ContentItem>,
    pub loading: bool,
    pub sel: usize,
    /// Por archivo; `None` hasta que se buscan.
    pub updates: Option<HashMap<String, RemoteInfo>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NewTab {
    Custom,
    Modrinth,
    Import,
}

pub struct NewState {
    pub tab: NewTab,
    pub name: String,
    /// 0 = vanilla; el resto, `LOADERS`.
    pub loader: usize,
    pub snapshots: bool,
    pub query: String,
    /// Búsqueda a la que corresponden los resultados; `None` = la primera está en camino.
    pub searched: Option<String>,
    pub hits: Vec<SearchHit>,
    pub path: String,
    pub prism: Vec<PrismInstance>,
    pub sel: usize,
}

impl NewState {
    pub fn versions<'a>(&self, m: Option<&'a VersionManifest>) -> Vec<&'a VersionSummary> {
        m.map(|m| {
            m.versions
                .iter()
                .filter(|v| {
                    v.kind == VersionType::Release
                        || self.snapshots && v.kind == VersionType::Snapshot
                })
                .collect()
        })
        .unwrap_or_default()
    }
}

/// Tarea larga con barra en la línea de estado.
pub struct Job {
    pub label: String,
    pub done: u64,
    pub total: u64,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    since: Instant,
}

/// Zonas que responden al ratón, apuntadas al dibujar.
#[derive(Clone, Copy)]
pub enum Hit {
    Screen(Screen),
    Row(usize),
}

pub enum Msg {
    Term(Event),
    Loaded(Box<Loaded>),
    Play(String, PlayEvent),
    PlayDone(String, Res<Option<i32>>),
    Versions(Res<VersionManifest>),
    Search(String, Res<Vec<SearchHit>>),
    Prism(Vec<PrismInstance>),
    JobProgress(u64, u64),
    JobDone(Res<Box<PackResult>>),
    Mods(String, ContentKind, Res<Vec<ContentItem>>),
    Updates(String, ContentKind, Res<Vec<RemoteInfo>>),
    Updated(String, ContentKind, usize, Vec<String>),
    LoginCode(Res<DeviceCode>),
    LoginDone(Res<String>),
    Done(Res<String>),
}

pub struct Loaded {
    instances: Res<Vec<Instance>>,
    stats: StatsStore,
    accounts: Res<AccountStore>,
    defaults: InstanceSettings,
    java: JavaConfig,
}

pub struct App {
    pub ctx: Arc<Ctx>,
    tx: UnboundedSender<Msg>,
    pub theme: usize,
    pub screen: Screen,
    pub instances: Vec<Instance>,
    pub loaded: bool,
    pub stats: StatsStore,
    pub accounts: AccountStore,
    pub defaults: InstanceSettings,
    pub java: JavaConfig,
    pub collapsed: HashSet<Option<String>>,
    pub sel: Option<Sel>,
    pub filter: String,
    pub prompt: Prompt,
    pub popup: Option<Popup>,
    pub mods: Option<ModsState>,
    pub new: Option<NewState>,
    pub manifest: Option<VersionManifest>,
    pub runs: HashMap<String, Run>,
    /// Final del registro de la última partida, leído del disco.
    pub old_log: Option<(String, Vec<String>)>,
    /// Líneas desde el final; 0 = sigue el registro.
    pub log_scroll: usize,
    pub setting: usize,
    pub job: Option<Job>,
    pub toast: Option<Toast>,
    login: Option<tokio::task::JoinHandle<()>>,
    pub hits: Vec<(Rect, Hit)>,
    logos: HashMap<(String, u32), RgbImage>,
    quit: bool,
}

fn theme_file(ctx: &Ctx) -> PathBuf {
    ctx.paths.root().join("terminal.json")
}

impl App {
    async fn new(ctx: Ctx, tx: UnboundedSender<Msg>) -> Self {
        let theme = std::fs::read(theme_file(&ctx))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| THEMES.iter().position(|t| v["theme"] == t.id))
            .unwrap_or(0);
        Self {
            stats: StatsStore::load(ctx.paths.stats_file()).await,
            ctx: Arc::new(ctx),
            tx,
            theme,
            screen: Screen::Instances,
            instances: vec![],
            loaded: false,
            accounts: AccountStore::default(),
            defaults: InstanceSettings::default(),
            java: JavaConfig::default(),
            collapsed: HashSet::new(),
            sel: None,
            filter: String::new(),
            prompt: Prompt::None,
            popup: None,
            mods: None,
            new: None,
            manifest: None,
            runs: HashMap::new(),
            old_log: None,
            log_scroll: 0,
            setting: 0,
            job: None,
            toast: None,
            login: None,
            hits: vec![],
            logos: HashMap::new(),
            quit: false,
        }
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme]
    }

    // ---------- Árbol de instancias ----------

    /// Filas visibles: grupos por orden alfabético y «Sin grupo» al final. Con un filtro
    /// puesto se ven todas las que encajan, aunque su grupo esté plegado.
    pub fn rows(&self) -> Vec<Row> {
        let q = self.filter.to_lowercase();
        let mut found: Vec<usize> = (0..self.instances.len())
            .filter(|&i| {
                let inst = &self.instances[i];
                inst.name.to_lowercase().contains(&q) || inst.version.starts_with(&q)
            })
            .collect();
        let key = |i: usize| {
            let g = &self.instances[i].group;
            (g.is_none(), g.as_ref().map(|g| g.to_lowercase()), g)
        };
        found.sort_by(|&a, &b| key(a).cmp(&key(b)));
        let mut rows = vec![];
        for group in found.chunk_by(|&a, &b| self.instances[a].group == self.instances[b].group) {
            let name = self.instances[group[0]].group.clone();
            let open = !q.is_empty() || !self.collapsed.contains(&name);
            rows.push(Row::Group {
                name,
                count: group.len(),
            });
            if open {
                rows.extend(group.iter().map(|&i| Row::Inst(i)));
            }
        }
        rows
    }

    fn sel_of(&self, row: &Row) -> Sel {
        match row {
            Row::Group { name, .. } => Sel::Group(name.clone()),
            Row::Inst(i) => Sel::Inst(self.instances[*i].id.clone()),
        }
    }

    pub fn sel_index(&self, rows: &[Row]) -> Option<usize> {
        let sel = self.sel.as_ref()?;
        rows.iter().position(|r| self.sel_of(r) == *sel)
    }

    fn select_row(&mut self, i: usize) {
        let rows = self.rows();
        self.sel = rows.get(i).map(|r| self.sel_of(r));
        self.log_scroll = 0;
        self.read_old_log();
    }

    /// Si lo elegido ya no se ve (borrado, filtrado), pasa a la primera instancia.
    fn fix_selection(&mut self) {
        let rows = self.rows();
        if self.sel_index(&rows).is_none() {
            let first = rows.iter().position(|r| matches!(r, Row::Inst(_)));
            self.select_row(first.unwrap_or(0));
        }
    }

    pub fn selected(&self) -> Option<&Instance> {
        match self.sel.as_ref()? {
            Sel::Inst(id) => self.instances.iter().find(|i| i.id == *id),
            Sel::Group(_) => None,
        }
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.runs.get(id).is_some_and(|r| r.active)
    }

    /// Registro de la instancia elegida: el de esta sesión o el que dejó el juego.
    pub fn log_len(&self) -> usize {
        match self.selected() {
            Some(i) => match (self.runs.get(&i.id), &self.old_log) {
                (Some(r), _) => r.log.len(),
                (None, Some((id, lines))) if *id == i.id => lines.len(),
                _ => 0,
            },
            None => 0,
        }
    }

    pub fn log_line(&self, n: usize) -> &str {
        let line = self.selected().and_then(|i| match self.runs.get(&i.id) {
            Some(r) => r.log.get(n),
            None => self.old_log.as_ref()?.1.get(n),
        });
        line.map_or("", String::as_str)
    }

    fn read_old_log(&mut self) {
        const TAIL: u64 = 64 * 1024;
        let Some(id) = self.selected().map(|i| i.id.clone()) else {
            return;
        };
        if self.runs.contains_key(&id) || self.old_log.as_ref().is_some_and(|(o, _)| *o == id) {
            return;
        }
        let read = || -> std::io::Result<Vec<String>> {
            use std::io::{Read, Seek, SeekFrom};
            let path = self.ctx.instances.game_dir(&id).join("logs/latest.log");
            let mut f = std::fs::File::open(path)?;
            let from = f.metadata()?.len().saturating_sub(TAIL);
            f.seek(SeekFrom::Start(from))?;
            let mut bytes = vec![];
            f.take(TAIL).read_to_end(&mut bytes)?;
            let text = String::from_utf8_lossy(&bytes);
            // Si se empieza a la mitad, la primera línea sale cortada
            Ok(text
                .lines()
                .skip(usize::from(from > 0))
                .map(clean)
                .collect())
        };
        let lines = read().unwrap_or_default();
        self.old_log = Some((id, lines));
    }

    /// Icono de la instancia a `px` píxeles de lado, o un bloque si no tiene.
    pub fn logo(&mut self, id: &str, px: u32) -> &RgbImage {
        let bg = self.theme().bg;
        let path = self.ctx.instances.icon_path(id);
        self.logos.entry((id.to_owned(), px)).or_insert_with(|| {
            std::fs::read(path)
                .ok()
                .and_then(|b| logo::decode(&b, px, bg))
                .unwrap_or_else(|| logo::block(id, px))
        })
    }

    // ---------- Tareas ----------

    fn spawn(
        &self,
        task: impl Future<Output = Msg> + Send + 'static,
    ) -> tokio::task::JoinHandle<()> {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(task.await);
        })
    }

    /// Cambio en disco: al terminar enseña el resultado y recarga.
    fn act(&self, task: impl Future<Output = Res<String>> + Send + 'static) {
        self.spawn(async move { Msg::Done(task.await) });
    }

    fn toast(&mut self, r: Res<impl Into<String>>) {
        let (text, error) = match r {
            Ok(t) => (t.into(), false),
            Err(e) => (e, true),
        };
        self.toast = (!text.is_empty()).then(|| Toast {
            text,
            error,
            since: Instant::now(),
        });
    }

    fn reload(&self) {
        let ctx = self.ctx.clone();
        self.spawn(async move {
            Msg::Loaded(Box::new(Loaded {
                instances: ctx.instances.list().await.map_err(err),
                stats: StatsStore::load(ctx.paths.stats_file()).await,
                accounts: ctx.accounts().await,
                defaults: ctx.instances.defaults().await,
                java: JavaConfig::load(&ctx.paths.java_config_file()).await,
            }))
        });
    }

    fn play(&mut self, id: &str) {
        if self.is_active(id) {
            self.toast(Err::<String, _>("esta instancia ya está en marcha".into()));
            return;
        }
        if self.accounts.active().is_none() {
            self.toast(Err::<String, _>(
                "añade una cuenta antes de jugar: M para Microsoft, o sin conexión".into(),
            ));
            self.popup = Some(Popup::Accounts(0));
            return;
        }
        let (kill, kill_rx) = oneshot::channel();
        self.runs.insert(
            id.to_owned(),
            Run {
                log: VecDeque::new(),
                progress: None,
                started: None,
                active: true,
                kill: Some(kill),
            },
        );
        self.log_scroll = 0;
        let (ctx, tx, id) = (self.ctx.clone(), self.tx.clone(), id.to_owned());
        self.spawn(async move {
            let on = |e| {
                let _ = tx.send(Msg::Play(id.clone(), e));
            };
            let r = ctx.play(&id, &on, kill_rx).await;
            Msg::PlayDone(id.clone(), r)
        });
    }

    fn stop(&mut self, id: &str) {
        let kill = self.runs.get_mut(id).and_then(|r| r.kill.take());
        match kill {
            Some(k) => {
                let _ = k.send(());
                self.toast(Ok("Cerrando el juego…"));
            }
            None => self.toast(Err::<String, _>("el juego no está en marcha".into())),
        }
    }

    fn set_theme(&mut self, i: usize) {
        self.theme = i % THEMES.len();
        self.logos.clear();
        let json = serde_json::json!({ "theme": self.theme().id }).to_string();
        let path = theme_file(&self.ctx);
        self.act(async move {
            launcher_core::download::write_atomic(&path, json.as_bytes())
                .await
                .map_err(err)?;
            Ok(String::new())
        });
    }

    fn open_mods(&mut self, kind: ContentKind) {
        let Some(inst) = self.selected() else { return };
        self.mods = Some(ModsState {
            id: inst.id.clone(),
            name: inst.name.clone(),
            kind,
            items: vec![],
            loading: true,
            sel: 0,
            updates: None,
        });
        self.screen = Screen::Mods;
        self.load_mods();
    }

    fn load_mods(&self) {
        let Some(m) = &self.mods else { return };
        let (id, kind) = (m.id.clone(), m.kind);
        let dir = self.ctx.instances.game_dir(&id);
        self.spawn(async move {
            let r = tokio::task::spawn_blocking(move || content::list(&dir, kind)).await;
            Msg::Mods(id, kind, r.map_err(err).and_then(|r| r.map_err(err)))
        });
    }

    /// Cambia archivos de la lista abierta. Con el juego en marcha no se tocan los mods:
    /// en Windows sus archivos están bloqueados.
    fn change_mods(
        &mut self,
        f: impl FnOnce(&std::path::Path, ContentKind) -> launcher_core::Result<()>,
    ) {
        let Some(m) = &self.mods else { return };
        if m.kind == ContentKind::Mods && self.is_active(&m.id) {
            self.toast(Err::<String, _>(
                "cierra el juego antes de cambiar los mods".into(),
            ));
            return;
        }
        if let Err(e) = f(&self.ctx.instances.game_dir(&m.id), m.kind) {
            self.toast(Err::<String, _>(err(e)));
        }
        self.load_mods();
    }

    fn check_updates(&mut self) {
        let Some(m) = &self.mods else { return };
        let Some(inst) = self.instances.iter().find(|i| i.id == m.id).cloned() else {
            return;
        };
        let (ctx, kind) = (self.ctx.clone(), m.kind);
        self.toast(Ok("Buscando versiones nuevas…"));
        self.spawn(async move {
            let r = ctx.check_updates(&inst, kind).await;
            Msg::Updates(inst.id, kind, r)
        });
    }

    fn apply_updates(&mut self) {
        let Some(m) = &self.mods else { return };
        let updates: Vec<RemoteInfo> = m.updates.iter().flat_map(|u| u.values().cloned()).collect();
        if updates.is_empty() {
            self.toast(Err::<String, _>(
                "no hay actualizaciones; búscalas con u".into(),
            ));
            return;
        }
        if m.kind == ContentKind::Mods && self.is_active(&m.id) {
            self.toast(Err::<String, _>(
                "cierra el juego antes de cambiar los mods".into(),
            ));
            return;
        }
        let (ctx, tx, id, kind) = (self.ctx.clone(), self.tx.clone(), m.id.clone(), m.kind);
        if !self.start_job(format!("Actualizando {}", self.mods_name())) {
            return;
        }
        self.spawn(async move {
            let on = |d, t| {
                let _ = tx.send(Msg::JobProgress(d, t));
            };
            let (ok, failed) = ctx.apply_updates(&id, kind, &updates, &on).await;
            Msg::Updated(id, kind, ok, failed)
        });
    }

    fn mods_name(&self) -> &str {
        self.mods.as_ref().map_or("", |m| &m.name)
    }

    fn start_job(&mut self, label: String) -> bool {
        if self.job.is_some() {
            self.toast(Err::<String, _>(
                "espera a que termine lo que está en marcha".into(),
            ));
            return false;
        }
        self.job = Some(Job {
            label,
            done: 0,
            total: 0,
        });
        true
    }

    fn open_new(&mut self) {
        self.screen = Screen::New;
        if self.new.is_none() {
            self.new = Some(NewState {
                tab: NewTab::Custom,
                name: String::new(),
                loader: 0,
                snapshots: false,
                query: String::new(),
                searched: None,
                hits: vec![],
                path: String::new(),
                prism: vec![],
                sel: 0,
            });
            self.search();
            self.spawn(async {
                let found = tokio::task::spawn_blocking(|| {
                    prism::detect()
                        .iter()
                        .filter_map(|p| prism::list_instances(&p.instances_dir).ok())
                        .flatten()
                        .collect()
                });
                Msg::Prism(found.await.unwrap_or_default())
            });
        }
        if self.manifest.is_none() {
            let ctx = self.ctx.clone();
            self.spawn(async move {
                Msg::Versions(VersionManifest::fetch(&ctx.http).await.map_err(err))
            });
        }
    }

    fn search(&self) {
        let Some(n) = &self.new else { return };
        let (ctx, q) = (self.ctx.clone(), n.query.trim().to_owned());
        self.spawn(async move {
            let r = modrinth::search(&ctx.http, &q, 0).await.map_err(err);
            Msg::Search(q, r)
        });
    }

    /// Intro en «Nueva instancia».
    fn submit_new(&mut self) {
        let Some(n) = &self.new else { return };
        let ctx = self.ctx.clone();
        match n.tab {
            NewTab::Custom => {
                let Some(v) = n
                    .versions(self.manifest.as_ref())
                    .get(n.sel)
                    .map(|v| v.id.clone())
                else {
                    return;
                };
                let loader = n.loader.checked_sub(1).map(|i| LOADERS[i]);
                let name = match n.name.trim() {
                    "" => format!("{} {v}", crate::ctx::loader_label(loader)),
                    name => name.to_owned(),
                };
                if self.start_job(format!("Creando {name}")) {
                    self.spawn(async move {
                        let r = ctx.create(&name, &v, loader, None, None).await;
                        Msg::JobDone(r.map(|instance| {
                            Box::new(PackResult {
                                instance,
                                blocked: vec![],
                            })
                        }))
                    });
                }
            }
            NewTab::Modrinth => {
                if n.searched.as_deref() != Some(n.query.trim()) {
                    self.search();
                    return;
                }
                let Some(hit) = n.hits.get(n.sel) else { return };
                let (id, label) = (hit.project_id.clone(), format!("Instalando {}", hit.title));
                if self.start_job(label) {
                    let tx = self.tx.clone();
                    self.spawn(async move {
                        let on = |d, t| {
                            let _ = tx.send(Msg::JobProgress(d, t));
                        };
                        Msg::JobDone(ctx.install_modrinth(&id, &on).await.map(Box::new))
                    });
                }
            }
            NewTab::Import => {
                let path = if n.path.trim().is_empty() {
                    match n.prism.get(n.sel) {
                        Some(p) => p.path.clone(),
                        None => return,
                    }
                } else {
                    crate::ctx::expand_home(&n.path)
                };
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if self.start_job(format!("Importando {name}")) {
                    let tx = self.tx.clone();
                    self.spawn(async move {
                        let on = |d, t| {
                            let _ = tx.send(Msg::JobProgress(d, t));
                        };
                        Msg::JobDone(ctx.import_path(&path, &on).await.map(Box::new))
                    });
                }
            }
        }
    }

    fn save_edit(&mut self, f: EditForm) {
        let ctx = self.ctx.clone();
        self.act(async move {
            let patch = InstancePatch {
                name: Some(f.name),
                group: Some(Some(f.group)),
                settings: Some(f.settings),
                ..Default::default()
            };
            let i = ctx.instances.update(&f.id, patch).await.map_err(err)?;
            Ok(format!("«{}» guardada", i.name))
        });
    }

    fn start_login(&mut self) {
        self.popup = Some(Popup::Login(None));
        let (ctx, tx) = (self.ctx.clone(), self.tx.clone());
        self.login = Some(self.spawn(async move {
            let login = async {
                let ms = ctx.microsoft()?;
                let code = ms.start_device_login().await.map_err(err)?;
                let _ = tx.send(Msg::LoginCode(Ok(code.clone())));
                let account = ms.finish_device_login(&code).await.map_err(err)?;
                let name = account.username.clone();
                ctx.add_account(account).await?;
                Ok(name)
            };
            Msg::LoginDone(login.await)
        }));
    }

    fn cancel_login(&mut self) {
        if let Some(task) = self.login.take() {
            task.abort();
        }
    }

    // ---------- Mensajes ----------

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Term(e) => self.on_event(e),
            Msg::Loaded(l) => {
                let l = *l;
                match l.instances {
                    Ok(list) => self.instances = list,
                    Err(e) => self.toast(Err::<String, _>(e)),
                }
                match l.accounts {
                    Ok(a) => self.accounts = a,
                    Err(e) => self.toast(Err::<String, _>(e)),
                }
                self.stats = l.stats;
                self.defaults = l.defaults;
                self.java = l.java;
                self.logos.clear();
                if !self.loaded {
                    // Al abrir, la última que se jugó: lo normal es seguir con ella
                    self.loaded = true;
                    self.sel = self
                        .instances
                        .iter()
                        .max_by_key(|i| i.last_played)
                        .filter(|i| i.last_played.is_some())
                        .map(|i| Sel::Inst(i.id.clone()));
                }
                self.fix_selection();
                self.read_old_log();
            }
            Msg::Play(id, e) => {
                if matches!(e, PlayEvent::Started) {
                    // Ha cambiado «Última vez»
                    self.reload();
                }
                let Some(run) = self.runs.get_mut(&id) else {
                    return;
                };
                match e {
                    PlayEvent::Progress(p) => run.progress = Some(p),
                    PlayEvent::Started => {
                        run.progress = None;
                        run.started = Some(Instant::now());
                    }
                    PlayEvent::Log(line) => {
                        if run.log.len() == MAX_LOG {
                            run.log.pop_front();
                        }
                        run.log.push_back(clean(&line));
                        // Subido a leer: que no se le mueva el texto
                        let viewing = self.log_scroll > 0;
                        if viewing && self.selected().is_some_and(|i| i.id == id) {
                            self.log_scroll = (self.log_scroll + 1).min(MAX_LOG);
                        }
                    }
                }
            }
            Msg::PlayDone(id, r) => {
                if let Some(run) = self.runs.get_mut(&id) {
                    run.active = false;
                    run.progress = None;
                    run.kill = None;
                    if let Err(e) = &r {
                        run.log.push_back(format!("[launcher] {e}"));
                    }
                }
                match r {
                    Ok(None | Some(0)) => {}
                    Ok(Some(c)) => self.toast(Err::<String, _>(format!(
                        "el juego terminó con el código {c}; mira el registro"
                    ))),
                    Err(e) => self.toast(Err::<String, _>(e)),
                }
                self.reload();
            }
            Msg::Versions(r) => match r {
                Ok(m) => self.manifest = Some(m),
                Err(e) => self.toast(Err::<String, _>(e)),
            },
            Msg::Search(q, r) => {
                let failed = r.as_ref().err().cloned();
                if let Some(n) = &mut self.new
                    && n.query.trim() == q
                {
                    n.hits = r.unwrap_or_default();
                    n.searched = Some(q);
                    if n.tab == NewTab::Modrinth {
                        n.sel = 0;
                    }
                }
                if let Some(e) = failed {
                    self.toast(Err::<String, _>(e));
                }
            }
            Msg::Prism(list) => {
                if let Some(n) = &mut self.new {
                    n.prism = list;
                }
            }
            Msg::JobProgress(done, total) => {
                if let Some(j) = &mut self.job {
                    (j.done, j.total) = (done, total);
                }
            }
            Msg::JobDone(r) => {
                self.job = None;
                match r {
                    Ok(p) => {
                        self.new = None;
                        if self.screen == Screen::New {
                            self.screen = Screen::Instances;
                        }
                        self.filter.clear();
                        self.collapsed.remove(&p.instance.group);
                        let name = p.instance.name.clone();
                        self.sel = Some(Sel::Inst(p.instance.id.clone()));
                        self.instances.push(p.instance);
                        if p.blocked.is_empty() {
                            self.toast(Ok(format!("«{name}» lista")));
                        } else {
                            // Se dejan en el registro para poder leerlos con calma
                            let id = self.selected().map(|i| i.id.clone()).unwrap_or_default();
                            let mut log = VecDeque::from([
                                "[launcher] CurseForge solo deja bajar estos mods desde su web. \
                                 Guárdalos en la carpeta mods de la instancia:"
                                    .to_owned(),
                            ]);
                            for b in &p.blocked {
                                log.push_back(format!("{}  {}", b.name, b.url));
                            }
                            self.runs.insert(
                                id,
                                Run {
                                    log,
                                    progress: None,
                                    started: None,
                                    active: false,
                                    kill: None,
                                },
                            );
                            self.toast(Err::<String, _>(format!(
                                "faltan {} mods que hay que bajar a mano; mira el registro",
                                p.blocked.len()
                            )));
                        }
                        self.reload();
                    }
                    Err(e) => self.toast(Err::<String, _>(e)),
                }
            }
            Msg::Mods(id, kind, r) => {
                let mut failed = None;
                if let Some(m) = &mut self.mods
                    && m.id == id
                    && m.kind == kind
                {
                    m.loading = false;
                    match r {
                        Ok(items) => m.items = items,
                        Err(e) => failed = Some(e),
                    }
                    m.sel = m.sel.min(m.items.len().saturating_sub(1));
                }
                if let Some(e) = failed {
                    self.toast(Err::<String, _>(e));
                }
            }
            Msg::Updates(id, kind, r) => {
                if let Some(m) = &mut self.mods
                    && m.id == id
                    && m.kind == kind
                {
                    match r {
                        Ok(list) => {
                            let found: HashMap<_, _> = list
                                .into_iter()
                                .filter(|u| u.update.is_some())
                                .map(|u| (u.file_name.clone(), u))
                                .collect();
                            let n = found.len();
                            m.updates = Some(found);
                            self.toast(Ok(match n {
                                0 => "Todo está al día".to_owned(),
                                1 => "1 actualización; U la instala".to_owned(),
                                n => format!("{n} actualizaciones; U las instala"),
                            }));
                        }
                        Err(e) => self.toast(Err::<String, _>(e)),
                    }
                }
            }
            Msg::Updated(id, kind, ok, failed) => {
                self.job = None;
                if let Some(m) = &mut self.mods
                    && m.id == id
                    && m.kind == kind
                {
                    m.updates = None;
                    self.load_mods();
                }
                self.toast(match failed.first() {
                    None => Ok(format!("{ok} actualizados")),
                    Some(e) => Err(format!(
                        "{ok} actualizados y {} con error: {e}",
                        failed.len()
                    )),
                });
            }
            Msg::LoginCode(r) => {
                if let (Ok(code), Some(Popup::Login(c))) = (r, &mut self.popup) {
                    *c = Some(code);
                }
            }
            Msg::LoginDone(r) => {
                self.login = None;
                if matches!(self.popup, Some(Popup::Login(_))) {
                    self.popup = None;
                }
                self.toast(r.map(|name| format!("Hola, {name}")));
                self.reload();
            }
            Msg::Done(r) => {
                // Los cambios sin nada que contar no borran el aviso que haya
                if r.as_ref().map_or(true, |t| !t.is_empty()) {
                    self.toast(r);
                }
                self.reload();
            }
        }
    }

    /// Hay algo moviéndose: conviene redibujar aunque no llegue nada.
    fn busy(&self) -> bool {
        self.job.is_some() || self.toast.is_some() || self.runs.values().any(|r| r.active)
    }
}

/// Quita colores ANSI y tabuladores: descolocarían la pantalla.
fn clean(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                if chars.next() == Some('[') {
                    chars.by_ref().find(|c| ('@'..='~').contains(c));
                }
            }
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn restore_input() {
    use crossterm::event::{DisableBracketedPaste, DisableFocusChange, DisableMouseCapture};
    let _ = crossterm::execute!(
        std::io::stdout(),
        DisableMouseCapture,
        DisableFocusChange,
        DisableBracketedPaste
    );
}

pub async fn run(ctx: Ctx) -> Res<()> {
    use crossterm::event::{EnableBracketedPaste, EnableFocusChange, EnableMouseCapture};
    let truecolor = theme::truecolor();
    let mut terminal = ratatui::try_init().map_err(err)?;
    // `try_init` ya deja la terminal bien si hay un pánico; falta lo que se activa aquí
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_input();
        hook(info);
    }));
    let _ = crossterm::execute!(
        std::io::stdout(),
        EnableMouseCapture,
        EnableFocusChange,
        EnableBracketedPaste
    );

    let (tx, mut rx) = unbounded_channel();
    let input = tx.clone();
    std::thread::spawn(move || {
        while let Ok(e) = crossterm::event::read() {
            if input.send(Msg::Term(e)).is_err() {
                break;
            }
        }
    });
    let mut app = App::new(ctx, tx).await;
    app.reload();

    let result = loop {
        let drawn = terminal.draw(|f| {
            ui::draw(&mut app, f);
            if !truecolor {
                theme::downgrade(f.buffer_mut());
            }
        });
        if let Err(e) = drawn {
            break Err(err(e));
        }
        let wait = Duration::from_millis(if app.busy() { 250 } else { 30_000 });
        if let Ok(Some(msg)) = tokio::time::timeout(wait, rx.recv()).await {
            app.handle(msg);
            // El juego escribe cientos de líneas seguidas: se dibujan de una vez
            while !app.quit
                && let Ok(msg) = rx.try_recv()
            {
                app.handle(msg);
            }
        }
        let expired =
            |t: &Toast| t.since.elapsed() > Duration::from_secs(if t.error { 8 } else { 4 });
        if app.toast.as_ref().is_some_and(expired) {
            app.toast = None;
        }
        if app.quit {
            break Ok(());
        }
    };
    restore_input();
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests;
