//! Forge y NeoForge (versiones modernas: Forge 1.13+ y todo NeoForge).
//!
//! Ambos se distribuyen como un "installer" jar que contiene:
//! - `version.json`: perfil que hereda de vanilla (como Fabric)
//! - `install_profile.json`: librerías extra, datos y una lista de *processors*
//! - `maven/` y `data/`: archivos incrustados
//!
//! Los processors son programas Java que parchean el cliente vanilla y generan
//! los jars finales de Forge. Los ejecutamos igual que el instalador oficial.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::download::{self, Download};
use crate::loader::{LoaderKind, LoaderSpec};
use crate::meta::VersionInfo;
use crate::meta::version::{Library, maven_path};
use crate::{Error, Result};

const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";

// ---------- Versiones disponibles ----------

fn metadata_url(kind: LoaderKind) -> &'static str {
    match kind {
        LoaderKind::Forge => {
            "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml"
        }
        _ => "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
    }
}

/// Extrae `<version>…</version>` de un maven-metadata.xml.
fn parse_metadata(xml: &str) -> Vec<String> {
    xml.split("<version>")
        .skip(1)
        .filter_map(|s| s.split_once("</version>").map(|(v, _)| v.trim().to_owned()))
        .collect()
}

/// Prefijo de versión de NeoForge para una versión de Minecraft:
/// 1.21.1 -> "21.1.", 1.21 -> "21.0.", 26.1 -> "26.1."
fn neoforge_prefix(mc: &str) -> String {
    let parts: Vec<&str> = mc.split('.').collect();
    match parts.as_slice() {
        ["1", minor] => format!("{minor}.0."),
        ["1", minor, patch] => format!("{minor}.{patch}."),
        _ => format!("{mc}."),
    }
}

fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// Versiones del loader para `mc`, de la más nueva a la más vieja.
/// Para Forge se devuelve solo la parte del loader (`52.0.16`).
pub async fn versions_for(
    http: &reqwest::Client,
    kind: LoaderKind,
    mc: &str,
) -> Result<Vec<String>> {
    let xml = http
        .get(metadata_url(kind))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let mut versions: Vec<String> = match kind {
        LoaderKind::Forge => {
            let prefix = format!("{mc}-");
            parse_metadata(&xml)
                .into_iter()
                .filter_map(|v| v.strip_prefix(&prefix).map(str::to_owned))
                .collect()
        }
        _ => {
            let prefix = neoforge_prefix(mc);
            parse_metadata(&xml)
                .into_iter()
                .filter(|v| v.starts_with(&prefix))
                .collect()
        }
    };
    versions.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
    Ok(versions)
}

pub fn is_stable(v: &str) -> bool {
    !v.contains("beta") && !v.contains("alpha") && !v.contains("rc")
}

/// ¿Es un Forge anterior a 1.13 (instalador antiguo, sin processors)?
pub fn is_legacy(kind: LoaderKind, mc: &str) -> bool {
    kind == LoaderKind::Forge
        && mc
            .split('.')
            .nth(1)
            .and_then(|m| m.parse::<u32>().ok())
            .is_some_and(|m| m < 13)
}

/// Nombres posibles de la versión de Forge en el Maven. Algunas versiones viejas
/// (1.7.10, 1.8, 1.8.9...) llevan el sufijo de Minecraft: `1.7.10-10.13.4.1614-1.7.10`,
/// pero Prism y otros guardan solo `10.13.4.1614`.
fn forge_full_names(spec: &LoaderSpec, mc: &str) -> Vec<String> {
    let v = &spec.version;
    let suffix = format!("-{mc}");
    if let Some(base) = v.strip_suffix(&suffix) {
        vec![format!("{mc}-{v}"), format!("{mc}-{base}")]
    } else {
        vec![format!("{mc}-{v}"), format!("{mc}-{v}{suffix}")]
    }
}

/// URLs candidatas del installer, por orden de preferencia.
fn installer_urls(spec: &LoaderSpec, mc: &str) -> Vec<String> {
    match spec.kind {
        LoaderKind::Forge => forge_full_names(spec, mc)
            .into_iter()
            .map(|full| {
                format!("{FORGE_MAVEN}/net/minecraftforge/forge/{full}/forge-{full}-installer.jar")
            })
            .collect(),
        _ => vec![installer_url(spec, mc)],
    }
}

fn installer_url(spec: &LoaderSpec, mc: &str) -> String {
    match spec.kind {
        LoaderKind::Forge => {
            let full = format!("{mc}-{}", spec.version);
            format!("{FORGE_MAVEN}/net/minecraftforge/forge/{full}/forge-{full}-installer.jar")
        }
        _ => {
            let v = &spec.version;
            format!("{NEOFORGE_MAVEN}/net/neoforged/neoforge/{v}/neoforge-{v}-installer.jar")
        }
    }
}

/// Lee el `install_profile.json` antiguo. Devuelve el `versionInfo` (ya normalizado,
/// como texto y como perfil) y, si lo hay, `(coordenada, archivo dentro del installer)` del jar universal.
type LegacyProfile = (String, VersionInfo, Option<(String, String)>);

fn parse_legacy_profile(raw: &str) -> Result<LegacyProfile> {
    let mut root: serde_json::Value = serde_json::from_str(raw)?;
    let universal = root.get("install").and_then(|i| {
        Some((
            i.get("path")?.as_str()?.to_owned(),
            i.get("filePath")?.as_str()?.to_owned(),
        ))
    });
    let mut info = root
        .get_mut("versionInfo")
        .map(serde_json::Value::take)
        .ok_or_else(|| Error::Other("el instalador de Forge no trae versionInfo".into()))?;
    // Los repositorios antiguos de Forge ya no existen por http.
    if let Some(libs) = info.get_mut("libraries").and_then(|l| l.as_array_mut()) {
        for lib in libs {
            if let Some(url) = lib.get("url").and_then(|u| u.as_str())
                && url.contains("files.minecraftforge.net")
            {
                lib["url"] = format!("{FORGE_MAVEN}/").into();
            }
        }
    }
    let text = serde_json::to_string(&info)?;
    let version: VersionInfo = serde_json::from_value(info)?;
    Ok((text, version, universal))
}

// ---------- install_profile.json ----------

#[derive(Debug, Deserialize)]
struct SidedValue {
    client: String,
}

#[derive(Debug, Deserialize)]
struct Processor {
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
    #[serde(default)]
    sides: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct InstallProfile {
    #[serde(default)]
    spec: u32,
    #[serde(default)]
    data: HashMap<String, SidedValue>,
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
    /// Ruta del version.json dentro del installer.
    json: Option<String>,
}

/// Contexto de una instalación.
pub struct ForgeInstall<'a> {
    pub http: &'a reqwest::Client,
    pub versions_dir: &'a Path,
    pub libraries_dir: &'a Path,
    pub client_jar: &'a Path,
    pub java: &'a Path,
}

impl ForgeInstall<'_> {
    /// Instala Forge/NeoForge (si no lo estaba) y devuelve su perfil.
    pub async fn run(
        &self,
        spec: &LoaderSpec,
        mc: &str,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<VersionInfo> {
        let dir = self
            .versions_dir
            .join(format!("{}-{}-{mc}", spec.kind.name(), spec.version));
        let profile_path = dir.join("version.json");
        let done_marker = dir.join(".installed");
        if done_marker.exists()
            && let Ok(bytes) = tokio::fs::read(&profile_path).await
        {
            return Ok(serde_json::from_slice(&bytes)?);
        }

        // 1. Installer
        let installer_path = dir.join("installer.jar");
        let mut last = None;
        for url in installer_urls(spec, mc) {
            match download::download_one(self.http, &Download::new(&url, &installer_path)).await {
                Ok(()) => {
                    last = None;
                    break;
                }
                Err(Error::Http(ref h)) if h.status() == Some(reqwest::StatusCode::NOT_FOUND) => {
                    last = Some(Error::Other(format!(
                        "{} {} no existe para Minecraft {mc}",
                        spec.kind.name(),
                        spec.version
                    )));
                }
                Err(other) => return Err(other),
            }
        }
        if let Some(e) = last {
            return Err(e);
        }
        let jar = tokio::fs::read(&installer_path).await?;
        let mut zip = zip::ZipArchive::new(Cursor::new(jar.as_slice()))?;

        if is_legacy(spec.kind, mc) {
            return self
                .run_legacy(&mut zip, &dir, &profile_path, &done_marker)
                .await;
        }

        let install: InstallProfile =
            serde_json::from_str(&read_entry(&mut zip, "install_profile.json")?)?;
        if install.spec == 0 && install.processors.is_empty() && install.json.is_none() {
            return Err(Error::Other(
                "esta versión de Forge usa el instalador antiguo (antes de 1.13), que todavía no está soportado".into(),
            ));
        }
        let json_name = install
            .json
            .as_deref()
            .unwrap_or("/version.json")
            .trim_start_matches('/');
        let version_raw = read_entry(&mut zip, json_name)?;
        let version: VersionInfo = serde_json::from_str(&version_raw)?;

        // 2. Librerías del instalador y del perfil (algunas vienen dentro del jar)
        let mut downloads = Vec::new();
        for lib in install.libraries.iter().chain(&version.libraries) {
            let Some(rel) = lib
                .downloads
                .artifact
                .as_ref()
                .and_then(|a| a.path.clone())
                .or_else(|| maven_path(&lib.name, None))
            else {
                continue;
            };
            let path = self.libraries_dir.join(&rel);
            let url = lib
                .downloads
                .artifact
                .as_ref()
                .map(|a| a.url.clone())
                .unwrap_or_default();
            if url.is_empty() {
                // Incrustada en el installer (o la genera un processor).
                if !path.exists()
                    && let Ok(bytes) = read_entry_bytes(&mut zip, &format!("maven/{rel}"))
                {
                    download::write_atomic(&path, &bytes).await?;
                }
                continue;
            }
            let mut d = Download::new(url, path);
            if let Some(a) = &lib.downloads.artifact {
                d = d.sha1(&a.sha1).size(a.size);
            }
            downloads.push(d);
        }
        // Archivos sueltos del installer bajo maven/ (forge universal, etc.)
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if let Some(rel) = entry.name().strip_prefix("maven/").map(str::to_owned)
                && !entry.is_dir()
            {
                let path = self.libraries_dir.join(&rel);
                if !path.exists() {
                    let mut buf = Vec::new();
                    entry.read_to_end(&mut buf)?;
                    drop(entry);
                    download::write_atomic(&path, &buf).await?;
                }
            }
        }
        download::download_all(self.http, downloads, progress).await?;

        // 3. Datos para los processors
        let data_dir = dir.join("data");
        let mut data: HashMap<String, String> = HashMap::new();
        for (key, value) in &install.data {
            let v = &value.client;
            let resolved = if let Some(lib) = v.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
            {
                self.lib_path(lib)?.display().to_string()
            } else if let Some(lit) = v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
                lit.to_owned()
            } else if v.starts_with('/') {
                let bytes = read_entry_bytes(&mut zip, v.trim_start_matches('/'))?;
                let dest = data_dir.join(v.trim_start_matches('/'));
                download::write_atomic(&dest, &bytes).await?;
                dest.display().to_string()
            } else {
                v.clone()
            };
            data.insert(key.clone(), resolved);
        }
        data.insert("SIDE".into(), "client".into());
        data.insert(
            "MINECRAFT_JAR".into(),
            self.client_jar.display().to_string(),
        );
        data.insert("MINECRAFT_VERSION".into(), mc.to_owned());
        data.insert("ROOT".into(), dir.display().to_string());
        data.insert("INSTALLER".into(), installer_path.display().to_string());
        data.insert(
            "LIBRARY_DIR".into(),
            self.libraries_dir.display().to_string(),
        );
        drop(zip);

        // 4. Processors
        let client_procs: Vec<&Processor> = install
            .processors
            .iter()
            .filter(|p| {
                p.sides
                    .as_ref()
                    .is_none_or(|s| s.iter().any(|s| s == "client"))
            })
            .collect();
        let total = client_procs.len() as u64;
        progress(0, total);
        for (i, proc) in client_procs.iter().enumerate() {
            self.run_processor(proc, &data).await?;
            progress(i as u64 + 1, total);
        }

        download::write_atomic(&profile_path, version_raw.as_bytes()).await?;
        tokio::fs::write(&done_marker, b"").await?;
        let _ = tokio::fs::remove_dir_all(&data_dir).await;
        Ok(version)
    }

    /// Forge anterior a 1.13: el installer trae `install_profile.json` con el perfil
    /// (`versionInfo`) y el jar "universal" de Forge; no hay processors.
    async fn run_legacy(
        &self,
        zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
        _dir: &Path,
        profile_path: &Path,
        done_marker: &Path,
    ) -> Result<VersionInfo> {
        let raw = read_entry(zip, "install_profile.json")?;
        let (version_raw, version, universal) = parse_legacy_profile(&raw)?;
        if let Some((coord, file)) = universal {
            let rel = maven_path(&coord, None)
                .ok_or_else(|| Error::Other(format!("coordenada Maven inválida: {coord}")))?;
            let dest = self.libraries_dir.join(rel);
            if !dest.exists() {
                let bytes = read_entry_bytes(zip, &file)?;
                download::write_atomic(&dest, &bytes).await?;
            }
        }
        download::write_atomic(profile_path, version_raw.as_bytes()).await?;
        tokio::fs::write(done_marker, b"").await?;
        Ok(version)
    }

    fn lib_path(&self, coord: &str) -> Result<PathBuf> {
        maven_path(coord, None)
            .map(|rel| self.libraries_dir.join(rel))
            .ok_or_else(|| Error::Other(format!("coordenada Maven inválida: {coord}")))
    }

    /// Sustituye `{CLAVE}` y `[coordenada]` en un argumento de processor.
    fn substitute(&self, arg: &str, data: &HashMap<String, String>) -> Result<String> {
        if let Some(coord) = arg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return Ok(self.lib_path(coord)?.display().to_string());
        }
        let mut out = String::new();
        let mut rest = arg;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let Some(end) = rest[start..].find('}') else {
                break;
            };
            let key = &rest[start + 1..start + end];
            match data.get(key) {
                Some(v) => out.push_str(v),
                None => out.push_str(&rest[start..=start + end]),
            }
            rest = &rest[start + end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    /// `true` si todas las salidas esperadas existen con el hash correcto.
    async fn outputs_ok(&self, proc: &Processor, data: &HashMap<String, String>) -> Result<bool> {
        if proc.outputs.is_empty() {
            return Ok(false);
        }
        for (file, sha) in &proc.outputs {
            let path = self.substitute(file, data)?;
            let expected = self.substitute(sha, data)?;
            let expected = expected.trim_matches('\'');
            match tokio::fs::read(&path).await {
                Ok(bytes) if download::sha1_hex(&bytes).eq_ignore_ascii_case(expected) => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    async fn run_processor(&self, proc: &Processor, data: &HashMap<String, String>) -> Result<()> {
        if self.outputs_ok(proc, data).await? {
            return Ok(());
        }
        let jar = self.lib_path(&proc.jar)?;
        let main_class = main_class_of(&jar)?;
        let mut cp = vec![jar];
        for c in &proc.classpath {
            cp.push(self.lib_path(c)?);
        }
        let sep = if cfg!(windows) { ";" } else { ":" };
        let cp = cp
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(sep);
        let args = proc
            .args
            .iter()
            .map(|a| self.substitute(a, data))
            .collect::<Result<Vec<_>>>()?;

        let mut cmd = tokio::process::Command::new(self.java);
        cmd.arg("-cp").arg(&cp).arg(&main_class).args(&args);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let out = cmd.output().await?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = stderr.lines().rev().take(15).collect();
            return Err(Error::Other(format!(
                "falló el processor {main_class} de Forge:\n{}",
                tail.into_iter().rev().collect::<Vec<_>>().join("\n")
            )));
        }
        if !proc.outputs.is_empty() && !self.outputs_ok(proc, data).await? {
            return Err(Error::Other(format!(
                "el processor {main_class} generó archivos con hash incorrecto"
            )));
        }
        Ok(())
    }
}

fn read_entry_bytes(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>> {
    let mut entry = zip
        .by_name(name)
        .map_err(|_| Error::Other(format!("falta {name} en el instalador")))?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<String> {
    String::from_utf8(read_entry_bytes(zip, name)?).map_err(|e| Error::Other(e.to_string()))
}

/// Lee `Main-Class` del MANIFEST de un jar.
fn main_class_of(jar: &Path) -> Result<String> {
    let file = std::fs::File::open(jar)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut manifest = String::new();
    zip.by_name("META-INF/MANIFEST.MF")?
        .read_to_string(&mut manifest)?;
    manifest
        .lines()
        .find_map(|l| l.strip_prefix("Main-Class:"))
        .map(|s| s.trim().to_owned())
        .ok_or_else(|| Error::Other(format!("{} no tiene Main-Class", jar.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_parsing_and_sorting() {
        let xml = "<metadata><versioning><versions>\
            <version>21.1.9</version><version>21.1.77</version><version>21.0.5-beta</version>\
            <version>20.4.1</version></versions></versioning></metadata>";
        let all = parse_metadata(xml);
        assert_eq!(all.len(), 4);
        let mut v: Vec<String> = all
            .into_iter()
            .filter(|v| v.starts_with(&neoforge_prefix("1.21.1")))
            .collect();
        v.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
        assert_eq!(v, ["21.1.77", "21.1.9"]);
    }

    #[test]
    fn neoforge_prefixes() {
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.1"), "26.1.");
    }

    #[test]
    fn legacy_names_resolve_with_or_without_suffix() {
        let mk = |v: &str| LoaderSpec {
            kind: LoaderKind::Forge,
            version: v.into(),
        };
        let a = installer_urls(&mk("10.13.4.1614"), "1.7.10");
        assert!(
            a[0].ends_with("forge/1.7.10-10.13.4.1614/forge-1.7.10-10.13.4.1614-installer.jar")
        );
        assert!(a[1].ends_with(
            "forge/1.7.10-10.13.4.1614-1.7.10/forge-1.7.10-10.13.4.1614-1.7.10-installer.jar"
        ));
        let b = installer_urls(&mk("10.13.4.1614-1.7.10"), "1.7.10");
        assert!(b[0].contains("1.7.10-10.13.4.1614-1.7.10/"));
        assert!(
            b[1].ends_with("forge/1.7.10-10.13.4.1614/forge-1.7.10-10.13.4.1614-installer.jar")
        );
        assert!(is_legacy(LoaderKind::Forge, "1.7.10"));
        assert!(!is_legacy(LoaderKind::Forge, "1.20.1"));
        assert!(!is_legacy(LoaderKind::NeoForge, "1.12"));
    }

    #[test]
    fn legacy_profile_parses() {
        let raw = r#"{"install":{"path":"net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10",
            "filePath":"forge-1.7.10-10.13.4.1614-1.7.10-universal.jar"},
          "versionInfo":{"id":"1.7.10-Forge10.13.4.1614-1.7.10","mainClass":"net.minecraft.launchwrapper.Launch",
           "minecraftArguments":"--tweakClass cpw.mods.fml.common.launcher.FMLTweaker",
           "libraries":[{"name":"net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10","url":"http://files.minecraftforge.net/maven/"}]}}"#;
        let (text, v, uni) = parse_legacy_profile(raw).unwrap();
        assert_eq!(v.main_class, "net.minecraft.launchwrapper.Launch");
        assert!(text.contains("https://maven.minecraftforge.net/"));
        assert_eq!(
            uni.unwrap().1,
            "forge-1.7.10-10.13.4.1614-1.7.10-universal.jar"
        );
    }

    #[test]
    fn installer_urls_modern() {
        let f = LoaderSpec {
            kind: LoaderKind::Forge,
            version: "52.0.16".into(),
        };
        assert_eq!(
            installer_url(&f, "1.21.1"),
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.21.1-52.0.16/forge-1.21.1-52.0.16-installer.jar"
        );
        let n = LoaderSpec {
            kind: LoaderKind::NeoForge,
            version: "21.1.77".into(),
        };
        assert!(
            installer_url(&n, "1.21.1")
                .ends_with("neoforge/21.1.77/neoforge-21.1.77-installer.jar")
        );
    }

    #[test]
    fn substitution() {
        let fi = ForgeInstall {
            http: &reqwest::Client::new(),
            versions_dir: Path::new("/v"),
            libraries_dir: Path::new("/l"),
            client_jar: Path::new("/c.jar"),
            java: Path::new("java"),
        };
        let data = HashMap::from([("MINECRAFT_JAR".to_owned(), "/c.jar".to_owned())]);
        assert_eq!(fi.substitute("{MINECRAFT_JAR}", &data).unwrap(), "/c.jar");
        assert_eq!(
            fi.substitute("--x={MINECRAFT_JAR}!", &data).unwrap(),
            "--x=/c.jar!"
        );
        assert_eq!(
            fi.substitute("[net.minecraft:client:1.21.1-2024:mappings@txt]", &data)
                .unwrap(),
            Path::new("/l")
                .join("net/minecraft/client/1.21.1-2024/client-1.21.1-2024-mappings.txt")
                .display()
                .to_string()
        );
    }
}
