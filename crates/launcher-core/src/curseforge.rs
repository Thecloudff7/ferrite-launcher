//! Modpacks de CurseForge.
//!
//! La API (<https://docs.curseforge.com/rest-api/>) exige una clave. Un modpack
//! es un zip con `manifest.json` (versión, loader y lista de `projectID`/`fileID`)
//! y una carpeta `overrides/`. Algunos autores no permiten descargar sus mods
//! desde launchers de terceros: esos se buscan en Modrinth, donde muchos publican el mismo
//! archivo, y los que no están se devuelven aparte para bajarlos a mano.

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::download::{self, Download};
use crate::instance::{Instance, InstanceManager};
use crate::loader::{LoaderKind, LoaderSpec};
use crate::modrinth::{self, extract_dirs, safe_join};
use crate::{Error, Result};

const API: &str = "https://api.curseforge.com/v1";
const MINECRAFT: &str = "432";
const CLASS_MODPACK: &str = "4471";
/// Máximo de resultados por página de la API.
const PAGE_SIZE: usize = 50;
const MAX_INDEX: usize = 10_000;

#[derive(Debug, Clone)]
pub struct CurseForge {
    http: reqwest::Client,
    key: String,
    /// Dirección de la API; solo cambia en las pruebas.
    api: String,
}

// ---------- Tipos de la API ----------

#[derive(Debug, Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Author {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Logo {
    pub thumbnail_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Links {
    pub website_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfMod {
    pub id: u64,
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub download_count: f64,
    pub logo: Option<Logo>,
    #[serde(default)]
    pub authors: Vec<Author>,
    pub class_id: Option<u64>,
    pub links: Option<Links>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHash {
    pub value: String,
    /// 1 = sha1, 2 = md5
    pub algo: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFile {
    pub id: u64,
    pub mod_id: u64,
    pub display_name: String,
    pub file_name: String,
    pub download_url: Option<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub hashes: Vec<FileHash>,
    #[serde(default)]
    pub file_length: u64,
    pub file_date: String,
    #[serde(default)]
    pub is_server_pack: bool,
}

impl CfFile {
    fn sha1(&self) -> Option<String> {
        self.hashes
            .iter()
            .find(|h| h.algo == 1)
            .map(|h| h.value.to_ascii_lowercase())
    }
}

// ---------- manifest.json ----------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    minecraft: ManifestMinecraft,
    name: String,
    #[serde(default)]
    version: String,
    files: Vec<ManifestFile>,
    #[serde(default = "default_overrides")]
    overrides: String,
}

fn default_overrides() -> String {
    "overrides".into()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestMinecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ManifestLoader>,
}

#[derive(Debug, Deserialize)]
struct ManifestLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "yes")]
    required: bool,
}

fn yes() -> bool {
    true
}

/// `forge-47.2.0` -> Forge 47.2.0
fn parse_loader(id: &str) -> Result<LoaderSpec> {
    let (name, version) = id
        .split_once('-')
        .ok_or_else(|| Error::Other(format!("loader desconocido: {id}")))?;
    let kind = match name {
        "forge" => LoaderKind::Forge,
        "neoforge" => LoaderKind::NeoForge,
        "fabric" => LoaderKind::Fabric,
        "quilt" => LoaderKind::Quilt,
        _ => return Err(Error::Other(format!("loader no soportado: {id}"))),
    };
    Ok(LoaderSpec {
        kind,
        version: version.to_owned(),
    })
}

/// Carpeta de destino según la categoría del proyecto en CurseForge.
fn folder_for(class_id: Option<u64>) -> &'static str {
    match class_id {
        Some(12) => "resourcepacks",
        Some(6552) => "shaderpacks",
        Some(17) => "saves",
        _ => "mods",
    }
}

/// Un mod que el autor no deja descargar desde launchers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedFile {
    pub name: String,
    pub file_name: String,
    /// Página de ese archivo en la web de CurseForge.
    pub url: String,
    /// Enlace que abre la web y empieza la descarga de ese archivo.
    pub download_url: String,
    /// Carpeta de la instancia donde hay que dejarlo.
    pub folder: String,
    /// Para reconocer el archivo cuando se descarga.
    pub sha1: Option<String>,
}

fn blocked_file(m: Option<&CfMod>, f: &CfFile, folder: &str) -> BlockedFile {
    // `websiteUrl` = https://www.curseforge.com/minecraft/mc-mods/<slug>
    let base = m
        .and_then(|m| m.links.as_ref()?.website_url.clone())
        .map(|u| u.trim_end_matches('/').to_owned());
    let (url, download_url) = match base {
        Some(b) => (
            format!("{b}/files/{}", f.id),
            format!("{b}/download/{}", f.id),
        ),
        None => {
            let p = format!("https://www.curseforge.com/projects/{}", f.mod_id);
            (p.clone(), p)
        }
    };
    BlockedFile {
        name: m
            .map(|m| m.name.clone())
            .unwrap_or_else(|| f.display_name.clone()),
        file_name: f.file_name.clone(),
        url,
        download_url,
        folder: folder.to_owned(),
        sha1: f.sha1(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub instance: Instance,
    pub blocked: Vec<BlockedFile>,
}

fn check_key(res: &reqwest::Response) -> Result<()> {
    use reqwest::StatusCode;
    if matches!(
        res.status(),
        StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED
    ) {
        return Err(Error::Other("CurseForge rechazó la clave de la API".into()));
    }
    Ok(())
}

impl CurseForge {
    /// Devuelve `None` si no hay clave configurada.
    pub fn new(http: reqwest::Client, key: Option<String>) -> Option<Self> {
        let key = key.filter(|k| !k.trim().is_empty())?;
        Some(Self {
            http,
            key: key.trim().to_owned(),
            api: API.to_owned(),
        })
    }

    async fn get<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T> {
        let res = self
            .http
            .get(format!("{}{path}", self.api))
            .query(query)
            .header("x-api-key", &self.key)
            .send()
            .await?;
        check_key(&res)?;
        Ok(res.error_for_status()?.json::<Data<T>>().await?.data)
    }

    async fn post<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T> {
        let res = self
            .http
            .post(format!("{}{path}", self.api))
            .json(&body)
            .header("x-api-key", &self.key)
            .send()
            .await?;
        check_key(&res)?;
        Ok(res.error_for_status()?.json::<Data<T>>().await?.data)
    }

    /// Logo de un modpack.
    pub async fn mod_icon(&self, mod_id: u64) -> Option<Vec<u8>> {
        let m: CfMod = self.get(&format!("/mods/{mod_id}"), &[]).await.ok()?;
        crate::modrinth::fetch_icon(&self.http, &m.logo?.thumbnail_url).await
    }

    /// Logo de un modpack por su `slug` (el nombre que lleva en la web).
    pub async fn icon_by_slug(&self, slug: &str) -> Option<Vec<u8>> {
        let query = [
            ("gameId", MINECRAFT),
            ("classId", CLASS_MODPACK),
            ("slug", slug),
        ];
        let found: Vec<CfMod> = self.get("/mods/search", &query).await.ok()?;
        let logo = found.into_iter().find(|m| m.slug == slug)?.logo?;
        crate::modrinth::fetch_icon(&self.http, &logo.thumbnail_url).await
    }

    /// Un archivo concreto de un modpack.
    pub async fn file(&self, mod_id: u64, file_id: u64) -> Result<CfFile> {
        self.get(&format!("/mods/{mod_id}/files/{file_id}"), &[])
            .await
    }

    /// Busca modpacks; con `query` vacía devuelve los más populares.
    pub async fn search(&self, query: &str, offset: u32) -> Result<Vec<CfMod>> {
        let offset = offset.to_string();
        self.get(
            "/mods/search",
            &[
                ("gameId", MINECRAFT),
                ("classId", CLASS_MODPACK),
                ("searchFilter", query),
                ("sortField", "2"), // popularidad
                ("sortOrder", "desc"),
                ("pageSize", "20"),
                ("index", &offset),
            ],
        )
        .await
    }

    /// Archivos (versiones) de un modpack, del más nuevo al más viejo, sin server packs.
    pub async fn files(&self, mod_id: u64) -> Result<Vec<CfFile>> {
        let path = format!("/mods/{mod_id}/files");
        let page_size = PAGE_SIZE.to_string();
        let mut files: Vec<CfFile> = Vec::new();
        // La API no deja pasar de `MAX_INDEX`
        for index in (0..MAX_INDEX).step_by(PAGE_SIZE) {
            let index = index.to_string();
            let query = [("pageSize", page_size.as_str()), ("index", &index)];
            let page: Vec<CfFile> = self.get(&path, &query).await?;
            let last = page.len() < PAGE_SIZE;
            files.extend(page);
            if last {
                break;
            }
        }
        files.retain(|f| !f.is_server_pack);
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files)
    }

    /// Descarga el zip de un modpack a `dest`.
    pub async fn download_pack(&self, file: &CfFile, dest: &Path) -> Result<()> {
        let url = file.download_url.as_ref().ok_or_else(|| {
            Error::Other("el autor de este modpack no permite descargarlo desde launchers".into())
        })?;
        download::download_to_file(&self.http, url, file.sha1().as_deref(), dest).await
    }

    /// Crea una instancia a partir del zip de un modpack de CurseForge.
    pub async fn import(
        &self,
        instances: &InstanceManager,
        pack: impl Read + Seek + Send,
        group: Option<String>,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<ImportReport> {
        let mut zip = zip::ZipArchive::new(pack)?;
        let manifest = read_manifest(&mut zip)?;
        let loader = manifest
            .minecraft
            .mod_loaders
            .iter()
            .max_by_key(|l| l.primary)
            .map(|l| parse_loader(&l.id))
            .transpose()?;

        let name = if manifest.version.is_empty() {
            manifest.name.clone()
        } else {
            format!("{} {}", manifest.name, manifest.version)
        };
        let instance = instances
            .create(&name, &manifest.minecraft.version, loader, group)
            .await?;
        let game_dir = instances.game_dir(&instance.id);

        let result = async {
            let wanted: Vec<&ManifestFile> = manifest.files.iter().filter(|f| f.required).collect();
            let mut missing = Vec::new();
            if !wanted.is_empty() {
                let file_ids: Vec<u64> = wanted.iter().map(|f| f.file_id).collect();
                let mod_ids: Vec<u64> = wanted.iter().map(|f| f.project_id).collect();
                let files: Vec<CfFile> = self
                    .post("/mods/files", json!({ "fileIds": file_ids }))
                    .await?;
                let mods: Vec<CfMod> = self.post("/mods", json!({ "modIds": mod_ids })).await?;
                let mods: HashMap<u64, CfMod> = mods.into_iter().map(|m| (m.id, m)).collect();

                let mut downloads = Vec::new();
                for f in &files {
                    let m = mods.get(&f.mod_id);
                    let folder = folder_for(m.and_then(|m| m.class_id));
                    let Some(path) = safe_join(&game_dir, &format!("{folder}/{}", f.file_name))
                    else {
                        continue;
                    };
                    match &f.download_url {
                        Some(url) => {
                            let mut d = Download::new(url, path).size(f.file_length);
                            d.sha1 = f.sha1();
                            downloads.push(d);
                        }
                        None => missing.push((blocked_file(m, f, folder), path)),
                    }
                }
                download::download_all(&self.http, downloads, progress).await?;
            }
            let sha1: Vec<String> = missing.iter().filter_map(|(f, _)| f.sha1.clone()).collect();
            // Si Modrinth falla, quedan para bajarlos a mano
            let urls = modrinth::urls_by_sha1(&self.http, &sha1)
                .await
                .unwrap_or_default();
            let blocked = download_from(&self.http, &urls, missing).await;
            let overrides = format!("{}/", manifest.overrides.trim_matches('/'));
            extract_dirs(&mut zip, &game_dir, &[overrides.as_str()])?;
            Ok::<_, Error>(blocked)
        }
        .await;

        match result {
            Ok(blocked) => Ok(ImportReport { instance, blocked }),
            Err(e) => {
                let _ = instances.delete(&instance.id).await;
                Err(e)
            }
        }
    }
}

/// Baja los que tengan dirección en `urls` (por sha1) y devuelve los que siguen faltando, en
/// el mismo orden.
async fn download_from(
    http: &reqwest::Client,
    urls: &HashMap<String, String>,
    missing: Vec<(BlockedFile, PathBuf)>,
) -> Vec<BlockedFile> {
    const CONCURRENCY: usize = 8;
    futures::stream::iter(missing)
        .map(|(file, path)| async move {
            let Some((sha1, url)) = file.sha1.as_ref().and_then(|s| Some((s, urls.get(s)?))) else {
                return Some(file);
            };
            let d = Download::new(url, path).sha1(sha1);
            match download::download_one(http, &d).await {
                Ok(()) => None,
                Err(_) => Some(file),
            }
        })
        .buffered(CONCURRENCY)
        .filter_map(|f| async { f })
        .collect()
        .await
}

fn read_manifest<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<Manifest> {
    let mut raw = String::new();
    zip.by_name("manifest.json")
        .map_err(|_| Error::Other("no es un modpack de CurseForge (falta manifest.json)".into()))?
        .read_to_string(&mut raw)?;
    Ok(serde_json::from_str(&raw)?)
}

/// `true` si el zip parece un modpack de CurseForge (para distinguirlo de un .mrpack).
pub fn is_curseforge_pack(pack: impl Read + Seek) -> bool {
    zip::ZipArchive::new(pack).is_ok_and(|mut z| z.by_name("manifest.json").is_ok())
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::*;

    const MANIFEST: &str = r#"{"minecraft":{"version":"1.20.1","modLoaders":[{"id":"forge-47.2.0","primary":true}]},
        "manifestType":"minecraftModpack","manifestVersion":1,"name":"Pack CF","version":"2.0",
        "author":"x","files":[],"overrides":"overrides"}"#;

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in files {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn loaders() {
        assert_eq!(
            parse_loader("forge-47.2.0").unwrap(),
            LoaderSpec {
                kind: LoaderKind::Forge,
                version: "47.2.0".into()
            }
        );
        assert_eq!(
            parse_loader("neoforge-21.1.77").unwrap().kind,
            LoaderKind::NeoForge
        );
        assert!(parse_loader("rift-1").is_err());
    }

    #[test]
    fn folders() {
        assert_eq!(folder_for(Some(12)), "resourcepacks");
        assert_eq!(folder_for(None), "mods");
    }

    #[test]
    fn parses_api_file() {
        let raw = r#"{"id":5,"modId":7,"displayName":"Pack 2.0","fileName":"pack.zip","downloadUrl":null,
            "gameVersions":["1.20.1","Forge"],"hashes":[{"value":"abc","algo":1},{"value":"m","algo":2}],
            "fileLength":10,"fileDate":"2024-01-01T00:00:00Z","isServerPack":false}"#;
        let f: CfFile = serde_json::from_str(raw).unwrap();
        assert_eq!(f.sha1().as_deref(), Some("abc"));
        assert!(f.download_url.is_none());
    }

    #[tokio::test]
    async fn imports_overrides_without_files() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = InstanceManager::new(tmp.path());
        let pack = make_zip(&[
            ("manifest.json", MANIFEST.as_bytes()),
            ("overrides/config/x.toml", b"a=1"),
        ]);
        assert!(is_curseforge_pack(Cursor::new(&pack)));
        let cf = CurseForge::new(reqwest::Client::new(), Some("clave".into())).unwrap();
        let report = cf
            .import(&mgr, Cursor::new(&pack), None, &|_, _| {})
            .await
            .unwrap();
        assert_eq!(report.instance.name, "Pack CF 2.0");
        assert_eq!(report.instance.loader.unwrap().kind, LoaderKind::Forge);
        assert!(
            mgr.game_dir(&report.instance.id)
                .join("config/x.toml")
                .exists()
        );
    }

    #[tokio::test]
    async fn lists_every_page_of_files() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let index: usize = req
                    .split("index=")
                    .nth(1)
                    .and_then(|s| s.split([' ', '&']).next()?.parse().ok())
                    .unwrap_or(0);
                // 120 archivos, el de id más alto es el más nuevo
                let files: Vec<_> = (index..(index + 50).min(120))
                    .map(|i| {
                        json!({ "id": i, "modId": 7, "displayName": "D", "fileName": "f.zip",
                            "downloadUrl": null, "fileDate": format!("2024-{i:03}") })
                    })
                    .collect();
                let body = json!({ "data": files }).to_string();
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(body.as_bytes()).await;
            }
        });
        let mut cf = CurseForge::new(reqwest::Client::new(), Some("clave".into())).unwrap();
        cf.api = api;
        let ids: Vec<u64> = cf.files(7).await.unwrap().iter().map(|f| f.id).collect();
        assert_eq!(ids, (0..120).rev().collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn blocked_files_come_from_modrinth_when_identical() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let _ = sock.read(&mut [0u8; 4096]).await;
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 200 OK\r\ncontent-length: 3\r\nconnection: close\r\n\r\nabc",
                    )
                    .await;
            }
        });
        let tmp = tempfile::tempdir().unwrap();
        let good = download::sha1_hex(b"abc");
        let wrong = "0".repeat(40);
        let file = |name: &str, sha1: Option<&str>| {
            let f = BlockedFile {
                name: name.into(),
                file_name: name.into(),
                url: String::new(),
                download_url: String::new(),
                folder: "mods".into(),
                sha1: sha1.map(Into::into),
            };
            (f, tmp.path().join(name))
        };
        let missing = vec![
            file("no-esta.jar", Some("f00")),
            file("igual.jar", Some(&good)),
            file("distinto.jar", Some(&wrong)),
            file("sin-hash.jar", None),
        ];
        let urls = HashMap::from([(good.clone(), base.clone()), (wrong.clone(), base)]);
        let left = download_from(&reqwest::Client::new(), &urls, missing).await;
        let left: Vec<&str> = left.iter().map(|f| f.file_name.as_str()).collect();
        assert_eq!(left, ["no-esta.jar", "distinto.jar", "sin-hash.jar"]);
        assert_eq!(std::fs::read(tmp.path().join("igual.jar")).unwrap(), b"abc");
        assert!(!tmp.path().join("distinto.jar").exists());
    }

    #[test]
    fn blocked_links_point_to_the_file() {
        let m: CfMod = serde_json::from_str(
            r#"{"id":7,"name":"Balloon Box","slug":"b","links":{"websiteUrl":"https://www.curseforge.com/minecraft/mc-mods/balloon-box"}}"#,
        )
        .unwrap();
        let f: CfFile = serde_json::from_str(
            r#"{"id":4715994,"modId":7,"displayName":"D","fileName":"b.jar","downloadUrl":null,"fileDate":"x"}"#,
        )
        .unwrap();
        let b = blocked_file(Some(&m), &f, "mods");
        assert_eq!(
            b.url,
            "https://www.curseforge.com/minecraft/mc-mods/balloon-box/files/4715994"
        );
        assert_eq!(
            b.download_url,
            "https://www.curseforge.com/minecraft/mc-mods/balloon-box/download/4715994"
        );
        assert_eq!(
            blocked_file(None, &f, "mods").url,
            "https://www.curseforge.com/projects/7"
        );
    }

    /// La UI lee y devuelve estos objetos en camelCase (ver `src/lib/api.ts`).
    #[test]
    fn ui_gets_camel_case() {
        let raw = r#"{"id":1,"name":"P","slug":"p","downloadCount":42.0,
            "logo":{"thumbnailUrl":"https://x/y.png"},"authors":[{"name":"a"}]}"#;
        let m: CfMod = serde_json::from_str(raw).unwrap();
        let out = serde_json::to_value(&m).unwrap();
        assert_eq!(out["downloadCount"], 42.0);
        assert_eq!(out["logo"]["thumbnailUrl"], "https://x/y.png");
        let f: CfFile = serde_json::from_str(
            r#"{"id":5,"modId":7,"displayName":"D","fileName":"f.zip","downloadUrl":"https://u","fileDate":"x"}"#,
        )
        .unwrap();
        let back: CfFile = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert_eq!(back.download_url.as_deref(), Some("https://u"));
    }

    #[test]
    fn no_key_no_client() {
        assert!(CurseForge::new(reqwest::Client::new(), None).is_none());
        assert!(CurseForge::new(reqwest::Client::new(), Some(" ".into())).is_none());
    }
}
