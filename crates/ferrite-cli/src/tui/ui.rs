//! Dibujo de las pantallas. No cambia el estado, salvo las zonas del ratón.

use launcher_core::content::ContentKind;
use launcher_core::instance::Instance;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Widget, Wrap};

use super::theme::{DANGER, GOLD, THEMES, Theme, WARN};
use super::{App, Hit, NewTab, Popup, Prompt, Row, Screen, logo};
use crate::ctx::{LOADERS, loader_kind, loader_label};
use crate::fmt;

/// Tamaño mínimo en el que cabe todo lo necesario.
const MIN: (u16, u16) = (60, 16);

struct Pen<'a> {
    buf: &'a mut Buffer,
    t: &'static Theme,
}

impl Pen<'_> {
    /// Escribe hasta `max` columnas y corta con «…». Devuelve la columna siguiente.
    fn text(&mut self, x: u16, y: u16, max: u16, text: &str, style: Style) -> u16 {
        if max == 0 || y >= self.buf.area.bottom() || x >= self.buf.area.right() {
            return x;
        }
        let width = Span::raw(text).width();
        if width <= usize::from(max) {
            return self.buf.set_stringn(x, y, text, max.into(), style).0;
        }
        let end = self
            .buf
            .set_stringn(x, y, text, usize::from(max - 1), style)
            .0;
        self.buf.set_stringn(end, y, "…", 1, style).0
    }

    /// Alineado a la derecha, terminando antes de `right`.
    fn right(&mut self, right: u16, y: u16, text: &str, style: Style) -> u16 {
        let w = Span::raw(text).width() as u16;
        let x = right.saturating_sub(w);
        self.text(x, y, w, text, style);
        x
    }

    fn panel(&mut self, area: Rect, title: &str, active: bool) -> Rect {
        let (line, text) = if active {
            (self.t.accent, bold(self.t.accent))
        } else {
            (self.t.line, fg(self.t.muted))
        };
        let block = Block::bordered()
            .border_style(fg(line))
            .title(Span::styled(format!(" {title} "), text));
        let inner = block.inner(area);
        block.render(area, self.buf);
        inner
    }

    /// Texto a la derecha del borde superior.
    fn corner(&mut self, area: Rect, text: &str, style: Style) {
        self.right(
            area.right().saturating_sub(2),
            area.y,
            &format!(" {text} "),
            style,
        );
    }

    /// Pinta la fila elegida en vídeo inverso y dice con qué estilo escribir en ella.
    fn row(&mut self, area: Rect, selected: bool) -> Option<Style> {
        selected.then(|| {
            let s = Style::new().bg(self.t.accent).fg(self.t.accent_ink);
            self.buf.set_style(area, s);
            s
        })
    }

    fn bar(&mut self, x: u16, y: u16, width: u16, done: u64, total: u64) {
        let full = (u64::from(width) * done).checked_div(total).unwrap_or(0);
        for i in 0..width {
            let color = if u64::from(i) < full {
                self.t.accent
            } else {
                self.t.line
            };
            self.text(x + i, y, 1, "━", fg(color));
        }
    }

    /// `tecla etiqueta  tecla etiqueta`, hasta donde quepa.
    fn keys(&mut self, x: u16, y: u16, right: u16, keys: &[(&str, &str)]) {
        let mut x = x;
        for (key, label) in keys {
            let w = Span::raw(*key).width() + Span::raw(*label).width() + 1;
            if x + w as u16 > right {
                break;
            }
            x = self.text(x, y, 20, key, bold(self.t.accent)) + 1;
            x = self.text(x, y, 40, label, fg(self.t.muted)) + 2;
        }
    }
}

fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

fn bold(c: Color) -> Style {
    fg(c).add_modifier(Modifier::BOLD)
}

/// Primera fila visible para que la elegida quede a la vista, centrada si se puede.
fn offset(sel: usize, len: usize, height: u16) -> usize {
    let h = usize::from(height);
    sel.saturating_sub(h / 2).min(len.saturating_sub(h))
}

pub fn draw(app: &mut App, f: &mut Frame) {
    let t = app.theme();
    let area = f.area();
    app.hits.clear();
    let buf = f.buffer_mut();
    buf.set_style(area, Style::new().bg(t.bg).fg(t.text));
    if area.width < MIN.0 || area.height < MIN.1 {
        let text = format!("Agranda la terminal a {}×{} como mínimo", MIN.0, MIN.1);
        Paragraph::new(text)
            .wrap(Wrap { trim: true })
            .render(area, buf);
        return;
    }
    let [top, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let mut p = Pen { buf, t };
    header(app, &mut p, top);
    match app.screen {
        Screen::Instances => instances(app, &mut p, body),
        Screen::Log => log(app, &mut p, body, true),
        Screen::Stats => stats(app, &mut p, body),
        Screen::Settings => settings(app, &mut p, body),
        Screen::Mods => mods(app, &mut p, body),
        Screen::New => new(app, &mut p, body),
    }
    status_line(app, &mut p, status);
    help_line(app, &mut p, help);
    popup(app, &mut p, area);
}

fn header(app: &mut App, p: &mut Pen, area: Rect) {
    let mut x = p.text(area.x + 1, area.y, 10, "FERRITE", bold(p.t.accent)) + 3;
    let tabs = [
        ("1", "Instancias", Screen::Instances),
        ("2", "Registro", Screen::Log),
        ("3", "Estadísticas", Screen::Stats),
        ("4", "Ajustes", Screen::Settings),
    ];
    for (key, label, screen) in tabs {
        let on = app.screen == screen
            || screen == Screen::Instances && matches!(app.screen, Screen::Mods | Screen::New);
        let start = x;
        x = p.text(x, area.y, 2, key, fg(p.t.faint)) + 1;
        let style = if on { bold(p.t.accent) } else { fg(p.t.muted) };
        x = p.text(x, area.y, 20, label, style);
        app.hits
            .push((Rect::new(start, area.y, x - start, 1), Hit::Screen(screen)));
        x += 3;
    }
    if area.width >= 80 {
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        p.right(area.right() - 1, area.y, version, fg(p.t.faint));
    }
}

fn instances(app: &mut App, p: &mut Pen, area: Rect) {
    let left = (area.width * 38 / 100).clamp(34, 56);
    let [list, side] =
        Layout::horizontal([Constraint::Length(left), Constraint::Min(1)]).areas(area);
    tree(app, p, list);

    let Some(inst) = app.selected().cloned() else {
        let inner = p.panel(side, "Ferrite", false);
        welcome(app, p, inner);
        return;
    };
    // Icono de 24 píxeles, o de 16 si no hay sitio
    let px = if side.width >= 62 && side.height >= 24 {
        24
    } else {
        16
    };
    let [detail, bottom] =
        Layout::vertical([Constraint::Length(px / 2 + 2), Constraint::Min(1)]).areas(side);
    details(app, p, detail, &inst, px);
    log(app, p, bottom, false);
}

fn tree(app: &mut App, p: &mut Pen, area: Rect) {
    let rows = app.rows();
    let inner = p.panel(area, "Instancias", true);
    if !app.filter.is_empty() {
        p.corner(area, &format!("/{}", app.filter), fg(GOLD));
    } else if !app.instances.is_empty() {
        p.corner(area, &app.instances.len().to_string(), fg(p.t.faint));
    }
    if rows.is_empty() {
        let text = match (app.loaded, app.instances.is_empty()) {
            (false, _) => "Cargando…",
            (true, true) => "Aún no hay ninguna. Crea una con n.",
            (true, false) => "Ninguna encaja con el filtro.",
        };
        p.text(inner.x + 1, inner.y, inner.width - 1, text, fg(p.t.muted));
        return;
    }
    let sel = app.sel_index(&rows).unwrap_or(0);
    let from = offset(sel, rows.len(), inner.height);
    for (i, row) in rows.iter().enumerate().skip(from) {
        let y = inner.y + (i - from) as u16;
        if y >= inner.bottom() {
            break;
        }
        let line = Rect::new(inner.x, y, inner.width, 1);
        app.hits.push((line, Hit::Row(i)));
        let inv = p.row(line, i == sel);
        let right = line.right() - 1;
        match row {
            Row::Group { name, count } => {
                let closed = app.collapsed.contains(name) && app.filter.is_empty();
                let mark = if closed { "▸" } else { "▾" };
                p.text(line.x + 1, y, 1, mark, inv.unwrap_or(fg(p.t.faint)));
                let end = p.right(right, y, &count.to_string(), inv.unwrap_or(fg(p.t.faint)));
                let label = name.as_deref().unwrap_or("Sin grupo");
                let style = inv.unwrap_or(fg(p.t.muted)).add_modifier(Modifier::BOLD);
                p.text(line.x + 3, y, end - line.x - 4, label, style);
            }
            Row::Inst(n) => {
                let inst = &app.instances[*n];
                let info = format!("{} {}", inst.version, loader_label(loader_kind(inst)));
                let end = p.right(right, y, &info, inv.unwrap_or(fg(p.t.faint)));
                let (mark, color) = if app.is_active(&inst.id) {
                    ("●", p.t.accent)
                } else if inst.favorite {
                    ("★", GOLD)
                } else {
                    (" ", p.t.text)
                };
                p.text(line.x + 3, y, 1, mark, inv.unwrap_or(fg(color)));
                let style = inv.unwrap_or(fg(p.t.text));
                p.text(line.x + 5, y, end - line.x - 6, &inst.name, style);
            }
        }
    }
}

fn welcome(app: &App, p: &mut Pen, area: Rect) {
    let lines: &[(&str, &str)] = if app.instances.is_empty() {
        &[
            (
                "n",
                "crear una instancia, instalar un modpack o traerla de Prism",
            ),
            ("a", "añadir tu cuenta de Microsoft"),
            ("?", "ver todas las teclas"),
        ]
    } else {
        &[
            ("Intro", "plegar o abrir el grupo"),
            ("n", "nueva instancia"),
        ]
    };
    for (i, (key, text)) in lines.iter().enumerate() {
        let y = area.y + 1 + i as u16;
        if y < area.bottom() {
            p.text(area.x + 2, y, 6, key, bold(p.t.accent));
            p.text(
                area.x + 9,
                y,
                area.width.saturating_sub(10),
                text,
                fg(p.t.muted),
            );
        }
    }
}

fn details(app: &mut App, p: &mut Pen, area: Rect, inst: &Instance, px: u16) {
    let inner = p.panel(area, &inst.name, false);
    if inst.favorite {
        p.corner(area, "★", fg(GOLD));
    }
    logo::draw(app.logo(&inst.id, px.into()), inner, p.buf);
    let x = inner.x + px + 2;
    let right = inner.right() - 1;
    let played = app.stats.get(inst.cloud_key());
    let mut data = vec![
        ("Minecraft", inst.version.clone()),
        ("Loader", fmt::loader(inst)),
        ("Memoria", fmt::memory(inst.settings.max_memory_mb)),
        ("Jugado", fmt::duration(played.map_or(0, |s| s.total_secs))),
        ("Última vez", fmt::ago(inst.last_played, fmt::now())),
        ("Partidas", played.map_or(0, |s| s.launches).to_string()),
    ];
    if let Some(note) = inst.notes.lines().find(|l| !l.trim().is_empty()) {
        data.push(("Notas", note.to_owned()));
    }
    // Las dos últimas líneas son para el estado
    let last = inner.bottom() - 2;
    for ((key, value), y) in data.iter().zip(inner.y..last) {
        p.text(x, y, 11, key, fg(p.t.faint));
        p.text(x + 12, y, right.saturating_sub(x + 12), value, fg(p.t.text));
    }
    let run = app.runs.get(&inst.id).filter(|r| r.active);
    let y = inner.bottom() - 1;
    let width = right.saturating_sub(x);
    match run {
        None => {
            let end = p.text(x, y, width, "Intro", bold(p.t.accent));
            p.text(
                end + 1,
                y,
                right.saturating_sub(end + 1),
                "para jugar",
                fg(p.t.muted),
            );
        }
        Some(r) => match (&r.progress, r.started) {
            (_, Some(since)) => {
                let secs = since.elapsed().as_secs();
                let text = format!("● En juego  {:02}:{:02}", secs / 60, secs % 60);
                p.text(x, y, width, &text, bold(p.t.accent));
            }
            (Some(pr), None) => {
                p.text(x, y - 1, width, fmt::stage(pr), fg(p.t.muted));
                let count = format!("{}/{}", pr.done, pr.total);
                p.right(right, y - 1, &count, fg(p.t.faint));
                p.bar(x, y, width, pr.done, pr.total);
            }
            (None, None) => {
                p.text(x, y, width, "Preparando…", fg(p.t.muted));
            }
        },
    }
}

fn log(app: &App, p: &mut Pen, area: Rect, active: bool) {
    let title = match app.selected() {
        Some(i) if active => format!("Registro · {}", i.name),
        _ => "Registro".to_owned(),
    };
    let inner = p.panel(area, &title, active);
    let total = app.log_len();
    let live = app.selected().is_some_and(|i| app.runs.contains_key(&i.id));
    if total == 0 {
        let text = match (app.selected(), live) {
            (None, _) => "Elige una instancia para ver su registro.",
            (_, true) => "Preparando el juego…",
            _ => "Aquí saldrá lo que escriba el juego.",
        };
        p.text(
            inner.x + 1,
            inner.y,
            inner.width.saturating_sub(1),
            text,
            fg(p.t.faint),
        );
        return;
    }
    if !live {
        p.corner(area, "última partida", fg(p.t.faint));
    } else if app.log_scroll > 0 {
        p.corner(area, "en pausa · G sigue", fg(GOLD));
    }
    let h = usize::from(inner.height);
    let scroll = if active { app.log_scroll } else { 0 };
    let end = total.saturating_sub(scroll).max(h.min(total));
    let start = end.saturating_sub(h);
    for (y, n) in (inner.y..).zip(start..end) {
        let line = app.log_line(n);
        let has = |words: &[&str]| words.iter().any(|w| line.contains(w));
        let color = if line.starts_with("[launcher]") {
            p.t.accent
        } else if has(&["/ERROR]", "/FATAL]", "Exception", "[ERROR]"]) {
            DANGER
        } else if has(&["/WARN]", "[WARN]"]) {
            WARN
        } else if live && !line.starts_with("    at ") {
            p.t.muted
        } else {
            p.t.faint
        };
        p.text(
            inner.x + 1,
            y,
            inner.width.saturating_sub(2),
            line,
            fg(color),
        );
    }
}

fn stats(app: &App, p: &mut Pen, area: Rect) {
    let mut rows: Vec<_> = app
        .stats
        .all()
        .iter()
        .map(|(key, s)| {
            // El nombre de ahora, si la instancia sigue aquí
            let inst = app.instances.iter().find(|i| i.cloud_key() == key);
            let name = inst.map(|i| i.name.as_str()).or(s.name.as_deref());
            (name.unwrap_or(key), s)
        })
        .collect();
    rows.sort_by_key(|(_, s)| std::cmp::Reverse(s.total_secs));
    let total: u64 = rows.iter().map(|(_, s)| s.total_secs).sum();
    let launches: u64 = rows.iter().map(|(_, s)| s.launches).sum();

    let [left, right] =
        Layout::horizontal([Constraint::Percentage(58), Constraint::Min(1)]).areas(area);
    let inner = p.panel(left, "Tiempo jugado en este PC", true);
    if rows.is_empty() {
        let text = "Cuando juegues, aquí saldrán tus horas.";
        p.text(inner.x + 1, inner.y, inner.width - 1, text, fg(p.t.muted));
    }
    let max = rows.first().map_or(1, |(_, s)| s.total_secs.max(1));
    for ((name, s), y) in rows.iter().zip((inner.y..inner.bottom()).step_by(3)) {
        let end = inner.right() - 1;
        let at = p.right(end, y, &fmt::duration(s.total_secs), bold(p.t.text));
        p.text(inner.x + 1, y, at - inner.x - 2, name, fg(p.t.text));
        if y + 1 < inner.bottom() {
            p.bar(inner.x + 1, y + 1, inner.width - 2, s.total_secs, max);
        }
    }

    let [sums, week] = Layout::vertical([Constraint::Length(5), Constraint::Min(1)]).areas(right);
    let inner = p.panel(sums, "Total", false);
    let data = [
        ("Jugado", fmt::duration(total)),
        ("Partidas", launches.to_string()),
        ("Instancias", app.instances.len().to_string()),
    ];
    for ((key, value), y) in data.iter().zip(inner.y..inner.bottom()) {
        p.text(inner.x + 1, y, 12, key, fg(p.t.faint));
        p.text(
            inner.x + 13,
            y,
            inner.width.saturating_sub(14),
            value,
            fg(p.t.text),
        );
    }

    // Días de 24 horas hacia atrás desde ahora, como en «Hace 2 días»
    let inner = p.panel(week, "Últimos 7 días", false);
    let now = fmt::now();
    let mut days = [0u64; 7];
    for s in rows.iter().flat_map(|(_, s)| &s.sessions) {
        let ago = now.saturating_sub(s.start) / 86400;
        if let Some(day) = days.get_mut(ago as usize) {
            *day += s.secs;
        }
    }
    let max = days.iter().copied().max().unwrap_or(0).max(1);
    for (ago, secs) in days.iter().enumerate() {
        let y = inner.y + ago as u16;
        if y >= inner.bottom() {
            break;
        }
        let label = match ago {
            0 => "Hoy".to_owned(),
            1 => "Ayer".to_owned(),
            n => format!("Hace {n} días"),
        };
        p.text(inner.x + 1, y, 12, &label, fg(p.t.faint));
        let value = if *secs == 0 {
            "·".to_owned()
        } else {
            fmt::duration((*secs).max(60))
        };
        p.right(inner.right() - 1, y, &value, fg(p.t.muted));
        let width = inner.width.saturating_sub(28);
        let full = (u64::from(width) * secs).div_ceil(max) as usize;
        p.text(inner.x + 14, y, width, &"■".repeat(full), fg(p.t.accent));
    }
}

fn settings(app: &mut App, p: &mut Pen, area: Rect) {
    let inner = p.panel(area, "Ajustes", true);
    let rows = [
        ("Paleta", app.theme().name.to_owned(), "también con t"),
        (
            "Memoria para las nuevas",
            fmt::memory(app.defaults.max_memory_mb),
            "cada instancia tiene la suya, con e",
        ),
        (
            "Descargar Java de",
            app.java.provider.label().to_owned(),
            "se baja solo el que necesita cada versión",
        ),
        (
            "Usar el Java del sistema",
            if app.java.use_system { "Sí" } else { "No" }.to_owned(),
            "si su versión sirve",
        ),
    ];
    for (i, (key, value, hint)) in rows.iter().enumerate() {
        let y = inner.y + 1 + i as u16;
        let line = Rect::new(inner.x, y, inner.width, 1);
        app.hits.push((line, Hit::Row(i)));
        let sel = i == app.setting;
        let inv = p.row(line, sel);
        p.text(line.x + 2, y, 26, key, inv.unwrap_or(fg(p.t.muted)));
        let value = if sel {
            format!("‹ {value} ›")
        } else {
            format!("  {value}")
        };
        let x = line.x + 28;
        let end = p.text(
            x,
            y,
            line.right() - x - 1,
            &value,
            inv.unwrap_or(fg(p.t.text)),
        );
        let x = end.max(line.x + 62);
        let hint_style = inv.unwrap_or(fg(p.t.faint));
        p.text(x, y, (line.right() - 1).saturating_sub(x), hint, hint_style);
    }
    let y = inner.y + rows.len() as u16 + 2;
    p.text(inner.x + 2, y, 26, "Carpeta de datos", fg(p.t.faint));
    let root = app.ctx.paths.root().display().to_string();
    p.text(
        inner.x + 30,
        y,
        inner.width.saturating_sub(31),
        &root,
        fg(p.t.faint),
    );
    // Muestra de las paletas
    let mut x = inner.x + 30;
    for (i, t) in THEMES.iter().enumerate() {
        let mark = if i == app.theme { "■■" } else { "▪▪" };
        x = p.text(x, y + 2, 2, mark, fg(t.accent)) + 1;
        x = p.text(x, y + 2, 10, t.name, fg(p.t.faint)) + 2;
    }
}

fn mods(app: &mut App, p: &mut Pen, area: Rect) {
    let Some(m) = &app.mods else { return };
    let inner = p.panel(area, &m.name, true);
    let tabs = [
        (ContentKind::Mods, "Mods"),
        (ContentKind::ResourcePacks, "Resource packs"),
        (ContentKind::ShaderPacks, "Shaders"),
    ];
    let mut x = inner.x + 1;
    for (kind, label) in tabs {
        let on = kind == m.kind;
        let style = if on { bold(p.t.accent) } else { fg(p.t.faint) };
        x = p.text(x, inner.y, 20, label, style) + 3;
    }
    let on = m.items.iter().filter(|i| i.enabled).count();
    let count = format!("{on} activos de {}", m.items.len());
    p.right(inner.right() - 1, inner.y, &count, fg(p.t.faint));

    let list = Rect::new(
        inner.x,
        inner.y + 2,
        inner.width,
        inner.height.saturating_sub(5),
    );
    if m.items.is_empty() {
        let text = if m.loading {
            "Cargando…"
        } else {
            "No hay nada aquí."
        };
        p.text(list.x + 1, list.y, list.width - 1, text, fg(p.t.muted));
        return;
    }
    let from = offset(m.sel, m.items.len(), list.height);
    let mut hits = vec![];
    for ((i, item), y) in m
        .items
        .iter()
        .enumerate()
        .skip(from)
        .zip(list.y..list.bottom())
    {
        let line = Rect::new(list.x, y, list.width, 1);
        hits.push((line, Hit::Row(i)));
        let inv = p.row(line, i == m.sel);
        let (mark, color) = if item.enabled {
            ("●", p.t.accent)
        } else {
            ("○", p.t.faint)
        };
        p.text(line.x + 1, y, 1, mark, inv.unwrap_or(fg(color)));
        let size = fmt::size(item.size);
        let size_x = p.right(
            line.right() - 1,
            y,
            &format!("{size:>9}"),
            inv.unwrap_or(fg(p.t.faint)),
        );
        let half = line.x + line.width * 55 / 100;
        let color = if item.enabled { p.t.text } else { p.t.faint };
        let style = inv.unwrap_or(fg(color));
        p.text(line.x + 3, y, half - line.x - 4, &item.name, style);
        let update = m
            .updates
            .as_ref()
            .and_then(|u| u.get(&item.file_name)?.update.as_ref());
        let version = item.version.as_deref().unwrap_or("");
        let (text, style) = match update {
            Some(u) => (format!("↑ {}", u.version_number), fg(GOLD)),
            None => (version.to_owned(), fg(p.t.muted)),
        };
        p.text(
            half,
            y,
            size_x.saturating_sub(half + 1),
            &text,
            inv.unwrap_or(style),
        );
    }
    if let Some(item) = m.items.get(m.sel) {
        let y = inner.bottom() - 2;
        let about = item.description.as_deref().unwrap_or("");
        let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
        p.text(inner.x + 1, y, inner.width - 2, &about, fg(p.t.muted));
        let by = if item.authors.is_empty() {
            item.file_name.clone()
        } else {
            format!("{} · {}", item.authors.join(", "), item.file_name)
        };
        p.text(inner.x + 1, y + 1, inner.width - 2, &by, fg(p.t.faint));
    }
    app.hits.extend(hits);
}

fn new(app: &mut App, p: &mut Pen, area: Rect) {
    let Some(n) = &app.new else { return };
    let inner = p.panel(area, "Nueva instancia", true);
    let tabs = [
        (NewTab::Custom, "Personalizada"),
        (NewTab::Modrinth, "Modrinth"),
        (NewTab::Import, "Importar"),
    ];
    let mut x = inner.x + 1;
    for (tab, label) in tabs {
        let style = if tab == n.tab {
            bold(p.t.accent)
        } else {
            fg(p.t.faint)
        };
        x = p.text(x, inner.y, 20, label, style) + 3;
    }

    let (label, value, hint) = match n.tab {
        NewTab::Custom => (
            "Nombre",
            &n.name,
            "si lo dejas vacío, se pone el loader y la versión",
        ),
        NewTab::Modrinth => (
            "Buscar",
            &n.query,
            "escribe y pulsa Intro; vacío, los más populares",
        ),
        NewTab::Import => (
            "Archivo",
            &n.path,
            "ruta de un .mrpack, un .zip o una instancia de Prism",
        ),
    };
    let mut y = inner.y + 2;
    field(p, inner, y, label, value, hint, true);
    y += 1;
    let mut hits = vec![];
    let list_from = |y: u16| Rect::new(inner.x, y, inner.width, inner.bottom().saturating_sub(y));
    match n.tab {
        NewTab::Custom => {
            p.text(inner.x + 1, y, 10, "Loader", fg(p.t.faint));
            let mut x = inner.x + 11;
            for i in 0..=LOADERS.len() {
                let name = loader_label(i.checked_sub(1).map(|i| LOADERS[i]));
                let style = if i == n.loader {
                    Style::new().bg(p.t.accent).fg(p.t.accent_ink)
                } else {
                    fg(p.t.muted)
                };
                x = p.text(x, y, 14, &format!(" {name} "), style) + 1;
            }
            let list = list_from(y + 2);
            let versions = n.versions(app.manifest.as_ref());
            if versions.is_empty() {
                p.text(
                    list.x + 1,
                    list.y,
                    list.width - 1,
                    "Cargando versiones…",
                    fg(p.t.muted),
                );
            }
            let from = offset(n.sel, versions.len(), list.height);
            for ((i, v), y) in versions
                .iter()
                .enumerate()
                .skip(from)
                .zip(list.y..list.bottom())
            {
                let line = Rect::new(list.x, y, list.width, 1);
                hits.push((line, Hit::Row(i)));
                let inv = p.row(line, i == n.sel);
                p.text(line.x + 1, y, 24, &v.id, inv.unwrap_or(fg(p.t.text)));
                let date = v.release_time.get(..10).unwrap_or("");
                p.text(line.x + 26, y, 10, date, inv.unwrap_or(fg(p.t.faint)));
                let latest = app
                    .manifest
                    .as_ref()
                    .is_some_and(|m| m.latest.release == v.id);
                if latest {
                    p.text(
                        line.x + 38,
                        y,
                        10,
                        "la última",
                        inv.unwrap_or(fg(p.t.accent)),
                    );
                }
            }
        }
        NewTab::Modrinth => {
            let list = list_from(y + 1);
            if n.hits.is_empty() {
                let text = match n.searched {
                    None => "Buscando…",
                    Some(_) => "No hay modpacks que encajen.",
                };
                p.text(list.x + 1, list.y, list.width - 1, text, fg(p.t.muted));
            }
            // Dos líneas por modpack y una en blanco
            let fits = (list.height / 3).max(1);
            let from = offset(n.sel, n.hits.len(), fits);
            for ((i, h), k) in n.hits.iter().enumerate().skip(from).zip(0..fits) {
                let line = Rect::new(list.x, list.y + k * 3, list.width, 2).intersection(list);
                hits.push((line, Hit::Row(i)));
                let inv = p.row(line, i == n.sel);
                let info = format!("{} descargas", fmt::count(h.downloads));
                let right = line.right() - 1;
                let end = p.right(right, line.y, &info, inv.unwrap_or(fg(p.t.faint)));
                let title = inv.unwrap_or(fg(p.t.text)).add_modifier(Modifier::BOLD);
                let at = p.text(line.x + 1, line.y, end - line.x - 2, &h.title, title);
                let by = format!("de {}", h.author);
                let room = end.saturating_sub(at + 3);
                p.text(at + 2, line.y, room, &by, inv.unwrap_or(fg(p.t.faint)));
                if line.height > 1 {
                    let style = inv.unwrap_or(fg(p.t.muted));
                    p.text(
                        line.x + 1,
                        line.y + 1,
                        line.width - 2,
                        &h.description,
                        style,
                    );
                }
            }
        }
        NewTab::Import => {
            let list = list_from(y + 3);
            let title = if n.prism.is_empty() {
                "No se han encontrado instancias de Prism Launcher en este PC."
            } else {
                "Tus instancias de Prism Launcher (se copian, las originales no se tocan)"
            };
            p.text(list.x + 1, list.y - 2, list.width - 2, title, fg(p.t.faint));
            // Con una ruta escrita manda la ruta
            let sel = n.path.trim().is_empty().then_some(n.sel);
            let from = offset(n.sel, n.prism.len(), list.height);
            for ((i, it), y) in n
                .prism
                .iter()
                .enumerate()
                .skip(from)
                .zip(list.y..list.bottom())
            {
                let line = Rect::new(list.x, y, list.width, 1);
                hits.push((line, Hit::Row(i)));
                let inv = p.row(line, sel == Some(i));
                let loader = it.loader.as_deref().unwrap_or("Vanilla");
                let info = format!("{} {loader} · {} mods", it.minecraft, it.mods);
                let end = p.right(line.right() - 1, y, &info, inv.unwrap_or(fg(p.t.faint)));
                let style = inv.unwrap_or(fg(p.t.text));
                p.text(line.x + 1, y, end - line.x - 2, &it.name, style);
            }
        }
    }
    app.hits.extend(hits);
}

/// Campo de texto de una línea, con el cursor si es el activo.
fn field(p: &mut Pen, area: Rect, y: u16, label: &str, value: &str, hint: &str, on: bool) {
    p.text(area.x + 1, y, 10, label, fg(p.t.faint));
    let x = area.x + 12;
    let room = (area.right() - 2).saturating_sub(x);
    // Si no cabe se ve el final, que es donde se escribe
    let mut shown = value;
    while Span::raw(shown).width() >= usize::from(room) {
        let mut chars = shown.chars();
        chars.next();
        shown = chars.as_str();
    }
    let end = p.text(x, y, room, shown, fg(p.t.text));
    if on {
        p.text(end, y, 1, "█", fg(p.t.accent));
    }
    if value.is_empty() {
        p.text(end + 2, y, room.saturating_sub(2), hint, fg(p.t.faint));
    }
}

fn status_line(app: &App, p: &mut Pen, area: Rect) {
    let (x, right, y) = (area.x + 1, area.right() - 1, area.y);
    if let Some(toast) = &app.toast {
        let (mark, color) = if toast.error {
            ("✗", DANGER)
        } else {
            ("✓", p.t.accent)
        };
        p.text(x, y, 1, mark, fg(color));
        p.text(x + 2, y, right - x - 2, &toast.text, fg(color));
        return;
    }
    if let Some(job) = &app.job {
        let end = p.text(x, y, area.width / 2, &job.label, fg(p.t.text)) + 2;
        if job.total > 0 {
            p.bar(end, y, 24, job.done, job.total);
            let count = format!("{}/{}", job.done, job.total);
            p.text(end + 26, y, 16, &count, fg(p.t.faint));
        } else {
            p.text(end, y, 1, "…", fg(p.t.muted));
        }
        return;
    }
    let total: u64 = app.stats.all().values().map(|s| s.total_secs).sum();
    let played = format!("{} jugadas", fmt::duration(total));
    let end = if total >= 60 {
        p.right(right, y, &played, fg(p.t.faint))
    } else {
        right
    };
    match app.accounts.active() {
        Some(a) => {
            let at = p.text(x, y, 1, "●", fg(p.t.accent)) + 1;
            let at = p.text(at, y, 20, &a.username, fg(p.t.text)) + 1;
            let kind = if a.is_microsoft() {
                "Microsoft"
            } else {
                "sin conexión"
            };
            p.text(at, y, 14, kind, fg(p.t.faint));
        }
        None if app.loaded => {
            let text = "○ Sin cuenta: pulsa a para añadir la tuya";
            p.text(x, y, end.saturating_sub(x + 1), text, fg(WARN));
        }
        None => {}
    }
}

fn help_line(app: &App, p: &mut Pen, area: Rect) {
    let (x, right, y) = (area.x + 1, area.right() - 1, area.y);
    let typed = match &app.prompt {
        Prompt::Filter => Some(("/", app.filter.as_str())),
        Prompt::Command(c) => Some((":", c.as_str())),
        Prompt::None => None,
    };
    if let Some((mark, text)) = typed {
        let at = p.text(x, y, 1, mark, bold(p.t.accent));
        let at = p.text(at, y, right.saturating_sub(at + 1), text, fg(p.t.text));
        p.text(at, y, 1, "█", fg(p.t.accent));
        return;
    }
    let active = app.selected().is_some_and(|i| app.is_active(&i.id));
    let keys: &[(&str, &str)] = match app.screen {
        Screen::Instances if active => &[
            ("x", "cerrar el juego"),
            ("2", "registro"),
            ("m", "mods"),
            ("o", "carpeta"),
            ("/", "filtrar"),
            ("?", "ayuda"),
            ("q", "salir"),
        ],
        Screen::Instances => &[
            ("Intro", "jugar"),
            ("n", "nueva"),
            ("e", "editar"),
            ("m", "mods"),
            ("f", "favorita"),
            ("/", "filtrar"),
            ("a", "cuentas"),
            ("?", "ayuda"),
            ("q", "salir"),
        ],
        Screen::Log => &[
            ("↑↓", "moverse"),
            ("g", "principio"),
            ("G", "final"),
            ("Intro", "jugar"),
            ("x", "cerrar el juego"),
            ("Esc", "volver"),
        ],
        Screen::Stats => &[("Esc", "volver"), ("t", "paleta"), ("?", "ayuda")],
        Screen::Settings => &[("↑↓", "elegir"), ("←→", "cambiar"), ("Esc", "volver")],
        Screen::Mods => &[
            ("Espacio", "activar"),
            ("u", "buscar versiones"),
            ("U", "actualizar"),
            ("D", "borrar"),
            ("Tab", "sección"),
            ("o", "carpeta"),
            ("Esc", "volver"),
        ],
        Screen::New => match app.new.as_ref().map(|n| n.tab) {
            Some(NewTab::Modrinth) => &[
                ("Intro", "buscar o instalar"),
                ("↑↓", "elegir"),
                ("Tab", "sección"),
                ("Esc", "volver"),
            ],
            Some(NewTab::Import) => &[
                ("Intro", "importar"),
                ("↑↓", "elegir"),
                ("Tab", "sección"),
                ("Esc", "volver"),
            ],
            _ => &[
                ("Intro", "crear"),
                ("↑↓", "versión"),
                ("←→", "loader"),
                ("Ctrl+S", "snapshots"),
                ("Tab", "sección"),
                ("Esc", "volver"),
            ],
        },
    };
    p.keys(x, y, right, keys);
}

fn popup(app: &App, p: &mut Pen, area: Rect) {
    let Some(popup) = &app.popup else { return };
    let (title, w, h) = match popup {
        Popup::Help => ("Teclas", 66, 17),
        Popup::Confirm(..) => ("Confirmar", 56, 6),
        Popup::Edit(_) => ("Editar", 60, 7),
        Popup::Accounts(_) => ("Cuentas", 56, app.accounts.accounts.len().max(1) as u16 + 4),
        Popup::Offline(_) => ("Cuenta sin conexión", 56, 5),
        Popup::Login(_) => ("Entrar con Microsoft", 56, 8),
    };
    let area = area.centered(Constraint::Length(w), Constraint::Length(h));
    Clear.render(area, p.buf);
    p.buf.set_style(area, Style::new().bg(p.t.bg).fg(p.t.text));
    let inner = p.panel(area, title, true);
    let last = inner.bottom() - 1;
    let foot = (inner.x + 1, last, inner.right() - 1);
    match popup {
        Popup::Help => help(p, inner),
        Popup::Confirm(text, _) => {
            let body = Rect::new(inner.x + 1, inner.y, inner.width - 2, inner.height - 1);
            Paragraph::new(text.as_str())
                .wrap(Wrap { trim: true })
                .render(body, p.buf);
            p.keys(foot.0, foot.1, foot.2, &[("s", "sí"), ("n", "no")]);
        }
        Popup::Edit(f) => {
            field(p, inner, inner.y, "Nombre", &f.name, "", f.field == 0);
            field(
                p,
                inner,
                inner.y + 1,
                "Grupo",
                &f.group,
                "sin grupo",
                f.field == 1,
            );
            let y = inner.y + 2;
            p.text(inner.x + 1, y, 10, "Memoria", fg(p.t.faint));
            let mem = fmt::memory(f.settings.max_memory_mb);
            let (mem, style) = if f.field == 2 {
                (format!("‹ {mem} ›"), bold(p.t.accent))
            } else {
                (mem, fg(p.t.text))
            };
            p.text(inner.x + 12, y, 20, &mem, style);
            let keys = [
                ("Tab", "siguiente"),
                ("Intro", "guardar"),
                ("Esc", "cancelar"),
            ];
            p.keys(foot.0, foot.1, foot.2, &keys);
        }
        Popup::Accounts(sel) => {
            for (i, a) in app.accounts.accounts.iter().enumerate() {
                let line = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
                if line.y >= last {
                    break;
                }
                let inv = p.row(line, i == *sel);
                let on = app.accounts.active == Some(a.uuid);
                let (mark, color) = if on {
                    ("●", p.t.accent)
                } else {
                    ("○", p.t.faint)
                };
                p.text(line.x + 1, line.y, 1, mark, inv.unwrap_or(fg(color)));
                p.text(
                    line.x + 3,
                    line.y,
                    20,
                    &a.username,
                    inv.unwrap_or(fg(p.t.text)),
                );
                let kind = if a.is_microsoft() {
                    "Microsoft"
                } else {
                    "Sin conexión"
                };
                p.right(line.right() - 1, line.y, kind, inv.unwrap_or(fg(p.t.faint)));
            }
            let keys: &[_] = if app.accounts.accounts.is_empty() {
                p.text(
                    inner.x + 1,
                    inner.y,
                    50,
                    "Aún no hay ninguna.",
                    fg(p.t.muted),
                );
                &[("M", "Microsoft"), ("O", "sin conexión"), ("Esc", "cerrar")]
            } else {
                &[
                    ("Intro", "usar"),
                    ("M", "Microsoft"),
                    ("O", "sin conexión"),
                    ("D", "quitar"),
                ]
            };
            p.keys(foot.0, foot.1, foot.2, keys);
        }
        Popup::Offline(name) => {
            field(
                p,
                inner,
                inner.y,
                "Nombre",
                name,
                "de 3 a 16 letras, números o _",
                true,
            );
            let keys = [("Intro", "añadir"), ("Esc", "volver")];
            p.keys(foot.0, foot.1, foot.2, &keys);
        }
        Popup::Login(code) => {
            match code {
                None => {
                    p.text(
                        inner.x + 1,
                        inner.y,
                        50,
                        "Pidiendo un código…",
                        fg(p.t.muted),
                    );
                }
                Some(c) => {
                    let lines = [
                        Line::styled("Abre esta página en el navegador", fg(p.t.muted)),
                        Line::styled(c.verification_uri.as_str(), fg(p.t.text)),
                        Line::styled("y escribe este código", fg(p.t.muted)),
                        Line::styled(c.user_code.as_str(), bold(p.t.accent)),
                    ];
                    for (l, y) in lines.into_iter().zip(inner.y..last) {
                        l.render(Rect::new(inner.x + 1, y, inner.width - 2, 1), p.buf);
                    }
                }
            }
            p.keys(foot.0, foot.1, foot.2, &[("Esc", "cancelar")]);
        }
    }
}

fn help(p: &mut Pen, area: Rect) {
    const LEFT: [(&str, &str); 14] = [
        ("Intro", "jugar o plegar"),
        ("x", "cerrar el juego"),
        ("n", "nueva instancia"),
        ("e", "editar"),
        ("m", "mods, packs y shaders"),
        ("f", "favorita"),
        ("c", "duplicar"),
        ("o", "abrir la carpeta"),
        ("D", "borrar"),
        ("", ""),
        ("a", "cuentas"),
        ("t", "cambiar de paleta"),
        ("q", "salir"),
        ("", ""),
    ];
    const RIGHT: [(&str, &str); 14] = [
        ("j k ↑ ↓", "moverse"),
        ("h l ← →", "plegar y abrir"),
        ("g G", "principio y final"),
        ("1 2 3 4", "cambiar de pantalla"),
        ("/", "filtrar"),
        (":", "comandos"),
        ("", ""),
        (":jugar gtnh", ""),
        (":mods atm10", ""),
        (":ir survival", ""),
        (":nueva", ""),
        (":cuentas", ""),
        (":tema acero", ""),
        (":q", ""),
    ];
    let half = area.width / 2;
    for (col, (rows, key_w)) in [(LEFT, 7), (RIGHT, 9)].into_iter().enumerate() {
        let x = area.x + 1 + col as u16 * half;
        for ((key, label), y) in rows.iter().zip(area.y..area.bottom()) {
            let style = if label.is_empty() {
                fg(p.t.muted)
            } else {
                bold(p.t.accent)
            };
            p.text(x, y, 14, key, style);
            p.text(x + key_w, y, half - key_w - 1, label, fg(p.t.text));
        }
    }
}
