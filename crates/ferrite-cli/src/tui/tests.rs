//! Prueba la interfaz entera sin terminal: teclas de verdad sobre una pantalla en memoria.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tokio::sync::mpsc::UnboundedReceiver;

use super::*;

struct Bench {
    app: App,
    rx: UnboundedReceiver<Msg>,
    term: Terminal<TestBackend>,
    _dir: tempfile::TempDir,
}

impl Bench {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::new(Some(dir.path().to_owned())).unwrap();
        for (name, group) in [
            ("Survival", None),
            ("GT New Horizons", Some("Mods")),
            ("All the Mods 10", Some("Mods")),
            ("Aventura", Some("amigos")),
        ] {
            let group = group.map(str::to_owned);
            ctx.instances
                .create(name, "1.21.1", None, group)
                .await
                .unwrap();
        }
        let (tx, rx) = unbounded_channel();
        let app = App::new(ctx, tx).await;
        app.reload();
        let term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        let mut b = Self {
            app,
            rx,
            term,
            _dir: dir,
        };
        b.wait().await;
        b
    }

    /// Espera al siguiente resultado de una tarea.
    async fn wait(&mut self) {
        let msg = tokio::time::timeout(Duration::from_secs(5), self.rx.recv());
        let msg = msg.await.expect("ninguna tarea contestó").unwrap();
        self.app.handle(msg);
    }

    fn key(&mut self, code: KeyCode) {
        let e = KeyEvent::new(code, KeyModifiers::NONE);
        self.app.handle(Msg::Term(Event::Key(e)));
    }

    fn typed(&mut self, text: &str) {
        text.chars().for_each(|c| self.key(KeyCode::Char(c)));
    }

    fn screen(&mut self) -> String {
        self.term.draw(|f| ui::draw(&mut self.app, f)).unwrap();
        self.term.backend().to_string()
    }

    fn selected(&self) -> &str {
        self.app.selected().map_or("", |i| &i.name)
    }
}

#[tokio::test]
async fn tree_groups_folds_and_filters() {
    let mut b = Bench::new().await;
    let names = |b: &Bench| {
        let label = |r: &Row| match r {
            Row::Group { name, .. } => format!("[{}]", name.as_deref().unwrap_or("-")),
            Row::Inst(i) => b.app.instances[*i].name.clone(),
        };
        b.app.rows().iter().map(label).collect::<Vec<_>>()
    };
    let all = [
        "[amigos]",
        "Aventura",
        "[Mods]",
        "All the Mods 10",
        "GT New Horizons",
        "[-]",
        "Survival",
    ];
    assert_eq!(names(&b), all);
    assert_eq!(b.selected(), "Aventura");
    b.typed("jj");
    assert_eq!(b.selected(), "All the Mods 10");
    b.typed("h");
    b.key(KeyCode::Enter);
    assert_eq!(names(&b).len(), 5);
    // El filtro encuentra también lo plegado
    b.typed("/horiz");
    assert_eq!(names(&b), ["[Mods]", "GT New Horizons"]);
    assert_eq!(b.selected(), "GT New Horizons");
    b.key(KeyCode::Esc);
    assert_eq!(names(&b).len(), 5);
}

#[tokio::test]
async fn edits_and_deletes_with_confirmation() {
    let mut b = Bench::new().await;
    b.typed("e");
    b.typed(" 2");
    b.key(KeyCode::Tab);
    b.key(KeyCode::Tab);
    b.key(KeyCode::Right);
    assert!(b.screen().contains("‹ 4,5 GB ›"));
    b.key(KeyCode::Enter);
    b.wait().await;
    b.wait().await;
    assert_eq!(b.selected(), "Aventura 2");
    assert_eq!(b.app.selected().unwrap().settings.max_memory_mb, 4608);

    b.typed("Dn");
    assert_eq!(b.app.instances.len(), 4);
    b.typed("Ds");
    b.wait().await;
    b.wait().await;
    assert_eq!(b.app.instances.len(), 3);
    assert_ne!(b.selected(), "");
}

#[tokio::test]
async fn playing_without_account_asks_for_one() {
    let mut b = Bench::new().await;
    b.key(KeyCode::Enter);
    assert!(matches!(b.app.popup, Some(Popup::Accounts(0))));
    assert!(b.app.runs.is_empty());
    b.typed("OSteve");
    b.key(KeyCode::Enter);
    b.wait().await;
    b.wait().await;
    assert_eq!(b.app.accounts.active().unwrap().username, "Steve");
    assert!(b.screen().contains("Ahora juegas con Steve"));
}

#[tokio::test]
async fn quitting_with_a_game_open_asks_first() {
    let mut b = Bench::new().await;
    let id = b.app.selected().unwrap().id.clone();
    let (kill, killed) = oneshot::channel();
    let run = Run {
        log: VecDeque::new(),
        progress: None,
        started: Some(Instant::now()),
        active: true,
        kill: Some(kill),
    };
    b.app.runs.insert(id.clone(), run);
    let line = "[12:00:00] [main/ERROR]: \x1b[31mfallo\x1b[0m";
    b.app.handle(Msg::Play(id, PlayEvent::Log(line.into())));
    let screen = b.screen();
    assert!(screen.contains("● En juego") && screen.contains("[main/ERROR]: fallo"));
    b.typed("q");
    assert!(!b.app.quit);
    b.key(KeyCode::Esc);
    b.typed("x");
    assert!(killed.await.is_ok());
    b.typed("qs");
    assert!(b.app.quit);
}

#[tokio::test]
async fn toggles_mods() {
    let mut b = Bench::new().await;
    let id = b.app.selected().unwrap().id.clone();
    let dir = b.app.ctx.instances.game_dir(&id).join("mods");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sodium.jar"), b"").unwrap();
    b.typed("m");
    b.wait().await;
    assert!(b.screen().contains("1 activos de 1"));
    b.key(KeyCode::Char(' '));
    b.wait().await;
    assert!(dir.join("sodium.jar.disabled").exists());
    assert!(b.screen().contains("0 activos de 1"));
}

#[tokio::test]
async fn every_screen_draws_at_any_size() {
    let mut b = Bench::new().await;
    for (w, h) in [(10, 3), (60, 16), (80, 24), (200, 60)] {
        b.term = Terminal::new(TestBackend::new(w, h)).unwrap();
        for screen in [
            Screen::Instances,
            Screen::Log,
            Screen::Stats,
            Screen::Settings,
        ] {
            b.app.screen = screen;
            b.screen();
        }
        b.app.screen = Screen::Instances;
        b.app.open_mods(ContentKind::Mods);
        b.screen();
        b.app.open_new();
        for _ in 0..3 {
            b.screen();
            b.key(KeyCode::Tab);
        }
        b.app.screen = Screen::Instances;
        b.typed("?");
        b.screen();
        b.key(KeyCode::Esc);
        b.typed("e");
        b.screen();
        b.key(KeyCode::Esc);
        b.app.popup = Some(Popup::Login(None));
        b.screen();
        b.app.popup = None;
    }
}

#[test]
fn log_lines_are_cleaned() {
    assert_eq!(clean("\x1b[1;32mhola\x1b[m\tmundo\r"), "hola    mundo");
}
