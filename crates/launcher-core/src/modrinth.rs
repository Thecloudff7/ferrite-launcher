//! Modpacks de Modrinth: búsqueda en la API e importación de archivos `.mrpack`.
//!
//! Un `.mrpack` es un zip con:
//! - `modrinth.index.json`: versión de Minecraft, loader y lista de mods a descargar
//! - `overrides/` y `client-overrides/`: archivos que se copian tal cual a `.minecraft`
//!
//! Especificación: <https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack>

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::download::{self, Download};
use crate::instance::{Instance, InstanceManager};
use crate::loader::{LoaderKind, LoaderSpec};
use crate::{Error, Result};

const API: &str = "https://api.modrinth.com/v2";

// ---------- Búsqueda ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub author: String,
    pub downloads: u64,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
}

/// Busca modpacks. Con `query` vacía devuelve los más populares.
pub async fn search(http: &reqwest::Client, query: &str, offset: u32) -> Result<Vec<SearchHit>> {
    let res: SearchResponse = http
        .get(format!("{API}/search"))
        .query(&[
            ("query", query),
            ("facets", r#"[["project_type:modpack"]]"#),
            (
                "index",
                if query.trim().is_empty() {
                    "downloads"
                } else {
                    "relevance"
                },
            ),
            ("limit", "20"),
            ("offset", &offset.to_string()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(res.hits)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHashes {
    pub sha1: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: FileHashes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectVersion {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<VersionFile>,
    pub date_published: String,
}

impl ProjectVersion {
    /// `true` si podemos instalarla (Fabric, Quilt o vanilla).
    pub fn supported(&self) -> bool {
        self.loaders
            .iter()
            .all(|l| matches!(l.as_str(), "fabric" | "quilt" | "minecraft"))
    }

    pub fn mrpack(&self) -> Option<&VersionFile> {
        self.files
            .iter()
            .filter(|f| f.filename.ends_with(".mrpack"))
            .max_by_key(|f| f.primary)
    }
}

/// Versiones de un modpack, de la más reciente a la más antigua.
pub async fn versions(http: &reqwest::Client, project: &str) -> Result<Vec<ProjectVersion>> {
    Ok(http
        .get(format!("{API}/project/{project}/version"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

/// Descarga una imagen (icono de un modpack). `None` si falla o no es una imagen:
/// quedarse sin icono no debe impedir instalar nada.
pub async fn fetch_icon(http: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let res = http.get(url).send().await.ok()?.error_for_status().ok()?;
    if res.content_length().is_some_and(|n| n > 2 * 1024 * 1024) {
        return None;
    }
    let bytes = res.bytes().await.ok()?;
    crate::instance::image_mime(&bytes).map(|_| bytes.to_vec())
}

/// Logo del proyecto de Modrinth.
pub async fn project_icon(http: &reqwest::Client, project: &str) -> Option<Vec<u8>> {
    #[derive(Deserialize)]
    struct P {
        /// Reducido a 96 px.
        icon_url: Option<String>,
        /// Tal como lo subió el autor.
        raw_icon_url: Option<String>,
    }
    let p: P = http
        .get(format!("{API}/project/{project}"))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    if let Some(raw) = &p.raw_icon_url
        && let Some(icon) = fetch_icon(http, raw).await
    {
        return Some(icon);
    }
    fetch_icon(http, &p.icon_url?).await
}

/// Proyecto al que pertenece un archivo publicado en Modrinth, por su SHA-1.
pub async fn project_of_file(http: &reqwest::Client, sha1: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct V {
        project_id: String,
    }
    let v: V = http
        .get(format!("{API}/version_file/{sha1}?algorithm=sha1"))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    Some(v.project_id)
}

/// Direcciones de los archivos que están en Modrinth, por su sha1. Los que no conoce no salen.
pub async fn urls_by_sha1(
    http: &reqwest::Client,
    sha1: &[String],
) -> Result<HashMap<String, String>> {
    if sha1.is_empty() {
        return Ok(HashMap::new());
    }
    let found: HashMap<String, ProjectVersion> = http
        .post(format!("{API}/version_files"))
        .json(&serde_json::json!({ "hashes": sha1, "algorithm": "sha1" }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(urls_of(found))
}

/// Una versión puede traer varios archivos: solo vale el que tiene ese mismo sha1.
fn urls_of(found: HashMap<String, ProjectVersion>) -> HashMap<String, String> {
    found
        .into_iter()
        .filter_map(|(sha1, v)| {
            let file = v.files.into_iter().find(|f| f.hashes.sha1 == sha1)?;
            Some((sha1, file.url))
        })
        .collect()
}

/// Una versión concreta por su id.
pub async fn version(http: &reqwest::Client, id: &str) -> Result<ProjectVersion> {
    Ok(http
        .get(format!("{API}/version/{id}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

/// Descarga el `.mrpack` de una versión a `dest`.
pub async fn download_mrpack(
    http: &reqwest::Client,
    version: &ProjectVersion,
    dest: &Path,
) -> Result<()> {
    let file = version
        .mrpack()
        .ok_or_else(|| Error::Other("esa versión no tiene archivo .mrpack".into()))?;
    download::download_to_file(http, &file.url, Some(&file.hashes.sha1), dest).await
}

// ---------- Importación de .mrpack ----------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackIndex {
    format_version: u32,
    game: String,
    name: String,
    #[serde(default)]
    version_id: String,
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<PackEnv>,
    downloads: Vec<String>,
    file_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct PackEnv {
    client: String,
}

/// Lo que dice el pack que necesita, antes de instalar nada.
#[derive(Debug, Clone, Serialize)]
pub struct PackInfo {
    pub name: String,
    pub version: String,
    pub minecraft: String,
    pub loader: Option<LoaderSpec>,
    pub mods: usize,
}

/// Convierte una ruta del pack en una ruta segura dentro de `root`.
/// Rechaza rutas absolutas y `..` (un pack malicioso podría escribir fuera).
pub(crate) fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    let mut out = root.to_path_buf();
    for c in rel.components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (out != root).then_some(out)
}

fn parse_index<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<(PackIndex, PackInfo)> {
    let mut raw = String::new();
    zip.by_name("modrinth.index.json")
        .map_err(|_| Error::Other("no es un .mrpack válido (falta modrinth.index.json)".into()))?
        .read_to_string(&mut raw)?;
    let index: PackIndex = serde_json::from_str(&raw)?;
    if index.format_version != 1 || index.game != "minecraft" {
        return Err(Error::Other("formato de modpack no soportado".into()));
    }

    let deps = &index.dependencies;
    let minecraft = deps
        .get("minecraft")
        .cloned()
        .ok_or_else(|| Error::Other("el modpack no indica la versión de Minecraft".into()))?;
    let loader = [
        ("neoforge", LoaderKind::NeoForge),
        ("forge", LoaderKind::Forge),
        ("quilt-loader", LoaderKind::Quilt),
        ("fabric-loader", LoaderKind::Fabric),
    ]
    .into_iter()
    .find_map(|(key, kind)| {
        deps.get(key).map(|v| LoaderSpec {
            kind,
            version: v.clone(),
        })
    });

    let info = PackInfo {
        name: index.name.clone(),
        version: index.version_id.clone(),
        minecraft,
        loader,
        mods: index.files.len(),
    };
    Ok((index, info))
}

/// Lee la cabecera del pack sin instalar nada.
pub fn inspect(pack: impl Read + Seek) -> Result<PackInfo> {
    let mut zip = zip::ZipArchive::new(pack)?;
    Ok(parse_index(&mut zip)?.1)
}

/// Crea una instancia nueva a partir de un `.mrpack`.
/// `progress(hechos, total)` cuenta los mods descargados.
pub async fn import(
    http: &reqwest::Client,
    instances: &InstanceManager,
    pack: impl Read + Seek + Send,
    group: Option<String>,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<Instance> {
    let mut zip = zip::ZipArchive::new(pack)?;
    let (index, info) = parse_index(&mut zip)?;

    let name = if info.version.is_empty() {
        info.name.clone()
    } else {
        format!("{} {}", info.name, info.version)
    };
    let instance = instances
        .create(&name, &info.minecraft, info.loader.clone(), group)
        .await?;
    let game_dir = instances.game_dir(&instance.id);

    let result = async {
        // 1. Mods y demás archivos listados en el índice
        let mut downloads = Vec::new();
        for f in &index.files {
            if f.env.as_ref().is_some_and(|e| e.client == "unsupported") {
                continue;
            }
            let path = safe_join(&game_dir, &f.path)
                .ok_or_else(|| Error::Other(format!("ruta peligrosa en el modpack: {}", f.path)))?;
            let url = f
                .downloads
                .first()
                .ok_or_else(|| Error::Other(format!("{} no tiene enlace de descarga", f.path)))?;
            let mut d = Download::new(url, path);
            d.sha1 = f.hashes.get("sha1").cloned();
            d.size = f.file_size;
            downloads.push(d);
        }
        download::download_all(http, downloads, progress).await?;

        // 2. overrides/ y luego client-overrides/ (este último gana)
        extract_overrides(&mut zip, &game_dir)?;
        Ok::<_, Error>(())
    }
    .await;

    if let Err(e) = result {
        let _ = instances.delete(&instance.id).await;
        return Err(e);
    }
    Ok(instance)
}

fn extract_overrides<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, game_dir: &Path) -> Result<()> {
    extract_dirs(zip, game_dir, &["overrides/", "client-overrides/"])
}

/// Copia el contenido de las carpetas `prefixes` del zip a `game_dir`, en orden.
pub(crate) fn extract_dirs<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    game_dir: &Path,
    prefixes: &[&str],
) -> Result<()> {
    for prefix in prefixes {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().replace('\\', "/");
            let Some(rel) = name.strip_prefix(prefix) else {
                continue;
            };
            if entry.is_dir() || rel.is_empty() {
                continue;
            }
            let Some(dest) = safe_join(game_dir, rel) else {
                return Err(Error::Other(format!(
                    "ruta peligrosa en el modpack: {name}"
                )));
            };
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&dest)?;
            std::io::copy(&mut entry, &mut out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::*;

    #[test]
    fn only_the_identical_file_counts() {
        let version: ProjectVersion = serde_json::from_str(
            r#"{"id":"v","name":"n","version_number":"1","game_versions":[],"loaders":[],
            "date_published":"x","files":[
            {"url":"https://m/a","filename":"a.jar","primary":true,"size":1,"hashes":{"sha1":"aa"}},
            {"url":"https://m/b","filename":"b.jar","primary":false,"size":1,"hashes":{"sha1":"bb"}}]}"#,
        )
        .unwrap();
        let found = HashMap::from([("bb".into(), version.clone()), ("cc".into(), version)]);
        let urls = urls_of(found);
        assert_eq!(urls, HashMap::from([("bb".into(), "https://m/b".into())]));
    }

    fn make_pack(index: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("modrinth.index.json", opts).unwrap();
            zip.write_all(index.as_bytes()).unwrap();
            for (name, data) in extra {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    const INDEX: &str = r#"{"formatVersion":1,"game":"minecraft","versionId":"1.2.0","name":"Mi Pack",
        "files":[],"dependencies":{"minecraft":"1.21.1","fabric-loader":"0.16.9"}}"#;

    #[test]
    fn inspects_pack() {
        let info = inspect(Cursor::new(make_pack(INDEX, &[]))).unwrap();
        assert_eq!(info.minecraft, "1.21.1");
        assert_eq!(
            info.loader,
            Some(LoaderSpec {
                kind: LoaderKind::Fabric,
                version: "0.16.9".into()
            })
        );
    }

    #[test]
    fn detects_neoforge() {
        let idx = INDEX.replace("\"fabric-loader\":\"0.16.9\"", "\"neoforge\":\"21.1.77\"");
        let info = inspect(Cursor::new(make_pack(&idx, &[]))).unwrap();
        assert_eq!(info.loader.unwrap().kind, LoaderKind::NeoForge);
    }

    #[test]
    fn safe_paths() {
        let root = Path::new("/g");
        assert_eq!(
            safe_join(root, "mods/a.jar").unwrap(),
            Path::new("/g/mods/a.jar")
        );
        assert!(safe_join(root, "../evil").is_none());
        assert!(safe_join(root, "/etc/passwd").is_none());
        assert!(safe_join(root, "mods/../../x").is_none());
        assert!(safe_join(root, "").is_none());
    }

    #[tokio::test]
    async fn imports_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = InstanceManager::new(tmp.path());
        let pack = make_pack(
            INDEX,
            &[
                ("overrides/config/a.txt", b"base"),
                ("client-overrides/config/a.txt", b"cliente"),
                ("overrides/options.txt", b"x"),
            ],
        );
        let inst = import(
            &reqwest::Client::new(),
            &mgr,
            Cursor::new(&pack),
            Some("Modpacks".into()),
            &|_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(inst.name, "Mi Pack 1.2.0");
        assert_eq!(inst.group.as_deref(), Some("Modpacks"));
        assert_eq!(inst.loader.unwrap().kind, LoaderKind::Fabric);
        let game = mgr.game_dir(&inst.id);
        assert_eq!(
            std::fs::read_to_string(game.join("config/a.txt")).unwrap(),
            "cliente"
        );
        assert!(game.join("options.txt").exists());
    }

    #[tokio::test]
    async fn malicious_pack_is_rolled_back() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = InstanceManager::new(tmp.path());
        let pack = make_pack(INDEX, &[("overrides/../../evil.txt", b"x")]);
        assert!(
            import(
                &reqwest::Client::new(),
                &mgr,
                Cursor::new(&pack),
                None,
                &|_, _| {}
            )
            .await
            .is_err()
        );
        assert!(mgr.list().await.unwrap().is_empty());
    }
}
