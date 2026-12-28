//! Teclado y ratón.

use launcher_core::auth::Account;
use launcher_core::content::{self, ContentKind};
use launcher_core::instance::InstancePatch;
use launcher_core::java::Provider;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Position;

use super::theme::THEMES;
use super::{App, Confirm, EditForm, Hit, NewTab, Popup, Prompt, Screen, Sel};
use crate::ctx::{LOADERS, err, find_instance, open_folder};

const MEMORY_STEP: u32 = 512;
const MAX_MEMORY: u32 = 65536;
pub const SETTINGS: usize = 4;

/// Mueve una posición dentro de una lista de `len`.
fn step(sel: usize, len: usize, code: KeyCode) -> Option<usize> {
    let last = len.saturating_sub(1);
    Some(match code {
        KeyCode::Down => (sel + 1).min(last),
        KeyCode::Up => sel.saturating_sub(1),
        KeyCode::PageDown => (sel + 10).min(last),
        KeyCode::PageUp => sel.saturating_sub(10),
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => return None,
    })
}

/// Donde no se escribe texto también valen las teclas de vim.
fn vim(code: KeyCode) -> KeyCode {
    match code {
        KeyCode::Char('j') => KeyCode::Down,
        KeyCode::Char('k') => KeyCode::Up,
        KeyCode::Char('h') => KeyCode::Left,
        KeyCode::Char('l') => KeyCode::Right,
        KeyCode::Char('g') => KeyCode::Home,
        KeyCode::Char('G') => KeyCode::End,
        c => c,
    }
}

fn edit_text(text: &mut String, code: KeyCode) {
    match code {
        KeyCode::Char(c) => text.push(c),
        KeyCode::Backspace => {
            text.pop();
        }
        _ => {}
    }
}

fn step_memory(mb: u32, up: bool) -> u32 {
    if up {
        (mb / MEMORY_STEP + 1) * MEMORY_STEP
    } else {
        (mb.div_ceil(MEMORY_STEP).saturating_sub(1)) * MEMORY_STEP
    }
    .clamp(MEMORY_STEP, MAX_MEMORY)
}

impl App {
    pub(super) fn on_event(&mut self, e: Event) {
        match e {
            // Windows avisa también al soltar la tecla
            Event::Key(k) if k.kind != KeyEventKind::Release => self.on_key(k),
            Event::Mouse(m) => self.on_mouse(m),
            Event::Paste(text) => {
                if let Some(field) = self.text_field() {
                    field.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            // La app puede haber cambiado algo mientras tanto
            Event::FocusGained => self.reload(),
            _ => {}
        }
    }

    /// Texto que se está escribiendo ahora, si hay alguno.
    fn text_field(&mut self) -> Option<&mut String> {
        match &mut self.popup {
            Some(Popup::Edit(f)) => {
                return match f.field {
                    0 => Some(&mut f.name),
                    1 => Some(&mut f.group),
                    _ => None,
                };
            }
            Some(Popup::Offline(name)) => return Some(name),
            Some(_) => return None,
            None => {}
        }
        match &mut self.prompt {
            Prompt::Filter => return Some(&mut self.filter),
            Prompt::Command(c) => return Some(c),
            Prompt::None => {}
        }
        if self.screen != Screen::New {
            return None;
        }
        self.new.as_mut().map(|n| match n.tab {
            NewTab::Custom => &mut n.name,
            NewTab::Modrinth => &mut n.query,
            NewTab::Import => &mut n.path,
        })
    }

    fn on_key(&mut self, k: KeyEvent) {
        if k.modifiers.contains(KeyModifiers::CONTROL) {
            match k.code {
                KeyCode::Char('c') => self.ask_quit(),
                KeyCode::Char('s') if self.screen == Screen::New => {
                    if let Some(n) = &mut self.new {
                        n.snapshots = !n.snapshots;
                        n.sel = 0;
                    }
                }
                KeyCode::Char('u') => {
                    if let Some(field) = self.text_field() {
                        field.clear();
                    }
                }
                _ => {}
            }
            return;
        }
        if self.popup.is_some() {
            return self.popup_key(k.code);
        }
        if self.prompt != Prompt::None {
            return self.prompt_key(k.code);
        }
        if self.screen == Screen::New {
            return self.new_key(k.code);
        }
        match k.code {
            KeyCode::Char('q') => self.ask_quit(),
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char(':') => self.prompt = Prompt::Command(String::new()),
            KeyCode::Char('1') => self.screen = Screen::Instances,
            KeyCode::Char('2') => self.screen = Screen::Log,
            KeyCode::Char('3') => self.screen = Screen::Stats,
            KeyCode::Char('4') => self.screen = Screen::Settings,
            KeyCode::Char('t') => self.set_theme(self.theme + 1),
            KeyCode::Char('a') => self.popup = Some(Popup::Accounts(0)),
            KeyCode::Char('n') => self.open_new(),
            KeyCode::Esc if self.screen != Screen::Instances => self.screen = Screen::Instances,
            code => match self.screen {
                Screen::Instances => self.instances_key(code),
                Screen::Log => self.log_key(code),
                Screen::Mods => self.mods_key(code),
                Screen::Settings => self.settings_key(code),
                Screen::Stats | Screen::New => {}
            },
        }
    }

    pub(super) fn ask_quit(&mut self) {
        let active = self.runs.values().filter(|r| r.active).count();
        if active == 0 {
            self.quit = true;
            return;
        }
        self.popup = Some(Popup::Confirm(
            "Hay un juego abierto. Si sales, sigue abierto pero no se cuenta el tiempo jugado. \
             ¿Salir?"
                .into(),
            Confirm::Quit,
        ));
    }

    fn instances_key(&mut self, code: KeyCode) {
        let rows = self.rows();
        let at = self.sel_index(&rows).unwrap_or(0);
        if let Some(i) = step(at, rows.len(), vim(code)) {
            return self.select_row(i);
        }
        match (code, self.sel.clone()) {
            (KeyCode::Char('/'), _) => self.prompt = Prompt::Filter,
            (KeyCode::Esc, _) => {
                self.filter.clear();
                self.fix_selection();
            }
            (KeyCode::Enter | KeyCode::Char(' '), Some(Sel::Group(g))) => {
                if !self.collapsed.remove(&g) {
                    self.collapsed.insert(g);
                }
            }
            (KeyCode::Left | KeyCode::Char('h'), Some(Sel::Inst(_))) => {
                // Al grupo de la instancia, como en cualquier árbol
                if let Some(g) = self.selected().map(|i| i.group.clone()) {
                    self.sel = Some(Sel::Group(g));
                }
            }
            (KeyCode::Left | KeyCode::Char('h'), Some(Sel::Group(g))) => {
                self.collapsed.insert(g);
            }
            (KeyCode::Right | KeyCode::Char('l'), Some(Sel::Group(g))) => {
                self.collapsed.remove(&g);
            }
            (code, Some(Sel::Inst(id))) => self.instance_key(code, &id),
            _ => {}
        }
    }

    fn instance_key(&mut self, code: KeyCode, id: &str) {
        let Some(inst) = self.selected().cloned() else {
            return;
        };
        let ctx = self.ctx.clone();
        match code {
            KeyCode::Enter => self.play(id),
            KeyCode::Char('x') => self.stop(id),
            KeyCode::Char('m') => self.open_mods(ContentKind::Mods),
            KeyCode::Char('e') => {
                self.popup = Some(Popup::Edit(EditForm {
                    id: inst.id,
                    name: inst.name,
                    group: inst.group.unwrap_or_default(),
                    settings: inst.settings,
                    field: 0,
                }));
            }
            KeyCode::Char('f') => {
                let patch = InstancePatch {
                    favorite: Some(!inst.favorite),
                    ..Default::default()
                };
                self.act(async move {
                    ctx.instances.update(&inst.id, patch).await.map_err(err)?;
                    Ok(String::new())
                });
            }
            KeyCode::Char('o') => {
                if let Err(e) = open_folder(&ctx.instances.game_dir(id)) {
                    self.toast(Err::<String, _>(e));
                }
            }
            KeyCode::Char('c' | 'D') if self.is_active(id) => {
                self.toast(Err::<String, _>("cierra el juego antes".into()));
            }
            KeyCode::Char('c') => {
                self.toast(Ok(format!("Copiando «{}»…", inst.name)));
                self.act(async move {
                    let name = format!("{} (copia)", inst.name);
                    ctx.instances.copy(&inst.id, &name).await.map_err(err)?;
                    Ok(format!("«{name}» lista"))
                });
            }
            KeyCode::Char('D') => {
                self.popup = Some(Popup::Confirm(
                    format!("¿Borrar «{}» con sus mundos y mods?", inst.name),
                    Confirm::Delete(inst.id),
                ));
            }
            _ => {}
        }
    }

    fn log_key(&mut self, code: KeyCode) {
        let max = self.log_len();
        self.log_scroll = match vim(code) {
            KeyCode::Up => (self.log_scroll + 1).min(max),
            KeyCode::Down => self.log_scroll.saturating_sub(1),
            KeyCode::PageUp => (self.log_scroll + 20).min(max),
            KeyCode::PageDown => self.log_scroll.saturating_sub(20),
            KeyCode::Home => max,
            KeyCode::End => 0,
            KeyCode::Char('x') | KeyCode::Enter => {
                if let Some(id) = self.selected().map(|i| i.id.clone()) {
                    if code == KeyCode::Enter {
                        self.play(&id);
                    } else {
                        self.stop(&id);
                    }
                }
                return;
            }
            _ => return,
        };
    }

    fn mods_key(&mut self, code: KeyCode) {
        let Some(m) = &mut self.mods else { return };
        if let Some(i) = step(m.sel, m.items.len(), vim(code)) {
            m.sel = i;
            return;
        }
        let item = m.items.get(m.sel);
        match code {
            KeyCode::Tab | KeyCode::BackTab => {
                use ContentKind::{Mods, ResourcePacks, ShaderPacks};
                let order = [Mods, ResourcePacks, ShaderPacks];
                let at = order.iter().position(|k| *k == m.kind).unwrap_or(0);
                let by = if code == KeyCode::Tab { 1 } else { 2 };
                m.kind = order[(at + by) % 3];
                m.items.clear();
                m.updates = None;
                m.loading = true;
                m.sel = 0;
                self.load_mods();
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                if let Some((file, on)) = item.map(|i| (i.file_name.clone(), !i.enabled)) {
                    self.change_mods(|dir, kind| {
                        content::set_enabled(dir, kind, &file, on).map(drop)
                    });
                }
            }
            KeyCode::Char('D') => {
                if let Some(i) = item {
                    self.popup = Some(Popup::Confirm(
                        format!("¿Borrar «{}»?", i.name),
                        Confirm::RemoveMod(i.file_name.clone()),
                    ));
                }
            }
            KeyCode::Char('u') => self.check_updates(),
            KeyCode::Char('U') => self.apply_updates(),
            KeyCode::Char('o') => {
                let dir = m.kind.dir(&self.ctx.instances.game_dir(&m.id));
                if let Err(e) = open_folder(&dir) {
                    self.toast(Err::<String, _>(e));
                }
            }
            _ => {}
        }
    }

    fn settings_key(&mut self, code: KeyCode) {
        if let Some(i) = step(self.setting, SETTINGS, vim(code)) {
            self.setting = i;
            return;
        }
        let up = match vim(code) {
            KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') => true,
            KeyCode::Left => false,
            _ => return,
        };
        let ctx = self.ctx.clone();
        match self.setting {
            0 => self.set_theme(self.theme + if up { 1 } else { THEMES.len() - 1 }),
            1 => {
                let s = &mut self.defaults;
                s.max_memory_mb = step_memory(s.max_memory_mb, up);
                s.min_memory_mb = s.min_memory_mb.min(s.max_memory_mb);
                let s = s.clone();
                self.act(async move {
                    ctx.instances.set_defaults(&s).await.map_err(err)?;
                    Ok(String::new())
                });
            }
            n => {
                if n == 2 {
                    let all = Provider::ALL;
                    let at = all.iter().position(|p| *p == self.java.provider);
                    let by = if up { 1 } else { all.len() - 1 };
                    self.java.provider = all[(at.unwrap_or(0) + by) % all.len()];
                } else {
                    self.java.use_system = !self.java.use_system;
                }
                let java = self.java.clone();
                self.act(async move {
                    java.save(&ctx.paths.java_config_file())
                        .await
                        .map_err(err)?;
                    Ok(String::new())
                });
            }
        }
    }

    fn new_key(&mut self, code: KeyCode) {
        let len = match (&self.new, &self.manifest) {
            (Some(n), m) => match n.tab {
                NewTab::Custom => n.versions(m.as_ref()).len(),
                NewTab::Modrinth => n.hits.len(),
                NewTab::Import => n.prism.len(),
            },
            _ => 0,
        };
        let Some(n) = &mut self.new else { return };
        if let Some(i) = step(n.sel, len, code) {
            n.sel = i;
            return;
        }
        match code {
            KeyCode::Esc => self.screen = Screen::Instances,
            KeyCode::Enter => self.submit_new(),
            KeyCode::Tab | KeyCode::BackTab => {
                let order = [NewTab::Custom, NewTab::Modrinth, NewTab::Import];
                let at = order.iter().position(|t| *t == n.tab).unwrap_or(0);
                let by = if code == KeyCode::Tab { 1 } else { 2 };
                n.tab = order[(at + by) % 3];
                n.sel = 0;
            }
            KeyCode::Left | KeyCode::Right if n.tab == NewTab::Custom => {
                let total = LOADERS.len() + 1;
                let by = if code == KeyCode::Right { 1 } else { total - 1 };
                n.loader = (n.loader + by) % total;
            }
            code => {
                if let Some(field) = self.text_field() {
                    edit_text(field, code);
                }
            }
        }
    }

    fn popup_key(&mut self, code: KeyCode) {
        let Some(popup) = self.popup.take() else {
            return;
        };
        match popup {
            // Cualquier tecla la cierra
            Popup::Help => {}
            Popup::Confirm(text, action) => match code {
                KeyCode::Char('s' | 'S' | 'y') => self.confirmed(action),
                KeyCode::Char('n' | 'N') | KeyCode::Esc => {}
                _ => self.popup = Some(Popup::Confirm(text, action)),
            },
            Popup::Edit(mut f) => {
                match code {
                    KeyCode::Esc => return,
                    KeyCode::Enter => return self.save_edit(f),
                    KeyCode::Tab | KeyCode::Down => f.field = (f.field + 1) % 3,
                    KeyCode::BackTab | KeyCode::Up => f.field = (f.field + 2) % 3,
                    KeyCode::Left | KeyCode::Right if f.field == 2 => {
                        let s = &mut f.settings;
                        s.max_memory_mb = step_memory(s.max_memory_mb, code == KeyCode::Right);
                        s.min_memory_mb = s.min_memory_mb.min(s.max_memory_mb);
                    }
                    _ => {}
                }
                self.popup = Some(Popup::Edit(f));
                if let Some(field) = self.text_field() {
                    edit_text(field, code);
                }
            }
            Popup::Accounts(sel) => self.accounts_key(sel, code),
            Popup::Offline(mut name) => match code {
                KeyCode::Esc => self.popup = Some(Popup::Accounts(0)),
                KeyCode::Enter => match Account::offline(name.trim()) {
                    Ok(a) => {
                        let ctx = self.ctx.clone();
                        self.act(async move {
                            let text = format!("Ahora juegas con {}", a.username);
                            ctx.add_account(a).await?;
                            Ok(text)
                        });
                    }
                    Err(e) => {
                        self.toast(Err::<String, _>(err(e)));
                        self.popup = Some(Popup::Offline(name));
                    }
                },
                code => {
                    edit_text(&mut name, code);
                    self.popup = Some(Popup::Offline(name));
                }
            },
            Popup::Login(code_info) => {
                if code == KeyCode::Esc {
                    self.cancel_login();
                } else {
                    self.popup = Some(Popup::Login(code_info));
                }
            }
        }
    }

    fn accounts_key(&mut self, sel: usize, code: KeyCode) {
        let len = self.accounts.accounts.len();
        if let Some(i) = step(sel, len, vim(code)) {
            self.popup = Some(Popup::Accounts(i));
            return;
        }
        let picked = self.accounts.accounts.get(sel).map(|a| a.uuid);
        match (code, picked) {
            (KeyCode::Esc | KeyCode::Char('q' | 'a'), _) => {}
            (KeyCode::Char('M'), _) => self.start_login(),
            (KeyCode::Char('O'), _) => self.popup = Some(Popup::Offline(String::new())),
            (KeyCode::Enter | KeyCode::Char('D'), Some(id)) => {
                let ctx = self.ctx.clone();
                let remove = code != KeyCode::Enter;
                self.act(async move {
                    let mut store = ctx.accounts().await?;
                    if remove {
                        store.remove(id);
                    } else {
                        store.set_active(id);
                    }
                    store.save().await.map_err(err)?;
                    let name = store.active().map_or("nadie", |a| &a.username);
                    Ok(format!("Ahora juegas con {name}"))
                });
                if remove {
                    self.popup = Some(Popup::Accounts(sel.saturating_sub(1)));
                }
            }
            _ => self.popup = Some(Popup::Accounts(sel)),
        }
    }

    fn confirmed(&mut self, action: Confirm) {
        match action {
            Confirm::Quit => self.quit = true,
            Confirm::RemoveMod(file) => {
                self.change_mods(|dir, kind| content::remove(dir, kind, &file));
            }
            Confirm::Delete(id) => {
                let ctx = self.ctx.clone();
                self.runs.remove(&id);
                self.act(async move {
                    ctx.instances.delete(&id).await.map_err(err)?;
                    Ok("Instancia borrada".into())
                });
            }
        }
    }

    fn prompt_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                if self.prompt == Prompt::Filter {
                    self.filter.clear();
                }
                self.prompt = Prompt::None;
            }
            KeyCode::Enter => {
                if let Prompt::Command(c) = std::mem::replace(&mut self.prompt, Prompt::None) {
                    self.command(c.trim());
                }
                return;
            }
            // Borrar con la línea ya vacía sale de ella, como en vim
            KeyCode::Backspace if self.text_field().is_some_and(|t| t.is_empty()) => {
                self.prompt = Prompt::None;
            }
            KeyCode::Down | KeyCode::Up if self.prompt == Prompt::Filter => {
                return self.instances_key(code);
            }
            code => {
                if let Some(field) = self.text_field() {
                    edit_text(field, code);
                }
            }
        }
        // Al filtrar se busca una instancia, no un grupo: así Intro juega directamente
        if self.prompt == Prompt::Filter && matches!(self.sel, Some(Sel::Group(_))) {
            self.sel = None;
        }
        self.fix_selection();
    }

    fn command(&mut self, line: &str) {
        let (name, arg) = line.split_once(' ').unwrap_or((line, ""));
        let arg = arg.trim();
        match name {
            "" => {}
            "q" | "q!" | "quit" | "salir" => self.ask_quit(),
            "nueva" | "new" => self.open_new(),
            "cuentas" => self.popup = Some(Popup::Accounts(0)),
            "ayuda" | "help" | "h" => self.popup = Some(Popup::Help),
            "tema" => {
                let q = arg.to_lowercase();
                let found = THEMES
                    .iter()
                    .position(|t| t.id == q || t.name.to_lowercase() == q);
                match found {
                    Some(i) => self.set_theme(i),
                    None => self.toast(Err::<String, _>(
                        "paletas: hierba, ámbar, acero y grafito".into(),
                    )),
                }
            }
            "jugar" | "play" | "mods" | "ir" => {
                if !arg.is_empty() {
                    match find_instance(&self.instances, arg).map(|i| i.id.clone()) {
                        Ok(id) => {
                            self.filter.clear();
                            self.sel = Some(Sel::Inst(id));
                            self.read_old_log();
                        }
                        Err(e) => {
                            let first = e.lines().next().unwrap_or_default().to_owned();
                            return self.toast(Err::<String, _>(first));
                        }
                    }
                }
                self.screen = Screen::Instances;
                let Some(id) = self.selected().map(|i| i.id.clone()) else {
                    return;
                };
                match name {
                    "mods" => self.open_mods(ContentKind::Mods),
                    "ir" => {}
                    _ => self.play(&id),
                }
            }
            _ => self.toast(Err::<String, _>(format!(
                "no existe «:{name}»; prueba :jugar, :mods, :ir, :nueva, :cuentas, :tema o :q"
            ))),
        }
    }

    fn on_mouse(&mut self, m: MouseEvent) {
        if self.popup.is_some() {
            return;
        }
        match m.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let code = if m.kind == MouseEventKind::ScrollDown {
                    KeyCode::Down
                } else {
                    KeyCode::Up
                };
                match self.screen {
                    Screen::Instances => self.instances_key(code),
                    Screen::Mods => self.mods_key(code),
                    Screen::New => self.new_key(code),
                    Screen::Log => (0..3).for_each(|_| self.log_key(code)),
                    Screen::Stats | Screen::Settings => {}
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let at = Position::new(m.column, m.row);
                let hit = self.hits.iter().find(|(r, _)| r.contains(at));
                match hit.map(|(_, h)| *h) {
                    Some(Hit::Screen(s)) => self.screen = s,
                    Some(Hit::Row(i)) => match self.screen {
                        Screen::Instances => {
                            let rows = self.rows();
                            // Un clic en un grupo lo pliega o lo abre
                            self.select_row(i);
                            if matches!(rows.get(i), Some(super::Row::Group { .. })) {
                                self.instances_key(KeyCode::Enter);
                            }
                        }
                        Screen::Mods => {
                            if let Some(m) = &mut self.mods {
                                m.sel = i;
                            }
                        }
                        Screen::New => {
                            if let Some(n) = &mut self.new {
                                n.sel = i;
                            }
                        }
                        Screen::Settings => self.setting = i,
                        Screen::Log | Screen::Stats => {}
                    },
                    None => {}
                }
            }
            _ => {}
        }
    }
}
