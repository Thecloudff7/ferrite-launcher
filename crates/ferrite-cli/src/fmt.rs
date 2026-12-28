//! Textos para personas: tiempos, tamaños y nombres.

use launcher_core::install::{Progress, Stage};
use launcher_core::instance::Instance;

use crate::ctx::{loader_kind, loader_label};

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// «Hoy», «Hace 3 días»... en periodos de 24 horas, como en la app.
pub fn ago(then: Option<u64>, now: u64) -> String {
    let Some(then) = then else {
        return "Sin jugar".into();
    };
    let secs = now.saturating_sub(then);
    match (secs / 60, secs / 3600, secs / 86400) {
        (0..=1, ..) => "Ahora mismo".into(),
        (m, 0, _) => format!("Hace {m} min"),
        (_, h, 0) => format!("Hace {h} h"),
        (.., 1) => "Ayer".into(),
        (.., d @ 2..=6) => format!("Hace {d} días"),
        (.., d @ 7..=29) => format!("Hace {} sem.", d / 7),
        (.., d @ 30..=364) => {
            format!("Hace {} meses", (d / 30).max(1)).replace(" 1 meses", " 1 mes")
        }
        (.., d) => format!("Hace {} años", d / 365).replace(" 1 años", " 1 año"),
    }
}

pub fn duration(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, 0) => "Nada aún".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

pub fn memory(mb: u32) -> String {
    if mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else {
        format!("{:.1} GB", f64::from(mb) / 1024.0).replace('.', ",")
    }
}

pub fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb < 1.0 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{mb:.1} MB").replace('.', ",")
    }
}

/// 1234567 -> «1,2 M».
pub fn count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{} mil", n / 1000),
        _ => format!("{:.1} M", n as f64 / 1e6).replace('.', ","),
    }
}

/// «NeoForge 21.1.268», o «Vanilla».
pub fn loader(inst: &Instance) -> String {
    let version = match (&inst.loader, &inst.custom) {
        (Some(l), _) => Some(l.version.as_str()),
        (None, Some(c)) => c.loader_version.as_deref(),
        _ => None,
    };
    let label = loader_label(loader_kind(inst));
    version.map_or(label.into(), |v| format!("{label} {v}"))
}

pub fn stage(p: &Progress) -> &'static str {
    match p.stage {
        Stage::Version => "Versión",
        Stage::Libraries => "Librerías",
        Stage::Natives => "Nativos",
        Stage::Assets => "Recursos",
        Stage::Java => "Java",
        Stage::Loader => "Loader",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times() {
        let day = 86400;
        let at = |secs| ago(Some(1000 * day - secs), 1000 * day);
        assert_eq!(ago(None, 5), "Sin jugar");
        assert_eq!(at(30), "Ahora mismo");
        assert_eq!(at(600), "Hace 10 min");
        assert_eq!(at(7200), "Hace 2 h");
        assert_eq!(at(day), "Ayer");
        assert_eq!(at(5 * day), "Hace 5 días");
        assert_eq!(at(8 * day), "Hace 1 sem.");
        assert_eq!(at(31 * day), "Hace 1 mes");
        assert_eq!(at(330 * day), "Hace 11 meses");
        assert_eq!(at(400 * day), "Hace 1 año");
    }

    #[test]
    fn amounts() {
        assert_eq!(duration(59), "Nada aún");
        assert_eq!(duration(3600 * 2 + 300), "2 h 5 min");
        assert_eq!(memory(4096), "4 GB");
        assert_eq!(memory(1536), "1,5 GB");
        assert_eq!(size(100), "1 KB");
        assert_eq!(count(1_250_000), "1,2 M");
    }
}
