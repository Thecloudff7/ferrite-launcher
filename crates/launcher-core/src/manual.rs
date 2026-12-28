//! Mods que hay que descargar a mano desde la web de CurseForge (su autor no deja que los
//! launchers los descarguen).
//!
//! La página la abre la app; aquí se decide a qué mod corresponde cada archivo descargado
//! y se deja en su carpeta de la instancia.

use std::fs;
use std::path::{Path, PathBuf};

use crate::curseforge::BlockedFile;
use crate::download::sha1_file;
use crate::modrinth::safe_join;
use crate::{Error, Result};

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
