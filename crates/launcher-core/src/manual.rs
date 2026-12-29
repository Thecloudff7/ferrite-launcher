//! Mods que hay que descargar a mano desde la web de CurseForge (su autor no deja que los
//! launchers los descarguen).
//!
//! La página la abre la app; aquí se decide a qué mod corresponde cada archivo descargado
//! y se deja en su carpeta de la instancia.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use crate::curseforge::BlockedFile;
use crate::download::sha1_file;
use crate::modrinth::safe_join;
use crate::{Error, Result};

/// Páginas que se pueden tener abiertas a la vez.
pub const MAX_PAGES: usize = 4;

const FOLDERS: [&str; 4] = ["mods", "resourcepacks", "shaderpacks", "saves"];

fn is_https_in(url: &reqwest::Url, domain: &str) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .and_then(|h| h.strip_suffix(domain))
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
}

/// Solo se abren páginas de CurseForge dentro de la app.
pub fn is_curseforge_url(url: &reqwest::Url) -> bool {
    is_https_in(url, "curseforge.com")
}

/// Página de CurseForge o archivo de su servidor de descargas.
pub fn is_curseforge_link(url: &reqwest::Url) -> bool {
    is_curseforge_url(url) || is_https_in(url, "forgecdn.net")
}

/// Qué mod está en cada página abierta y cuáles esperan turno.
#[derive(Debug)]
pub struct Queue {
    pages: [Option<BlockedFile>; MAX_PAGES],
    waiting: VecDeque<BlockedFile>,
    limit: usize,
    total: usize,
}

impl Queue {
    pub fn new() -> Self {
        Self {
            pages: Default::default(),
            waiting: VecDeque::new(),
            limit: 1,
            total: 0,
        }
    }

    /// Pone `files` los primeros y ocupa las páginas libres hasta `limit`. Uno suelto se abre
    /// ya, aunque para eso otro tenga que volver a esperar. Devuelve las páginas que cambian.
    pub fn add(&mut self, files: Vec<BlockedFile>, limit: usize) -> Vec<usize> {
        self.limit = limit.clamp(1, MAX_PAGES);
        let single = files.len() == 1 && self.page_of(&files[0].file_name).is_none();
        for f in files.into_iter().rev() {
            if self.page_of(&f.file_name).is_some() {
                continue;
            }
            let before = self.waiting.len();
            self.waiting.retain(|w| w.file_name != f.file_name);
            if self.waiting.len() == before {
                self.total += 1;
            }
            self.waiting.push_front(f);
        }
        let mut changed = Vec::new();
        for i in 0..MAX_PAGES {
            if self.pages[i].is_none() && self.fill(i) {
                changed.push(i);
            }
        }
        if single
            && changed.is_empty()
            && let Some(next) = self.waiting.pop_front()
        {
            // Todas ocupadas: deja su sitio el de la primera
            let i = self.pages.iter().position(Option::is_some).unwrap_or(0);
            if let Some(old) = self.pages[i].replace(next) {
                self.waiting.push_front(old);
            }
            changed.push(i);
        }
        changed
    }

    fn open_pages(&self) -> usize {
        self.pages.iter().flatten().count()
    }

    fn fill(&mut self, page: usize) -> bool {
        if self.open_pages() < self.limit {
            self.pages[page] = self.waiting.pop_front();
        }
        self.pages[page].is_some()
    }

    fn page_of(&self, file_name: &str) -> Option<usize> {
        self.pages
            .iter()
            .position(|p| p.as_ref().is_some_and(|f| f.file_name == file_name))
    }

    /// Ya está en la instancia. Si estaba abierto, su página pasa al siguiente (o se queda
    /// vacía) y se devuelve cuál es.
    pub fn finished(&mut self, file_name: &str) -> Option<usize> {
        self.waiting.retain(|f| f.file_name != file_name);
        let page = self.page_of(file_name)?;
        self.pages[page] = None;
        self.fill(page);
        Some(page)
    }

    /// Se ha cerrado la página: ese mod se deja para otro momento.
    pub fn close(&mut self, page: usize) -> Option<BlockedFile> {
        self.pages.get_mut(page)?.take()
    }

    pub fn page(&self, page: usize) -> Option<&BlockedFile> {
        self.pages.get(page)?.as_ref()
    }

    pub fn pending(&self) -> Vec<BlockedFile> {
        self.pages
            .iter()
            .flatten()
            .chain(&self.waiting)
            .cloned()
            .collect()
    }

    /// Sin páginas abiertas no queda nadie que siga con los que esperan.
    pub fn is_over(&self) -> bool {
        self.open_pages() == 0
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Cuántos se han abierto ya y cuántos son.
    pub fn progress(&self) -> (usize, usize) {
        (self.total - self.waiting.len(), self.total)
    }
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

fn extension(name: &str) -> Option<String> {
    let ext = Path::new(name).extension()?.to_str()?;
    Some(ext.to_ascii_lowercase())
}

/// ¿Puede ser uno de los que faltan? Descarta lo que intente bajar un anuncio.
pub fn is_expected_type(name: &str, pending: &[BlockedFile]) -> bool {
    let ext = extension(name);
    ext.is_some() && pending.iter().any(|f| extension(&f.file_name) == ext)
}

/// `mod (1).jar` -> `mod.jar`: el navegador añade un número si el nombre ya existe.
fn without_counter(name: &str) -> String {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let stem = match stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => stem,
    };
    format!("{stem}.{ext}").to_lowercase()
}

/// A qué mod pendiente corresponde un archivo: por su sha1 o, si CurseForge no lo da, por
/// el nombre.
fn find<'a>(sha1: &str, name: &str, pending: &'a [BlockedFile]) -> Option<&'a BlockedFile> {
    pending.iter().find(|f| match &f.sha1 {
        Some(expected) => expected.eq_ignore_ascii_case(sha1),
        None => without_counter(name) == without_counter(&f.file_name),
    })
}

fn target(game_dir: &Path, file: &BlockedFile) -> Result<PathBuf> {
    FOLDERS
        .contains(&file.folder.as_str())
        .then(|| safe_join(&game_dir.join(&file.folder), &file.file_name))
        .flatten()
        .ok_or_else(|| Error::Other(format!("ruta no válida: {}", file.file_name)))
}

/// `true` si el mod ya está en la instancia. Hace E/S bloqueante.
pub fn is_installed(game_dir: &Path, file: &BlockedFile) -> bool {
    let Ok(path) = target(game_dir, file) else {
        return false;
    };
    match &file.sha1 {
        Some(expected) => sha1_file(&path).is_ok_and(|got| expected.eq_ignore_ascii_case(&got)),
        None => path.is_file(),
    }
}

/// Deja un archivo descargado en la instancia. `name` es el nombre con el que lo ofrecía la
/// web. Devuelve el mod al que corresponde, o `None` si no es ninguno de los que faltan.
/// Hace E/S bloqueante.
pub fn install(
    game_dir: &Path,
    downloaded: &Path,
    name: &str,
    pending: &[BlockedFile],
) -> Result<Option<BlockedFile>> {
    let sha1 = sha1_file(downloaded)?;
    let Some(file) = find(&sha1, name, pending) else {
        return Ok(None);
    };
    let dest = target(game_dir, file)?;
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    // La carpeta de la instancia puede ser un enlace a otro disco
    if fs::rename(downloaded, &dest).is_err() {
        fs::copy(downloaded, &dest)?;
    }
    Ok(Some(file.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::sha1_hex;

    fn blocked(file_name: &str, sha1: Option<&[u8]>) -> BlockedFile {
        BlockedFile {
            name: file_name.into(),
            file_name: file_name.into(),
            url: String::new(),
            download_url: String::new(),
            folder: "mods".into(),
            sha1: sha1.map(sha1_hex),
        }
    }

    fn files(names: &[&str]) -> Vec<BlockedFile> {
        names.iter().map(|n| blocked(n, None)).collect()
    }

    fn open(q: &Queue) -> Vec<&str> {
        (0..MAX_PAGES)
            .map(|i| q.page(i).map_or("-", |f| f.file_name.as_str()))
            .collect()
    }

    #[test]
    fn keeps_up_to_the_limit_open() {
        let mut q = Queue::new();
        assert_eq!(q.add(files(&["a", "b", "c", "d"]), 2), [0, 1]);
        assert_eq!(open(&q), ["a", "b", "-", "-"]);
        assert_eq!(q.progress(), (2, 4));
        // Cada página sigue por su cuenta
        assert_eq!(q.finished("b"), Some(1));
        assert_eq!(open(&q), ["a", "c", "-", "-"]);
        // Llegó uno que esperaba: las páginas abiertas no cambian
        assert_eq!(q.finished("d"), None);
        assert_eq!(q.finished("c"), Some(1));
        assert_eq!(open(&q), ["a", "-", "-", "-"]);
        assert!(!q.is_over());
        assert_eq!(q.finished("a"), Some(0));
        assert!(q.is_over());
        assert!(q.pending().is_empty());
    }

    #[test]
    fn limit_stays_in_range() {
        let names = ["a", "b", "c", "d", "e", "f"];
        assert_eq!(Queue::new().add(files(&names), 99).len(), MAX_PAGES);
        assert_eq!(Queue::new().add(files(&names), 0).len(), 1);
    }

    #[test]
    fn a_single_file_opens_right_away() {
        let mut q = Queue::new();
        q.add(files(&["a", "b", "c"]), 1);
        assert_eq!(q.add(files(&["c"]), 1), [0]);
        assert_eq!(open(&q)[0], "c");
        assert_eq!(q.progress().1, 3);
        // El que estaba abierto vuelve el primero
        q.finished("c");
        assert_eq!(open(&q)[0], "a");
        // Si ya está abierto, no se toca nada
        assert!(q.add(files(&["a"]), 1).is_empty());
        assert_eq!(open(&q)[0], "a");
    }

    #[test]
    fn closing_a_page_skips_its_mod() {
        let mut q = Queue::new();
        q.add(files(&["a", "b", "c"]), 2);
        assert_eq!(q.close(0).unwrap().file_name, "a");
        assert!(!q.is_over());
        q.finished("b");
        assert_eq!(open(&q), ["-", "c", "-", "-"]);
        q.close(1);
        assert!(q.is_over());
    }

    #[test]
    fn installs_the_file_that_matches() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("game");
        let pending = [blocked("a.jar", Some(b"A")), blocked("b.jar", Some(b"B"))];
        let got = tmp.path().join("descarga");
        fs::write(&got, b"B").unwrap();
        assert!(!is_installed(&game, &pending[1]));
        // Manda el contenido, no el nombre
        let file = install(&game, &got, "a.jar", &pending).unwrap().unwrap();
        assert_eq!(file.file_name, "b.jar");
        assert_eq!(fs::read(game.join("mods/b.jar")).unwrap(), b"B");
        assert!(!got.exists());
        assert!(is_installed(&game, &pending[1]));
        assert!(!is_installed(&game, &pending[0]));
    }

    #[test]
    fn rejects_another_version() {
        let tmp = tempfile::tempdir().unwrap();
        let got = tmp.path().join("descarga");
        fs::write(&got, b"otra").unwrap();
        let pending = [blocked("a.jar", Some(b"A"))];
        let res = install(tmp.path(), &got, "a.jar", &pending).unwrap();
        assert!(res.is_none());
        assert!(!tmp.path().join("mods").exists());
    }

    #[test]
    fn without_hash_goes_by_name() {
        let pending = [blocked("Mod-1.0.jar", None)];
        assert!(find("x", "mod-1.0 (2).jar", &pending).is_some());
        assert!(find("x", "mod-1.1.jar", &pending).is_none());
    }

    #[test]
    fn never_leaves_the_instance() {
        let game = Path::new("/game");
        let mut f = blocked("../../x.jar", None);
        assert!(target(game, &f).is_err());
        f.file_name = "x.jar".into();
        assert!(target(game, &f).is_ok());
        f.folder = "../otra".into();
        assert!(target(game, &f).is_err());
    }

    #[test]
    fn ignores_other_downloads() {
        let pending = [blocked("a.jar", None)];
        assert!(is_expected_type("A.JAR", &pending));
        assert!(!is_expected_type("setup.exe", &pending));
        assert!(!is_expected_type("jar", &pending));
    }

    #[test]
    fn only_curseforge_pages() {
        let ok = |u: &str| is_curseforge_url(&u.parse().unwrap());
        assert!(ok(
            "https://www.curseforge.com/minecraft/mc-mods/x/download/1"
        ));
        assert!(!ok("http://www.curseforge.com/x"));
        assert!(!ok("https://notcurseforge.com/x"));
        assert!(!ok("https://curseforge.com.evil.net/x"));
        let link = |u: &str| is_curseforge_link(&u.parse().unwrap());
        assert!(link("https://mediafilez.forgecdn.net/files/1/2/a.jar"));
        assert!(!ok("https://mediafilez.forgecdn.net/files/1/2/a.jar"));
        assert!(!link("https://evilforgecdn.net/a.jar"));
    }
}
