//! Contenido de una instancia: mods, resource packs y shaders.
//!
//! Cada tipo vive en su carpeta dentro de `.minecraft` (`mods/`, `resourcepacks/`,
//! `shaderpacks/`). Igual que Prism, un archivo desactivado lleva el sufijo `.disabled`
//! (`sodium.jar.disabled`): el juego lo ignora y basta renombrarlo para recuperarlo.
//!
//! Los metadatos (nombre, versión, autores, icono) se leen del propio archivo:
//! `fabric.mod.json`, `quilt.mod.json`, `META-INF/mods.toml`, `META-INF/neoforge.mods.toml`,
//! `mcmod.info` o `pack.mcmeta`. Las actualizaciones se buscan en Modrinth por el sha1.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::download;
use crate::loader::LoaderKind;
use crate::modrinth::{ProjectVersion, VersionFile};
use crate::{Error, Result};

const API: &str = "https://api.modrinth.com/v2";
const DISABLED: &str = ".disabled";
/// Iconos más grandes no se incrustan: la lista tiene que cargar rápido.
const MAX_ICON_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentKind {
    Mods,
    ResourcePacks,
    ShaderPacks,
}

impl ContentKind {
    pub fn folder(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::ResourcePacks => "resourcepacks",
            Self::ShaderPacks => "shaderpacks",
        }
    }

    pub fn dir(self, game_dir: &Path) -> PathBuf {
        game_dir.join(self.folder())
    }

    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Mods => &["jar", "zip", "litemod"],
            Self::ResourcePacks | Self::ShaderPacks => &["zip"],
        }
    }

    /// Las carpetas cuentan como resource/shader packs, no como mods.
    fn accepts_dirs(self) -> bool {
        !matches!(self, Self::Mods)
    }
}

/// Un archivo (o carpeta) de mods, resource packs o shaders.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ContentItem {
    /// Nombre real en disco, con `.disabled` si lo tiene. Es su identificador.
    pub file_name: String,
    pub enabled: bool,
    /// Nombre para mostrar: el de los metadatos o, si no hay, el del archivo.
    pub name: String,
    pub mod_id: Option<String>,
    pub version: Option<String>,
    pub authors: Vec<String>,
    pub description: Option<String>,
    /// `data:image/png;base64,...`
    pub icon: Option<String>,
    pub size: u64,
    /// Segundos UNIX.
    pub modified: u64,
    pub is_dir: bool,
}

/// Lo que Modrinth sabe de un archivo local.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteInfo {
    pub file_name: String,
    pub project_id: String,
    pub slug: Option<String>,
    pub title: Option<String>,
    pub icon_url: Option<String>,
    /// Versión instalada según Modrinth.
    pub current: Option<String>,
    /// Versión más nueva compatible con la instancia, si la hay.
    pub update: Option<UpdateInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version_id: String,
    pub version_number: String,
    pub date_published: String,
    pub file: VersionFile,
}

/// Loaders que se piden a Modrinth para un tipo de contenido.
pub fn modrinth_loaders(kind: ContentKind, loader: Option<LoaderKind>) -> Vec<&'static str> {
    match kind {
        ContentKind::ResourcePacks => vec!["minecraft"],
        ContentKind::ShaderPacks => vec!["iris", "optifine", "canvas", "vanilla"],
        ContentKind::Mods => match loader {
            Some(LoaderKind::Fabric) => vec!["fabric"],
            // Quilt carga mods de Fabric
            Some(LoaderKind::Quilt) => vec!["quilt", "fabric"],
            Some(LoaderKind::Forge) => vec!["forge"],
            Some(LoaderKind::NeoForge) => vec!["neoforge"],
            None => vec![],
        },
    }
}

/// Nombre de archivo sin rutas ni trucos: lo que manda la interfaz no se usa tal cual.
fn checked_name(name: &str) -> Result<&str> {
    let bad = name.is_empty()
        || name.starts_with('.')
        || name.contains(['/', '\\', '\0'])
        || name.contains("..");
    if bad {
        return Err(Error::Other(format!("nombre de archivo no válido: {name}")));
    }
    Ok(name)
}

fn base_name(file_name: &str) -> &str {
    file_name.strip_suffix(DISABLED).unwrap_or(file_name)
}

fn is_content(kind: ContentKind, base: &str, is_dir: bool) -> bool {
    if base.starts_with('.') {
        return false;
    }
    if is_dir {
        return kind.accepts_dirs();
    }
    let ext = Path::new(base)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    ext.is_some_and(|e| kind.extensions().contains(&e.as_str()))
}

fn secs(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Lista el contenido de la carpeta, ordenado por nombre. Hace E/S bloqueante.
pub fn list(game_dir: &Path, kind: ContentKind) -> Result<Vec<ContentItem>> {
    let dir = kind.dir(game_dir);
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(meta) = entry.metadata() else { continue };
        let base = base_name(&file_name);
        if !is_content(kind, base, meta.is_dir()) {
            continue;
        }
        out.push(read_item(&entry.path(), &file_name, kind, &meta));
    }
    out.sort_by_cached_key(|i| (i.name.to_lowercase(), i.file_name.clone()));
    Ok(out)
}

fn read_item(path: &Path, file_name: &str, kind: ContentKind, meta: &fs::Metadata) -> ContentItem {
    let base = base_name(file_name);
    let fallback = if meta.is_dir() {
        base.to_owned()
    } else {
        Path::new(base)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(base)
            .to_owned()
    };
    let mut item = ContentItem {
        file_name: file_name.to_owned(),
        enabled: !file_name.ends_with(DISABLED),
        name: fallback,
        mod_id: None,
        version: None,
        authors: Vec::new(),
        description: None,
        icon: None,
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: secs(meta.modified()),
        is_dir: meta.is_dir(),
    };
    let mut src: Box<dyn Source> = if meta.is_dir() {
        Box::new(DirSource(path.to_path_buf()))
    } else {
        match fs::File::open(path)
            .ok()
            .and_then(|f| zip::ZipArchive::new(f).ok())
        {
            Some(zip) => Box::new(zip),
            None => return item,
        }
    };
    match kind {
        ContentKind::Mods => read_mod_meta(src.as_mut(), &mut item),
        ContentKind::ResourcePacks | ContentKind::ShaderPacks => {
            read_pack_meta(src.as_mut(), &mut item)
        }
    }
    item
}

/// Lee archivos de un zip o de una carpeta.
trait Source {
    fn read(&mut self, name: &str, limit: u64) -> Option<Vec<u8>>;
    fn text(&mut self, name: &str) -> Option<String> {
        self.read(name, 4 * 1024 * 1024)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }
}

impl<R: Read + std::io::Seek> Source for zip::ZipArchive<R> {
    fn read(&mut self, name: &str, limit: u64) -> Option<Vec<u8>> {
        let name = name.trim_start_matches('/');
        let f = self.by_name(name).ok()?;
        if f.size() > limit {
            return None;
        }
        let mut buf = Vec::with_capacity(f.size() as usize);
        f.take(limit).read_to_end(&mut buf).ok()?;
        Some(buf)
    }
}

struct DirSource(PathBuf);

impl Source for DirSource {
    fn read(&mut self, name: &str, limit: u64) -> Option<Vec<u8>> {
        let path = crate::modrinth::safe_join(&self.0, name.trim_start_matches('/'))?;
        if fs::metadata(&path).ok()?.len() > limit {
            return None;
        }
        fs::read(path).ok()
    }
}

fn icon_data_url(src: &mut dyn Source, name: &str) -> Option<String> {
    let bytes = src.read(name, MAX_ICON_BYTES)?;
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        return None;
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

fn non_empty(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Autores de fabric.mod.json: cadenas u objetos `{ "name": ... }`.
fn json_people(v: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(list)) = v else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|p| match p {
            Value::String(s) => Some(s.clone()),
            Value::Object(o) => o.get("name").and_then(Value::as_str).map(str::to_owned),
            _ => None,
        })
        .collect()
}

/// `"icon"` de Fabric: una ruta o un mapa de tamaños (se coge el mayor).
fn fabric_icon(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Object(map) => map
            .iter()
            .filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.as_str()?)))
            .max_by_key(|(size, _)| *size)
            .map(|(_, p)| p.to_owned()),
        _ => None,
    }
}

fn read_mod_meta(src: &mut dyn Source, item: &mut ContentItem) {
    // Fabric
    if let Some(v) = src
        .text("fabric.mod.json")
        .and_then(|t| serde_json::from_str::<Value>(&lenient_json(&t)).ok())
    {
        item.mod_id = non_empty(v["id"].as_str());
        if let Some(n) = non_empty(v["name"].as_str()) {
            item.name = n;
        }
        item.version = non_empty(v["version"].as_str());
        item.description = non_empty(v["description"].as_str());
        item.authors = json_people(v.get("authors"));
        if let Some(icon) = fabric_icon(v.get("icon")) {
            item.icon = icon_data_url(src, &icon);
        }
        return;
    }
    // Quilt
    if let Some(v) = src
        .text("quilt.mod.json")
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        let q = &v["quilt_loader"];
        let m = &q["metadata"];
        item.mod_id = non_empty(q["id"].as_str());
        if let Some(n) = non_empty(m["name"].as_str()) {
            item.name = n;
        }
        item.version = non_empty(q["version"].as_str());
        item.description = non_empty(m["description"].as_str());
        if let Some(Value::Object(c)) = m.get("contributors") {
            item.authors = c.keys().cloned().collect();
        }
        if let Some(icon) = fabric_icon(m.get("icon")) {
            item.icon = icon_data_url(src, &icon);
        }
        return;
    }
    // Forge y NeoForge
    for file in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        let Some(t) = src.text(file) else { continue };
        let Ok(doc) = t.parse::<toml::Table>() else {
            continue;
        };
        let Some(m) = doc
            .get("mods")
            .and_then(|m| m.as_array())
            .and_then(|a| a.first())
            .and_then(|m| m.as_table())
        else {
            continue;
        };
        let s = |k: &str| non_empty(m.get(k).and_then(|v| v.as_str()));
        item.mod_id = s("modId");
        if let Some(n) = s("displayName") {
            item.name = n;
        }
        item.version = s("version").map(|v| {
            if v.contains("${file.jarVersion}") {
                let jar = src
                    .text("META-INF/MANIFEST.MF")
                    .and_then(|mf| manifest_value(&mf, "Implementation-Version"));
                match jar {
                    Some(j) => v.replace("${file.jarVersion}", &j),
                    None => v,
                }
            } else {
                v
            }
        });
        item.description = s("description");
        let authors = m
            .get("authors")
            .or_else(|| doc.get("authors"))
            .and_then(|v| v.as_str());
        if let Some(a) = authors {
            item.authors = a
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
        }
        let logo = m
            .get("logoFile")
            .or_else(|| doc.get("logoFile"))
            .and_then(|v| v.as_str());
        if let Some(logo) = logo {
            item.icon = icon_data_url(src, logo);
        }
        return;
    }
    // Forge antiguo (1.12 y anteriores)
    if let Some(v) = src
        .text("mcmod.info")
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        let m = match &v {
            Value::Array(a) => a.first(),
            Value::Object(o) => o.get("modList").and_then(|l| l.get(0)),
            _ => None,
        };
        if let Some(m) = m {
            item.mod_id = non_empty(m["modid"].as_str());
            if let Some(n) = non_empty(m["name"].as_str()) {
                item.name = n;
            }
            item.version = non_empty(m["version"].as_str());
            item.description = non_empty(m["description"].as_str());
            let mut authors = json_people(m.get("authorList"));
            if authors.is_empty() {
                authors = json_people(m.get("authors"));
            }
            item.authors = authors;
            if let Some(logo) = non_empty(m["logoFile"].as_str()) {
                item.icon = icon_data_url(src, &logo);
            }
        }
    }
}

/// Algunos fabric.mod.json llevan saltos de línea sin escapar dentro de las cadenas.
fn lenient_json(t: &str) -> String {
    let t = t.trim_start_matches('\u{feff}');
    let mut out = String::with_capacity(t.len());
    let mut in_str = false;
    let mut escaped = false;
    for c in t.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            } else if c == '\n' {
                out.push_str("\\n");
                continue;
            } else if c == '\r' || c == '\t' {
                out.push(' ');
                continue;
            }
        } else if c == '"' {
            in_str = true;
        }
        out.push(c);
    }
    out
}

fn manifest_value(mf: &str, key: &str) -> Option<String> {
    mf.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .and_then(|v| non_empty(Some(v)))
}

fn read_pack_meta(src: &mut dyn Source, item: &mut ContentItem) {
    if let Some(v) = src
        .text("pack.mcmeta")
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
    {
        item.description = text_component(&v["pack"]["description"]);
    }
    item.icon = icon_data_url(src, "pack.png");
}

/// Descripción de pack.mcmeta: texto plano o componente de texto JSON.
fn text_component(v: &Value) -> Option<String> {
    fn walk(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => out.push_str(s),
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => {
                if let Some(t) = o.get("text").or_else(|| o.get("translate")) {
                    walk(t, out);
                }
                if let Some(extra) = o.get("extra") {
                    walk(extra, out);
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    walk(v, &mut out);
    // Quitar códigos de color (§a, §l...)
    let mut clean = String::with_capacity(out.len());
    let mut skip = false;
    for c in out.chars() {
        if skip {
            skip = false;
        } else if c == '§' {
            skip = true;
        } else {
            clean.push(c);
        }
    }
    non_empty(Some(&clean))
}

/// Activa o desactiva renombrando con `.disabled`. Devuelve el nombre nuevo.
pub fn set_enabled(
    game_dir: &Path,
    kind: ContentKind,
    file_name: &str,
    enabled: bool,
) -> Result<String> {
    let file_name = checked_name(file_name)?;
    let dir = kind.dir(game_dir);
    let base = base_name(file_name);
    let target = if enabled {
        base.to_owned()
    } else {
        format!("{base}{DISABLED}")
    };
    if target == file_name {
        return Ok(target);
    }
    let from = dir.join(file_name);
    let to = dir.join(&target);
    if !from.exists() {
        return Err(Error::Other(format!("{file_name} ya no existe")));
    }
    if to.exists() {
        return Err(Error::Other(format!(
            "ya hay otro archivo llamado {target}; borra uno de los dos"
        )));
    }
    fs::rename(from, to)?;
    Ok(target)
}

/// Borra un archivo o carpeta de contenido.
pub fn remove(game_dir: &Path, kind: ContentKind, file_name: &str) -> Result<()> {
    let path = kind.dir(game_dir).join(checked_name(file_name)?);
    let meta = fs::symlink_metadata(&path)
        .map_err(|_| Error::Other(format!("{file_name} ya no existe")))?;
    if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Copia archivos elegidos por el usuario a la carpeta. Devuelve los nombres añadidos.
pub fn add_files(game_dir: &Path, kind: ContentKind, sources: &[PathBuf]) -> Result<Vec<String>> {
    let dir = kind.dir(game_dir);
    fs::create_dir_all(&dir)?;
    let mut added = Vec::new();
    for src in sources {
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::Other(format!("ruta no válida: {}", src.display())))?;
        let name = checked_name(name)?;
        if !src.is_file() || !is_content(kind, name, false) {
            let exts = kind.extensions().join(", .");
            return Err(Error::Other(format!(
                "{name} no es un archivo válido (se esperaba .{exts})"
            )));
        }
        fs::copy(src, dir.join(name))?;
        // Si había una copia desactivada con el mismo nombre, sobra
        let _ = fs::remove_file(dir.join(format!("{name}{DISABLED}")));
        added.push(name.to_owned());
    }
    Ok(added)
}

/// sha1 de cada archivo (las carpetas no cuentan). Hace E/S bloqueante.
pub fn hashes(game_dir: &Path, kind: ContentKind) -> Result<HashMap<String, String>> {
    let dir = kind.dir(game_dir);
    let mut out = HashMap::new();
    for item in list(game_dir, kind)? {
        if item.is_dir {
            continue;
        }
        if let Ok(bytes) = fs::read(dir.join(&item.file_name)) {
            out.insert(item.file_name, download::sha1_hex(&bytes));
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
struct ProjectBrief {
    id: String,
    slug: Option<String>,
    title: Option<String>,
    icon_url: Option<String>,
}

/// Identifica los archivos en Modrinth y busca la última versión compatible.
/// `hashes` es `archivo -> sha1` (ver [`hashes`]). Los que Modrinth no conoce no salen.
pub async fn check_updates(
    http: &reqwest::Client,
    hashes: &HashMap<String, String>,
    game_version: &str,
    loaders: &[&str],
) -> Result<Vec<RemoteInfo>> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<&String> = {
        let set: HashSet<&String> = hashes.values().collect();
        set.into_iter().collect()
    };

    let current: HashMap<String, ProjectVersion> = http
        .post(format!("{API}/version_files"))
        .json(&serde_json::json!({ "hashes": list, "algorithm": "sha1" }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if current.is_empty() {
        return Ok(Vec::new());
    }

    let latest: HashMap<String, ProjectVersion> = if loaders.is_empty() {
        HashMap::new()
    } else {
        let known: Vec<&String> = current.keys().collect();
        http.post(format!("{API}/version_files/update"))
            .json(&serde_json::json!({
                "hashes": known,
                "algorithm": "sha1",
                "loaders": loaders,
                "game_versions": [game_version],
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?
    };

    let ids: Vec<&str> = current
        .values()
        .map(|v| v.project_id.as_str())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let projects: Vec<ProjectBrief> = http
        .get(format!("{API}/projects"))
        .query(&[("ids", serde_json::to_string(&ids)?)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let projects: HashMap<&str, &ProjectBrief> =
        projects.iter().map(|p| (p.id.as_str(), p)).collect();

    let mut out = Vec::new();
    for (file_name, sha1) in hashes {
        let Some(cur) = current.get(sha1) else {
            continue;
        };
        let project = projects.get(cur.project_id.as_str());
        let update = latest
            .get(sha1)
            .filter(|new| is_newer(cur, new, sha1))
            .and_then(|new| {
                let file = new
                    .files
                    .iter()
                    .filter(|f| f.filename.ends_with(".jar") || f.filename.ends_with(".zip"))
                    .max_by_key(|f| f.primary)?;
                Some(UpdateInfo {
                    version_id: new.id.clone(),
                    version_number: new.version_number.clone(),
                    date_published: new.date_published.clone(),
                    file: file.clone(),
                })
            });
        out.push(RemoteInfo {
            file_name: file_name.clone(),
            project_id: cur.project_id.clone(),
            slug: project.and_then(|p| p.slug.clone()),
            title: project.and_then(|p| p.title.clone()),
            icon_url: project.and_then(|p| p.icon_url.clone()),
            current: Some(cur.version_number.clone()),
            update,
        });
    }
    out.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    Ok(out)
}

/// Una versión es actualización si es otra, no contiene ya nuestro archivo y es más reciente.
/// (Las fechas de Modrinth son ISO 8601 en UTC, así que se comparan como texto.)
fn is_newer(cur: &ProjectVersion, new: &ProjectVersion, sha1: &str) -> bool {
    new.id != cur.id
        && !new
            .files
            .iter()
            .any(|f| f.hashes.sha1.eq_ignore_ascii_case(sha1))
        && new.date_published > cur.date_published
}

/// Sustituye `file_name` por la versión nueva. Si estaba desactivado, sigue desactivado.
/// Devuelve el nombre del archivo nuevo.
pub async fn apply_update(
    http: &reqwest::Client,
    game_dir: &Path,
    kind: ContentKind,
    file_name: &str,
    file: &VersionFile,
) -> Result<String> {
    let file_name = checked_name(file_name)?.to_owned();
    let new_base = checked_name(&file.filename)?.to_owned();
    if !is_content(kind, &new_base, false) {
        return Err(Error::Other(format!(
            "{new_base} no es un archivo de {}",
            kind.folder()
        )));
    }
    let dir = kind.dir(game_dir);
    let old = dir.join(&file_name);
    if !old.exists() {
        return Err(Error::Other(format!("{file_name} ya no existe")));
    }
    let enabled = !file_name.ends_with(DISABLED);
    let new_name = if enabled {
        new_base
    } else {
        format!("{new_base}{DISABLED}")
    };

    let bytes = http
        .get(&file.url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let got = download::sha1_hex(&bytes);
    if !got.eq_ignore_ascii_case(&file.hashes.sha1) {
        return Err(Error::HashMismatch {
            url: file.url.clone(),
            expected: file.hashes.sha1.clone(),
            got,
        });
    }
    download::write_atomic(&dir.join(&new_name), &bytes).await?;
    if new_name != file_name {
        tokio::fs::remove_file(&old).await?;
    }
    Ok(new_name)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn jar(path: &Path, files: &[(&str, &[u8])]) {
        let f = fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfalso";

    #[test]
    fn reads_metadata_of_each_loader() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        let mods = game.join("mods");
        fs::create_dir_all(&mods).unwrap();

        jar(
            &mods.join("sodium.jar"),
            &[
                (
                    "fabric.mod.json",
                    br#"{"id":"sodium","name":"Sodium","version":"0.6.0","description":"Rapido
de verdad","authors":["JellySquid",{"name":"IMS"}],"icon":{"16":"s.png","128":"big.png"}}"#,
                ),
                ("big.png", PNG),
            ],
        );
        jar(
            &mods.join("jei.jar.disabled"),
            &[
                (
                    "META-INF/mods.toml",
                    b"modLoader=\"javafml\"\nauthors=\"mezz\"\n[[mods]]\nmodId=\"jei\"\nversion=\"${file.jarVersion}\"\ndisplayName=\"Just Enough Items\"\ndescription='''\nVer recetas\n'''\n",
                ),
                (
                    "META-INF/MANIFEST.MF",
                    b"Manifest-Version: 1.0\r\nImplementation-Version: 15.2.0\r\n",
                ),
            ],
        );
        jar(
            &mods.join("old.jar"),
            &[(
                "mcmod.info",
                br#"[{"modid":"old","name":"Viejo","version":"1.0","authorList":["Notch"]}]"#,
            )],
        );
        jar(&mods.join("roto.jar"), &[("nada.txt", b"x")]);
        fs::write(mods.join("no-es-zip.jar"), b"basura").unwrap();
        fs::write(mods.join("notas.txt"), b"no es un mod").unwrap();
        fs::create_dir(mods.join("carpeta")).unwrap();

        let items = list(game, ContentKind::Mods).unwrap();
        let names: Vec<_> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            ["Just Enough Items", "no-es-zip", "roto", "Sodium", "Viejo"]
        );

        let jei = &items[0];
        assert!(!jei.enabled);
        assert_eq!(jei.file_name, "jei.jar.disabled");
        assert_eq!(jei.version.as_deref(), Some("15.2.0"));
        assert_eq!(jei.authors, ["mezz"]);
        assert_eq!(jei.description.as_deref(), Some("Ver recetas"));

        let sodium = &items[3];
        assert!(sodium.enabled);
        assert_eq!(sodium.mod_id.as_deref(), Some("sodium"));
        assert_eq!(sodium.authors, ["JellySquid", "IMS"]);
        assert!(
            sodium
                .icon
                .as_deref()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(items[4].authors, ["Notch"]);
    }

    #[test]
    fn resource_packs_zip_and_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        let rp = game.join("resourcepacks");
        fs::create_dir_all(rp.join("Mi pack")).unwrap();
        fs::write(
            rp.join("Mi pack/pack.mcmeta"),
            r#"{"pack":{"pack_format":34,"description":"Hecho a mano"}}"#,
        )
        .unwrap();
        fs::write(rp.join("Mi pack/pack.png"), PNG).unwrap();
        jar(
            &rp.join("Faithful.zip"),
            &[(
                "pack.mcmeta",
                "{\"pack\":{\"description\":[{\"text\":\"§a32x\"},\" fiel\"]}}".as_bytes(),
            )],
        );

        let items = list(game, ContentKind::ResourcePacks).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Faithful");
        assert_eq!(items[0].description.as_deref(), Some("32x fiel"));
        assert!(items[1].is_dir);
        assert_eq!(items[1].description.as_deref(), Some("Hecho a mano"));
        assert!(items[1].icon.is_some());

        let name = set_enabled(game, ContentKind::ResourcePacks, "Mi pack", false).unwrap();
        assert_eq!(name, "Mi pack.disabled");
        assert!(rp.join("Mi pack.disabled/pack.mcmeta").exists());
    }

    #[test]
    fn toggle_remove_and_add() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        let mods = game.join("mods");
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("a.jar"), b"a").unwrap();

        let off = set_enabled(game, ContentKind::Mods, "a.jar", false).unwrap();
        assert_eq!(off, "a.jar.disabled");
        assert!(mods.join("a.jar.disabled").exists() && !mods.join("a.jar").exists());
        // Desactivar dos veces no hace nada
        assert_eq!(
            set_enabled(game, ContentKind::Mods, "a.jar.disabled", false).unwrap(),
            "a.jar.disabled"
        );
        assert_eq!(
            set_enabled(game, ContentKind::Mods, &off, true).unwrap(),
            "a.jar"
        );

        // Choque de nombres: no se pisa nada
        fs::write(mods.join("a.jar.disabled"), b"otra").unwrap();
        assert!(set_enabled(game, ContentKind::Mods, "a.jar", false).is_err());

        // Rutas peligrosas
        assert!(set_enabled(game, ContentKind::Mods, "../a.jar", false).is_err());
        assert!(remove(game, ContentKind::Mods, "..").is_err());
        assert!(remove(game, ContentKind::Mods, "sub/a.jar").is_err());

        remove(game, ContentKind::Mods, "a.jar").unwrap();
        assert!(!mods.join("a.jar").exists());

        let outside = tmp.path().join("nuevo.jar");
        fs::write(&outside, b"n").unwrap();
        let added = add_files(game, ContentKind::Mods, std::slice::from_ref(&outside)).unwrap();
        assert_eq!(added, ["nuevo.jar"]);
        assert!(mods.join("nuevo.jar").exists());

        let txt = tmp.path().join("leeme.txt");
        fs::write(&txt, b"x").unwrap();
        assert!(add_files(game, ContentKind::Mods, &[txt]).is_err());
    }

    #[test]
    fn hashes_skip_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        let rp = game.join("resourcepacks");
        fs::create_dir_all(rp.join("carpeta")).unwrap();
        fs::write(rp.join("a.zip"), b"hola").unwrap();
        let h = hashes(game, ContentKind::ResourcePacks).unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h["a.zip"], download::sha1_hex(b"hola"));
    }

    fn version(id: &str, date: &str, sha1: &str) -> ProjectVersion {
        ProjectVersion {
            id: id.into(),
            project_id: "p".into(),
            name: id.into(),
            version_number: id.into(),
            version_type: "release".into(),
            game_versions: vec![],
            loaders: vec![],
            files: vec![VersionFile {
                url: String::new(),
                filename: format!("{id}.jar"),
                primary: true,
                size: 1,
                hashes: crate::modrinth::FileHashes { sha1: sha1.into() },
            }],
            date_published: date.into(),
        }
    }

    #[test]
    fn only_newer_versions_are_updates() {
        let cur = version("a", "2024-05-01T00:00:00Z", "aaa");
        assert!(is_newer(
            &cur,
            &version("b", "2024-06-01T00:00:00Z", "bbb"),
            "aaa"
        ));
        assert!(!is_newer(&cur, &cur, "aaa"));
        // Más antigua (p. ej. el archivo instalado es de una versión de MC posterior)
        assert!(!is_newer(
            &cur,
            &version("c", "2024-01-01T00:00:00Z", "ccc"),
            "aaa"
        ));
    }

    #[test]
    fn loaders_per_kind() {
        assert_eq!(
            modrinth_loaders(ContentKind::Mods, Some(LoaderKind::Quilt)),
            ["quilt", "fabric"]
        );
        assert!(modrinth_loaders(ContentKind::Mods, None).is_empty());
        assert_eq!(
            modrinth_loaders(ContentKind::ResourcePacks, None),
            ["minecraft"]
        );
    }

    /// Contra la API real de Modrinth: `cargo test -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn finds_update_for_old_fabric_api() {
        let mut h = HashMap::new();
        // fabric-api 0.102.0+1.21.1
        h.insert(
            "fabric-api.jar".to_owned(),
            "669a75bcbba10bc3fa15f31733587cefb8779064".to_owned(),
        );
        let info = check_updates(&reqwest::Client::new(), &h, "1.21.1", &["fabric"])
            .await
            .unwrap();
        assert_eq!(info.len(), 1);
        assert_eq!(info[0].title.as_deref(), Some("Fabric API"));
        assert!(info[0].update.is_some());
    }
}
