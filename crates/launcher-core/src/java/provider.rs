//! Proveedores de Java: cómo se pide un build a cada uno.
//!
//! Los dos proveedores abiertos son Eclipse Temurin (API de Adoptium) y Azul Zulu.
//! El runtime de Mojang no es de código abierto y se trata aparte (ver el módulo padre).

use serde::{Deserialize, Serialize};

use crate::os::{Arch, Env, OsName};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Eclipse Temurin (Adoptium). Por defecto: código abierto y con builds para todo.
    #[default]
    Temurin,
    /// Azul Zulu (OpenJDK).
    Zulu,
    /// Runtimes que descarga el launcher oficial de Mojang (no son de código abierto).
    Mojang,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Temurin, Provider::Zulu, Provider::Mojang];

    pub fn id(self) -> &'static str {
        match self {
            Self::Temurin => "temurin",
            Self::Zulu => "zulu",
            Self::Mojang => "mojang",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Temurin => "Eclipse Temurin (Adoptium)",
            Self::Zulu => "Azul Zulu",
            Self::Mojang => "Mojang (oficial)",
        }
    }

    pub fn open_source(self) -> bool {
        self != Self::Mojang
    }

    /// Versiones LTS que ofrece (y que necesita Minecraft: 8, 17, 21 y 25).
    pub fn majors(self) -> &'static [u32] {
        match self {
            Self::Temurin | Self::Zulu => &[8, 17, 21, 25],
            Self::Mojang => &[],
        }
    }
}

/// Versión de Java que piden los proveedores abiertos. Mojang usa Java 16 en
/// 1.17, pero esa versión ya no tiene mantenimiento y 17 la sustituye sin problemas.
pub fn open_major(required: u32) -> u32 {
    if required == 16 { 17 } else { required }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    Zip,
    TarGz,
}

/// Un paquete descargable concreto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub url: String,
    pub sha256: Option<String>,
    pub size: Option<u64>,
    pub version: String,
    pub archive: Archive,
}

const ADOPTIUM_API: &str = "https://api.adoptium.net";
const ZULU_API: &str = "https://api.azul.com";

fn archive_for(name: &str) -> Option<Archive> {
    let name = name.to_ascii_lowercase();
    if name.ends_with(".zip") {
        Some(Archive::Zip)
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some(Archive::TarGz)
    } else {
        None
    }
}

/// URL de la API de Adoptium con el último JRE de `major` para este sistema.
pub fn adoptium_url(base: &str, major: u32, env: &Env) -> Option<String> {
    let os = match env.os {
        OsName::Windows => "windows",
        OsName::Osx => "mac",
        OsName::Linux => "linux",
    };
    let arch = match env.arch {
        Arch::X86_64 => "x64",
        Arch::Arm64 => "aarch64",
        Arch::X86 => "x32",
    };
    Some(format!(
        "{base}/v3/assets/latest/{major}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    ))
}

#[derive(Debug, Deserialize)]
struct AdoptiumAsset {
    binary: AdoptiumBinary,
    version: AdoptiumVersion,
}

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}

#[derive(Debug, Deserialize)]
struct AdoptiumPackage {
    checksum: Option<String>,
    link: String,
    name: String,
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumVersion {
    #[serde(default)]
    semver: Option<String>,
    #[serde(default)]
    openjdk_version: Option<String>,
}

pub fn parse_adoptium(json: &[u8]) -> Result<Option<Build>> {
    let assets: Vec<AdoptiumAsset> = serde_json::from_slice(json)?;
    Ok(assets.into_iter().find_map(|a| {
        let p = a.binary.package;
        Some(Build {
            archive: archive_for(&p.name)?,
            url: p.link,
            sha256: p.checksum,
            size: p.size,
            version: a.version.semver.or(a.version.openjdk_version)?,
        })
    }))
}

/// URL de la API de Azul con el último JRE de `major` para este sistema.
pub fn zulu_url(base: &str, major: u32, env: &Env) -> Option<String> {
    let (os, archive) = match env.os {
        OsName::Windows => ("windows", "zip"),
        OsName::Osx => ("macos", "tar.gz"),
        OsName::Linux => ("linux", "tar.gz"),
    };
    let arch = match env.arch {
        Arch::X86_64 => "x64",
        Arch::Arm64 => "aarch64",
        Arch::X86 => "i686",
    };
    Some(format!(
        "{base}/metadata/v1/zulu/packages/?java_version={major}&os={os}&arch={arch}\
         &archive_type={archive}&java_package_type=jre&javafx_bundled=false\
         &latest=true&release_status=ga&page_size=1"
    ))
}

#[derive(Debug, Deserialize)]
struct ZuluPackage {
    name: String,
    download_url: String,
    #[serde(default)]
    java_version: Vec<u32>,
    #[serde(default)]
    sha256_hash: Option<String>,
}

pub fn parse_zulu(json: &[u8]) -> Result<Option<Build>> {
    let pkgs: Vec<ZuluPackage> = serde_json::from_slice(json)?;
    Ok(pkgs.into_iter().find_map(|p| {
        Some(Build {
            archive: archive_for(&p.name).or_else(|| archive_for(&p.download_url))?,
            url: p.download_url,
            sha256: p.sha256_hash.filter(|h| !h.is_empty()),
            size: None,
            version: p
                .java_version
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join("."),
        })
    }))
}

type Parser = fn(&[u8]) -> Result<Option<Build>>;

/// Pide a `provider` el último build de `major` para este sistema.
pub async fn resolve(
    http: &reqwest::Client,
    provider: Provider,
    major: u32,
    env: &Env,
) -> Result<Build> {
    resolve_at(http, provider, major, env, None).await
}

/// Como [`resolve`], pero con otra URL base para la API (pruebas).
pub async fn resolve_at(
    http: &reqwest::Client,
    provider: Provider,
    major: u32,
    env: &Env,
    base: Option<&str>,
) -> Result<Build> {
    let (url, parse): (_, Parser) = match provider {
        Provider::Temurin => (
            adoptium_url(base.unwrap_or(ADOPTIUM_API), major, env),
            parse_adoptium,
        ),
        Provider::Zulu => (zulu_url(base.unwrap_or(ZULU_API), major, env), parse_zulu),
        Provider::Mojang => {
            return Err(Error::Java(
                "el runtime de Mojang se descarga con su propio manifiesto".into(),
            ));
        }
    };
    let url = url.ok_or_else(|| {
        Error::Java(format!(
            "{} no publica Java para este sistema",
            provider.label()
        ))
    })?;
    let resp = http.get(&url).send().await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(no_build(provider, major));
    }
    let bytes = resp.error_for_status()?.bytes().await?;
    parse(&bytes)?.ok_or_else(|| no_build(provider, major))
}

fn no_build(provider: Provider, major: u32) -> Error {
    Error::Java(format!(
        "{} no tiene Java {major} para este sistema",
        provider.label()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(os: OsName, arch: Arch) -> Env {
        Env {
            os,
            arch,
            features: HashMap::new(),
        }
    }

    #[test]
    fn adoptium_urls_per_platform() {
        let u = adoptium_url("https://x", 21, &env(OsName::Osx, Arch::Arm64)).unwrap();
        assert_eq!(
            u,
            "https://x/v3/assets/latest/21/hotspot?architecture=aarch64&image_type=jre&os=mac&vendor=eclipse"
        );
        let u = adoptium_url("https://x", 8, &env(OsName::Windows, Arch::X86_64)).unwrap();
        assert!(u.contains("architecture=x64") && u.contains("os=windows"));
    }

    #[test]
    fn zulu_urls_per_platform() {
        let u = zulu_url("https://x", 17, &env(OsName::Windows, Arch::X86_64)).unwrap();
        assert!(u.contains("os=windows") && u.contains("archive_type=zip"));
        assert!(u.contains("java_package_type=jre") && u.contains("java_version=17"));
        let u = zulu_url("https://x", 17, &env(OsName::Linux, Arch::Arm64)).unwrap();
        assert!(u.contains("arch=aarch64") && u.contains("archive_type=tar.gz"));
    }

    #[test]
    fn parses_adoptium_response() {
        let raw = r#"[{
            "binary":{"architecture":"x64","image_type":"jre","os":"linux","package":{
                "checksum":"abc123","link":"https://github.com/adoptium/x.tar.gz",
                "name":"OpenJDK21U-jre_x64_linux_hotspot_21.0.5_11.tar.gz","size":50000000}},
            "release_name":"jdk-21.0.5+11",
            "version":{"major":21,"semver":"21.0.5+11.0.LTS","openjdk_version":"21.0.5+11-LTS"}}]"#;
        let b = parse_adoptium(raw.as_bytes()).unwrap().unwrap();
        assert_eq!(b.url, "https://github.com/adoptium/x.tar.gz");
        assert_eq!(b.sha256.as_deref(), Some("abc123"));
        assert_eq!(b.size, Some(50_000_000));
        assert_eq!(b.version, "21.0.5+11.0.LTS");
        assert_eq!(b.archive, Archive::TarGz);
        assert_eq!(parse_adoptium(b"[]").unwrap(), None);
    }

    #[test]
    fn parses_zulu_response() {
        let raw = r#"[{"name":"zulu17.54.21-ca-jre17.0.13-win_x64.zip",
            "download_url":"https://cdn.azul.com/zulu/bin/zulu17.zip",
            "java_version":[17,0,13],"sha256_hash":"deadbeef"}]"#;
        let b = parse_zulu(raw.as_bytes()).unwrap().unwrap();
        assert_eq!(b.version, "17.0.13");
        assert_eq!(b.archive, Archive::Zip);
        assert_eq!(b.sha256.as_deref(), Some("deadbeef"));
        assert_eq!(parse_zulu(b"[]").unwrap(), None);
        // sin hash la descarga sigue siendo posible
        let raw =
            r#"[{"name":"z.tar.gz","download_url":"https://x/z.tar.gz","java_version":[8,0,432]}]"#;
        assert_eq!(parse_zulu(raw.as_bytes()).unwrap().unwrap().sha256, None);
    }

    #[test]
    fn open_major_replaces_java_16() {
        assert_eq!(open_major(16), 17);
        assert_eq!(open_major(8), 8);
        assert_eq!(open_major(21), 21);
    }
}
