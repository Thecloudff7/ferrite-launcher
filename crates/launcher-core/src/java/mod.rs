//! Java para el juego.
//!
//! - [`provider`]: de dónde se descargan los runtimes (Eclipse Temurin de Adoptium,
//!   Azul Zulu) y cómo se pide cada build.
//! - [`managed`]: los Javas que instala el propio launcher y la elección automática
//!   del que necesita cada versión de Minecraft.
//! - [`detect`]: busca los Javas ya instalados en el sistema para reutilizarlos.
//! - [`config`]: preferencias globales (proveedor, usar o no el Java del sistema).
//!
//! Este módulo conserva además los runtimes oficiales de Mojang: cada versión del
//! juego indica qué componente necesita (`jre-legacy` = Java 8,
//! `java-runtime-delta` = Java 21...) y se descargan igual que en el launcher oficial.

pub mod config;
pub mod detect;
pub mod managed;
pub mod provider;

pub use config::JavaConfig;
pub use provider::Provider;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::download::{self, Download};
use crate::os::{Env, OsName};
use crate::{Error, Result};

const RUNTIMES_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Debug, Deserialize)]
struct ManifestRef {
    url: String,
    sha1: String,
}

#[derive(Debug, Deserialize)]
struct RuntimeEntry {
    manifest: ManifestRef,
}

/// plataforma -> componente -> entradas
type RuntimeIndex = HashMap<String, HashMap<String, Vec<RuntimeEntry>>>;

#[derive(Debug, Deserialize)]
struct RawDownload {
    sha1: String,
    size: u64,
    url: String,
}

#[derive(Debug, Deserialize)]
struct FileDownloads {
    raw: RawDownload,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum RuntimeFile {
    File {
        #[serde(default)]
        executable: bool,
        downloads: FileDownloads,
    },
    Directory,
    Link {
        target: String,
    },
}

#[derive(Debug, Deserialize)]
struct RuntimeManifest {
    files: HashMap<String, RuntimeFile>,
}

/// Ruta al ejecutable de Java dentro de un runtime instalado.
pub fn java_executable(runtime_dir: &Path, os: OsName) -> PathBuf {
    match os {
        OsName::Windows => runtime_dir.join("bin").join("javaw.exe"),
        OsName::Osx => runtime_dir.join("jre.bundle/Contents/Home/bin/java"),
        OsName::Linux => runtime_dir.join("bin").join("java"),
    }
}

/// Runtime de Mojang ya instalado (sin red), si lo hay.
pub fn installed_runtime(java_root: &Path, component: &str, env: &Env) -> Option<PathBuf> {
    let dir = java_root.join(component);
    let exe = java_executable(&dir, env.os);
    (dir.join(".complete").exists() && exe.exists()).then_some(exe)
}

/// Instala (o comprueba) el runtime `component` en `java_root/component` y
/// devuelve la ruta al ejecutable `java`.
pub async fn ensure_runtime(
    http: &reqwest::Client,
    java_root: &Path,
    component: &str,
    env: &Env,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<PathBuf> {
    let dir = java_root.join(component);
    let exe = java_executable(&dir, env.os);
    let marker = dir.join(".complete");
    if marker.exists() && exe.exists() {
        return Ok(exe);
    }

    let platform = env.java_platform().ok_or_else(|| {
        Error::Java(
            "Mojang no publica Java para este sistema; elige una ruta de Java en la instancia"
                .into(),
        )
    })?;

    let index: RuntimeIndex = http
        .get(RUNTIMES_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let entry = index
        .get(platform)
        .and_then(|p| p.get(component))
        .and_then(|v| v.first())
        .ok_or_else(|| Error::Java(format!("no hay runtime {component} para {platform}")))?;

    let bytes = http
        .get(&entry.manifest.url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let got = download::sha1_hex(&bytes);
    if !got.eq_ignore_ascii_case(&entry.manifest.sha1) {
        return Err(Error::HashMismatch {
            url: entry.manifest.url.clone(),
            expected: entry.manifest.sha1.clone(),
            got,
        });
    }
    let manifest: RuntimeManifest = serde_json::from_slice(&bytes)?;

    let mut files = Vec::new();
    let mut links = Vec::new();
    for (rel, file) in manifest.files {
        let path = dir.join(&rel);
        match file {
            RuntimeFile::Directory => tokio::fs::create_dir_all(&path).await?,
            RuntimeFile::File {
                executable,
                downloads,
            } => files.push(
                Download::new(downloads.raw.url, path)
                    .sha1(downloads.raw.sha1)
                    .size(downloads.raw.size)
                    .executable(executable),
            ),
            RuntimeFile::Link { target } => links.push((path, target)),
        }
    }
    download::download_all(http, files, progress).await?;

    #[cfg(unix)]
    for (path, target) in links {
        if tokio::fs::symlink_metadata(&path).await.is_ok() {
            continue;
        }
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::symlink(target, &path).await?;
    }
    #[cfg(not(unix))]
    let _ = links;

    if !exe.exists() {
        return Err(Error::Java(format!(
            "el runtime se instaló pero falta {}",
            exe.display()
        )));
    }
    tokio::fs::write(&marker, b"").await?;
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_runtime_manifest() {
        let raw = r#"{"files":{
            "bin":{"type":"directory"},
            "bin/java":{"type":"file","executable":true,"downloads":{"raw":{"sha1":"a","size":1,"url":"https://x/java"}}},
            "lib/libjli.so":{"type":"link","target":"../x/libjli.so"}}}"#;
        let m: RuntimeManifest = serde_json::from_str(raw).unwrap();
        assert!(matches!(
            m.files["bin/java"],
            RuntimeFile::File {
                executable: true,
                ..
            }
        ));
        assert!(matches!(m.files["bin"], RuntimeFile::Directory));
    }

    #[test]
    fn executable_paths() {
        let d = Path::new("/j/jre-legacy");
        assert!(java_executable(d, OsName::Windows).ends_with("bin/javaw.exe"));
        assert!(java_executable(d, OsName::Osx).ends_with("Contents/Home/bin/java"));
    }
}
