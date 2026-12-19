//! Copias comprimidas de los mundos y la configuración de una instancia.
//!
//! El zip guarda las rutas tal cual están dentro de `.minecraft` (`saves/Mi mundo/level.dat`,
//! `config/sodium.json`, `options.txt`...) y un `backup.json` con los datos de la copia.
//! No depende del proveedor: el mismo archivo se sube a Drive, OneDrive o Dropbox.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Error, Result};

/// Nombre del manifiesto dentro del zip.
pub const MANIFEST: &str = "backup.json";

/// Archivos sueltos de configuración que se guardan con "configuración".
const CONFIG_FILES: &[&str] = &[
    "options.txt",
    "optionsof.txt",
    "optionsshaders.txt",
    "servers.dat",
];
/// Carpetas de configuración (las de los mods).
const CONFIG_DIRS: &[&str] = &["config", "defaultconfigs"];

/// Qué entra en la copia.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupScope {
    /// Carpetas dentro de `saves/`.
    #[serde(default)]
    pub worlds: Vec<String>,
    /// Ajustes del juego, servidores y configuración de los mods.
    #[serde(default)]
    pub configs: bool,
}

impl BackupScope {
    pub fn is_empty(&self) -> bool {
        self.worlds.is_empty() && !self.configs
    }
}

/// Datos de la copia. Van dentro del zip y como descripción del archivo en la nube,
/// para poder listar sin descargar nada.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupMeta {
    /// `Instance::cloud_key()`: la misma clave que usa la cuenta del launcher, así
    /// las copias aparecen junto a la instancia cuando se instala en otro PC.
    pub instance_key: String,
    pub instance_name: String,
    /// Versión de Minecraft.
    pub version: String,
    /// "Fabric 0.16.5", "Vanilla"... solo para mostrar.
    #[serde(default)]
    pub loader: Option<String>,
    #[serde(default)]
    pub worlds: Vec<String>,
    #[serde(default)]
    pub configs: bool,
    /// Segundos UNIX.
    pub created_at: u64,
    /// Tamaño sin comprimir.
    #[serde(default)]
    pub raw_size: u64,
}

/// Un mundo de la instancia.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WorldInfo {
    /// Nombre de la carpeta en `saves/`.
    pub folder: String,
    pub size: u64,
    /// Segundos UNIX de la última partida (fecha de `level.dat`).
    pub modified: u64,
}

/// Mundos de `saves/`: carpetas con `level.dat`, del más reciente al más antiguo.
pub fn list_worlds(game_dir: &Path) -> Result<Vec<WorldInfo>> {
    let saves = game_dir.join("saves");
    let entries = match fs::read_dir(&saves) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut out = vec![];
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let level = path.join("level.dat");
        let Ok(meta) = fs::metadata(&level) else {
            continue;
        };
        let Some(folder) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        out.push(WorldInfo {
            folder,
            size: dir_size(&path),
            modified: unix(meta.modified().ok()),
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.folder.cmp(&b.folder)));
    Ok(out)
}

fn unix(t: Option<std::time::SystemTime>) -> u64 {
    t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(t) if t.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

/// Archivos que entran en la copia, como (ruta relativa con `/`, ruta absoluta, tamaño).
fn collect(game_dir: &Path, scope: &BackupScope) -> Result<Vec<(String, PathBuf, u64)>> {
    let mut files = vec![];
    for world in &scope.worlds {
        let dir = game_dir.join("saves").join(safe_name(world)?);
        if !dir.join("level.dat").is_file() {
            return Err(Error::Other(format!("el mundo «{world}» no existe")));
        }
        walk(game_dir, &dir, &mut files)?;
    }
    if scope.configs {
        for name in CONFIG_FILES {
            let p = game_dir.join(name);
            if let Ok(m) = fs::metadata(&p)
                && m.is_file()
            {
                files.push(((*name).to_owned(), p, m.len()));
            }
        }
        for name in CONFIG_DIRS {
            let dir = game_dir.join(name);
            if dir.is_dir() {
                walk(game_dir, &dir, &mut files)?;
            }
        }
    }
    Ok(files)
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, u64)>) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let t = e.file_type()?;
        if t.is_dir() {
            walk(base, &path, out)?;
        } else if t.is_file() {
            // El juego lo bloquea mientras está abierto y no sirve para nada en la copia.
            if e.file_name() == "session.lock" {
                continue;
            }
            let rel = path
                .strip_prefix(base)
                .map_err(|_| Error::Other("ruta fuera de la instancia".into()))?;
            let rel: Vec<_> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            out.push((rel.join("/"), path, e.metadata()?.len()));
        }
    }
    Ok(())
}

/// Un nombre de carpeta, sin separadores ni `..`.
fn safe_name(name: &str) -> Result<&str> {
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && !name.contains('\0');
    ok.then_some(name)
        .ok_or_else(|| Error::Other(format!("nombre de mundo no válido: {name}")))
}

/// Comprime la copia en `dest`. `progress(hechos, total)` cuenta bytes sin comprimir.
/// Bloquea: llamar desde `spawn_blocking`.
pub fn create(
    game_dir: &Path,
    scope: &BackupScope,
    meta: &mut BackupMeta,
    dest: &Path,
    progress: &dyn Fn(u64, u64),
) -> Result<u64> {
    if scope.is_empty() {
        return Err(Error::Other(
            "elige al menos un mundo o la configuración".into(),
        ));
    }
    let files = collect(game_dir, scope)?;
    let total: u64 = files.iter().map(|f| f.2).sum();
    meta.worlds = scope.worlds.clone();
    meta.configs = scope.configs;
    meta.raw_size = total;

    let mut zip = ZipWriter::new(BufWriter::new(File::create(dest)?));
    let deflate = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(false);
    zip.start_file(MANIFEST, deflate)?;
    zip.write_all(&serde_json::to_vec_pretty(meta)?)?;

    let mut done = 0;
    let mut buf = vec![0; 256 * 1024];
    progress(0, total);
    for (rel, path, size) in files {
        // Las regiones ya van comprimidas: guardarlas tal cual es igual de pequeño y más rápido.
        let stored = rel.ends_with(".mca") || rel.ends_with(".mcc");
        let opts = SimpleFileOptions::default()
            .compression_method(if stored {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            })
            .large_file(size >= u32::MAX as u64);
        zip.start_file(rel, opts)?;
        let mut f = File::open(&path)?;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            zip.write_all(&buf[..n])?;
            done += n as u64;
            progress(done.min(total), total);
        }
    }
    zip.finish()?.flush()?;
    Ok(fs::metadata(dest)?.len())
}

/// Lee el manifiesto de un zip de copia.
pub fn read_meta(zip_path: &Path) -> Result<BackupMeta> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(zip_path)?))?;
    let mut f = zip
        .by_name(MANIFEST)
        .map_err(|_| Error::Other("el archivo no es una copia del launcher".into()))?;
    let mut s = String::new();
    f.read_to_string(&mut s)?;
    Ok(serde_json::from_str(&s)?)
}

/// Lo que hizo la restauración.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct RestoreReport {
    pub worlds: Vec<String>,
    pub configs: bool,
    /// Mundos que ya había en este PC y se han apartado con otro nombre: (antes, ahora).
    pub kept_local: Vec<(String, String)>,
}

/// Ruta de destino de una entrada del zip, o `None` si no es algo que se restaura.
fn target(name: &str) -> Option<(PathBuf, Option<String>)> {
    let path = Path::new(name);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let parts: Vec<&str> = name.split('/').collect();
    match parts.as_slice() {
        ["saves", world, _, ..] if safe_name(world).is_ok() => {
            Some((path.to_path_buf(), Some((*world).to_owned())))
        }
        [file] if CONFIG_FILES.contains(file) => Some((path.to_path_buf(), None)),
        [dir, _, ..] if CONFIG_DIRS.contains(dir) => Some((path.to_path_buf(), None)),
        _ => None,
    }
}

/// Descomprime la copia en la instancia. Si un mundo ya existe, el de este PC se
/// renombra a «Nombre (antes de restaurar N)» en vez de mezclarlo o borrarlo.
/// La configuración se sobrescribe. Bloquea: llamar desde `spawn_blocking`.
pub fn restore(
    zip_path: &Path,
    game_dir: &Path,
    progress: &dyn Fn(u64, u64),
) -> Result<RestoreReport> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(zip_path)?))?;
    if zip.by_name(MANIFEST).is_err() {
        return Err(Error::Other(
            "el archivo no es una copia del launcher".into(),
        ));
    }

    // Primera pasada: qué hay dentro.
    let mut worlds: Vec<String> = vec![];
    let mut configs = false;
    let mut total = 0;
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i)?;
        if f.is_dir() {
            continue;
        }
        if let Some((_, world)) = target(f.name()) {
            total += f.size();
            match world {
                Some(w) if !worlds.contains(&w) => worlds.push(w),
                Some(_) => {}
                None => configs = true,
            }
        }
    }

    // Apartar los mundos que ya existen.
    let saves = game_dir.join("saves");
    let mut kept_local = vec![];
    for w in &worlds {
        let dir = saves.join(w);
        if dir.exists() {
            let mut n = 1;
            let new = loop {
                let candidate = format!("{w} (antes de restaurar {n})");
                if !saves.join(&candidate).exists() {
                    break candidate;
                }
                n += 1;
            };
            fs::rename(&dir, saves.join(&new))?;
            kept_local.push((w.clone(), new));
        }
    }

    let mut done = 0;
    progress(0, total);
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let Some((rel, _)) = target(f.name()) else {
            continue;
        };
        let dest = game_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(&dest)?);
        done += io::copy(&mut f, &mut out)?;
        out.flush()?;
        progress(done.min(total), total);
    }
    Ok(RestoreReport {
        worlds,
        configs,
        kept_local,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(game: &Path, name: &str, content: &str) {
        let dir = game.join("saves").join(name);
        fs::create_dir_all(dir.join("region")).unwrap();
        fs::write(dir.join("level.dat"), content).unwrap();
        fs::write(dir.join("region/r.0.0.mca"), vec![7u8; 5000]).unwrap();
        fs::write(dir.join("session.lock"), "x").unwrap();
    }

    fn meta() -> BackupMeta {
        BackupMeta {
            instance_key: "pack".into(),
            instance_name: "Pack".into(),
            version: "1.21.1".into(),
            loader: None,
            worlds: vec![],
            configs: false,
            created_at: 1,
            raw_size: 0,
        }
    }

    #[test]
    fn lists_only_real_worlds() {
        let tmp = tempfile::tempdir().unwrap();
        world(tmp.path(), "Survival", "a");
        fs::create_dir_all(tmp.path().join("saves/vacía")).unwrap();
        let w = list_worlds(tmp.path()).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].folder, "Survival");
        assert!(w[0].size >= 5000);
        assert!(list_worlds(&tmp.path().join("nada")).unwrap().is_empty());
    }

    #[test]
    fn roundtrip_keeps_local_world() {
        let src = tempfile::tempdir().unwrap();
        world(src.path(), "Survival", "remoto");
        world(src.path(), "Creativo", "c");
        fs::create_dir_all(src.path().join("config")).unwrap();
        fs::write(src.path().join("config/sodium.json"), "{}").unwrap();
        fs::write(src.path().join("options.txt"), "fov:90").unwrap();
        fs::create_dir_all(src.path().join("mods")).unwrap();
        fs::write(src.path().join("mods/a.jar"), "jar").unwrap();

        let out = tempfile::tempdir().unwrap();
        let zip_path = out.path().join("copia.zip");
        let scope = BackupScope {
            worlds: vec!["Survival".into()],
            configs: true,
        };
        let mut m = meta();
        let size = create(src.path(), &scope, &mut m, &zip_path, &|_, _| {}).unwrap();
        assert!(size > 0);
        assert_eq!(m.worlds, vec!["Survival".to_string()]);
        assert!(m.configs && m.raw_size > 5000);
        assert_eq!(read_meta(&zip_path).unwrap(), m);

        let dst = tempfile::tempdir().unwrap();
        world(dst.path(), "Survival", "local");
        let report = restore(&zip_path, dst.path(), &|_, _| {}).unwrap();
        assert_eq!(report.worlds, vec!["Survival".to_string()]);
        assert!(report.configs);
        assert_eq!(
            report.kept_local,
            vec![("Survival".into(), "Survival (antes de restaurar 1)".into())]
        );
        let saves = dst.path().join("saves");
        assert_eq!(
            fs::read_to_string(saves.join("Survival/level.dat")).unwrap(),
            "remoto"
        );
        assert_eq!(
            fs::read_to_string(saves.join("Survival (antes de restaurar 1)/level.dat")).unwrap(),
            "local"
        );
        assert!(!saves.join("Survival/session.lock").exists());
        assert!(!saves.join("Creativo").exists());
        assert_eq!(
            fs::read_to_string(dst.path().join("options.txt")).unwrap(),
            "fov:90"
        );
        assert!(dst.path().join("config/sodium.json").is_file());
        assert!(!dst.path().join("mods").exists());
    }

    #[test]
    fn rejects_bad_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("x.zip");
        let mut m = meta();
        assert!(
            create(
                tmp.path(),
                &BackupScope::default(),
                &mut m,
                &dest,
                &|_, _| {}
            )
            .is_err()
        );
        let bad = BackupScope {
            worlds: vec!["../fuera".into()],
            configs: false,
        };
        assert!(create(tmp.path(), &bad, &mut m, &dest, &|_, _| {}).is_err());
    }

    #[test]
    fn only_known_paths_are_restored() {
        assert!(target("saves/Mundo/level.dat").is_some());
        assert!(target("config/a/b.toml").is_some());
        assert!(target("options.txt").is_some());
        assert!(target("backup.json").is_none());
        assert!(target("mods/x.jar").is_none());
        assert!(target("saves/../../x").is_none());
        assert!(target("/etc/passwd").is_none());
        assert!(target("saves/..").is_none());
    }
}
