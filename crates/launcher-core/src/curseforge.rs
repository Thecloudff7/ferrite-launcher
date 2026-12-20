//! Modpacks de CurseForge.
//!
//! La API (<https://docs.curseforge.com/rest-api/>) exige una clave. Un modpack
//! es un zip con `manifest.json` (versión, loader y lista de `projectID`/`fileID`)
//! y una carpeta `overrides/`. Algunos autores no permiten descargar sus mods
//! desde launchers de terceros: esos se devuelven aparte para bajarlos a mano.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::download::{self, Download};
use crate::instance::{Instance, InstanceManager};
use crate::loader::{LoaderKind, LoaderSpec};
use crate::modrinth::{extract_dirs, safe_join};
use crate::{Error, Result};

const API: &str = "https://api.curseforge.com/v1";
const MINECRAFT: &str = "432";
const CLASS_MODPACK: &str = "4471";

#[derive(Debug, Clone)]
pub struct CurseForge {
    http: reqwest::Client,
    key: String,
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
            .map(|h| h.value.clone())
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
#[derive(Debug, Clone, Serialize)]
pub struct BlockedFile {
    pub name: String,
    pub file_name: String,
    /// Página de ese archivo en la web de CurseForge.
    pub url: String,
    /// Enlace que abre la web y empieza la descarga de ese archivo.
    pub download_url: String,
    /// Carpeta de la instancia donde hay que dejarlo.
    pub folder: String,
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

/// Lee la clave guardada por el usuario (`None` si no hay o está vacía).
pub async fn load_user_key(path: &Path) -> Option<String> {
    let key = tokio::fs::read_to_string(path).await.ok()?;
    let key = key.trim();
    (!key.is_empty()).then(|| key.to_owned())
}

/// Guarda la clave del usuario, o la borra con `None`. En Unix el archivo
/// queda solo legible por el usuario (0600).
pub async fn save_user_key(path: &Path, key: Option<&str>) -> Result<()> {
    use tokio::io::AsyncWriteExt;

    let Some(key) = key.map(str::trim).filter(|k| !k.is_empty()) else {
        return match tokio::fs::remove_file(path).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    };
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let mut opts = tokio::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut file = opts.open(path).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .await?;
    }
    file.write_all(key.as_bytes()).await?;
    file.flush().await?;
    Ok(())
}

impl CurseForge {
    /// Comprueba que la API acepta la clave.
    pub async fn verify(&self) -> Result<()> {
        let res = self
            .http
            .get(format!("{API}/games/{MINECRAFT}"))
            .header("x-api-key", &self.key)
            .send()
            .await?;
        check_key(&res)?;
        res.error_for_status()?;
        Ok(())
    }

    /// Devuelve `None` si no hay clave configurada.
    pub fn new(http: reqwest::Client, key: Option<String>) -> Option<Self> {
        let key = key.filter(|k| !k.trim().is_empty())?;
        Some(Self {
            http,
            key: key.trim().to_owned(),
        })
    }

    async fn get<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T> {
        let res = self
            .http
            .get(format!("{API}{path}"))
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
            .post(format!("{API}{path}"))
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
        let mut files: Vec<CfFile> = self
            .get(&format!("/mods/{mod_id}/files"), &[("pageSize", "50")])
            .await?;
        files.retain(|f| !f.is_server_pack);
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files)
    }

    pub async fn download_pack(&self, file: &CfFile) -> Result<Vec<u8>> {
        let url = file.download_url.as_ref().ok_or_else(|| {
            Error::Other("el autor de este modpack no permite descargarlo desde launchers".into())
        })?;
        let bytes = self
            .http
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        if let Some(expected) = file.sha1() {
            let got = download::sha1_hex(&bytes);
            if !got.eq_ignore_ascii_case(&expected) {
                return Err(Error::HashMismatch {
                    url: url.clone(),
                    expected,
                    got,
                });
            }
        }
        Ok(bytes.to_vec())
    }

    /// Crea una instancia a partir del zip de un modpack de CurseForge.
    pub async fn import(
        &self,
        instances: &InstanceManager,
        bytes: &[u8],
        group: Option<String>,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<ImportReport> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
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
            let mut blocked = Vec::new();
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
                        None => blocked.push(blocked_file(m, f, folder)),
                    }
                }
                download::download_all(&self.http, downloads, progress).await?;
            }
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

fn read_manifest(zip: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Result<Manifest> {
    let mut raw = String::new();
    zip.by_name("manifest.json")
        .map_err(|_| Error::Other("no es un modpack de CurseForge (falta manifest.json)".into()))?
        .read_to_string(&mut raw)?;
    Ok(serde_json::from_str(&raw)?)
}

/// `true` si el zip parece un modpack de CurseForge (para distinguirlo de un .mrpack).
pub fn is_curseforge_pack(bytes: &[u8]) -> bool {
    zip::ZipArchive::new(Cursor::new(bytes)).is_ok_and(|mut z| z.by_name("manifest.json").is_ok())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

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
        assert!(is_curseforge_pack(&pack));
        let cf = CurseForge::new(reqwest::Client::new(), Some("clave".into())).unwrap();
        let report = cf.import(&mgr, &pack, None, &|_, _| {}).await.unwrap();
        assert_eq!(report.instance.name, "Pack CF 2.0");
        assert_eq!(report.instance.loader.unwrap().kind, LoaderKind::Forge);
        assert!(
            mgr.game_dir(&report.instance.id)
                .join("config/x.toml")
                .exists()
        );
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

    #[tokio::test]
    async fn saves_and_removes_user_key() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub/curseforge_key");
        assert_eq!(load_user_key(&path).await, None);
        save_user_key(&path, Some("  abc  ")).await.unwrap();
        assert_eq!(load_user_key(&path).await.as_deref(), Some("abc"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        save_user_key(&path, None).await.unwrap();
        assert!(!path.exists());
        save_user_key(&path, Some(" ")).await.unwrap();
        assert_eq!(load_user_key(&path).await, None);
    }

    #[test]
    fn no_key_no_client() {
        assert!(CurseForge::new(reqwest::Client::new(), None).is_none());
        assert!(CurseForge::new(reqwest::Client::new(), Some(" ".into())).is_none());
    }
}
