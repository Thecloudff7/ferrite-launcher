//! Modloaders basados en perfiles: Fabric y Quilt.
//!
//! Sus servidores de metadatos devuelven un JSON de versión con `inheritsFrom`
//! apuntando a la versión vanilla. Lo combinamos con el JSON vanilla:
//! librerías del loader + vanilla, `mainClass` del loader y argumentos sumados.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::download;
use crate::meta::VersionInfo;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Fabric,
    Quilt,
    Forge,
    #[serde(rename = "neoforge")]
    NeoForge,
}

impl LoaderKind {
    fn meta_base(self) -> &'static str {
        match self {
            Self::Quilt => "https://meta.quiltmc.org/v3",
            _ => "https://meta.fabricmc.net/v2",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
        }
    }

    /// Forge y NeoForge se instalan ejecutando su instalador (ver `forge.rs`).
    pub fn uses_installer(self) -> bool {
        matches!(self, Self::Forge | Self::NeoForge)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoaderSpec {
    pub kind: LoaderKind,
    /// Versión del loader (`0.16.9`).
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoaderVersion {
    pub version: String,
    /// Quilt no marca versiones estables; ahí se deduce de si es beta.
    #[serde(default)]
    pub stable: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct LoaderEntry {
    loader: LoaderVersion,
}

impl LoaderVersion {
    pub fn is_stable(&self) -> bool {
        self.stable.unwrap_or_else(|| !self.version.contains('-'))
    }
}

/// Versiones del loader compatibles con una versión de Minecraft, de la más nueva a la más vieja.
pub async fn versions_for(
    http: &reqwest::Client,
    kind: LoaderKind,
    mc: &str,
) -> Result<Vec<LoaderVersion>> {
    if kind.uses_installer() {
        let versions = crate::forge::versions_for(http, kind, mc).await?;
        return Ok(versions
            .into_iter()
            .map(|v| LoaderVersion {
                stable: Some(crate::forge::is_stable(&v)),
                version: v,
            })
            .collect());
    }
    let url = format!("{}/versions/loader/{mc}", kind.meta_base());
    let entries: Vec<LoaderEntry> = http
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(entries.into_iter().map(|e| e.loader).collect())
}

/// La versión estable más reciente del loader para `mc`.
pub async fn latest_stable(http: &reqwest::Client, kind: LoaderKind, mc: &str) -> Result<String> {
    let versions = versions_for(http, kind, mc).await?;
    versions
        .iter()
        .find(|v| v.is_stable())
        .or(versions.first())
        .map(|v| v.version.clone())
        .ok_or_else(|| Error::Other(format!("{} no soporta Minecraft {mc}", kind.name())))
}

/// Descarga (o lee de caché) el perfil del loader.
pub async fn profile(
    http: &reqwest::Client,
    versions_dir: &Path,
    spec: &LoaderSpec,
    mc: &str,
) -> Result<VersionInfo> {
    let id = format!("{}-loader-{}-{mc}", spec.kind.name(), spec.version);
    let path = versions_dir.join(&id).join(format!("{id}.json"));
    if let Ok(bytes) = tokio::fs::read(&path).await
        && let Ok(v) = serde_json::from_slice(&bytes)
    {
        return Ok(v);
    }
    let url = format!(
        "{}/versions/loader/{mc}/{}/profile/json",
        spec.kind.meta_base(),
        spec.version
    );
    let res = http.get(&url).send().await?;
    if res.status() == reqwest::StatusCode::NOT_FOUND
        || res.status() == reqwest::StatusCode::BAD_REQUEST
    {
        return Err(Error::Other(format!(
            "{} {} no existe para Minecraft {mc}",
            spec.kind.name(),
            spec.version
        )));
    }
    let bytes = res.error_for_status()?.bytes().await?;
    let info: VersionInfo = serde_json::from_slice(&bytes)?;
    download::write_atomic(&path, &bytes).await?;
    Ok(info)
}

/// Clave para detectar la misma librería en dos versiones: `grupo:artefacto[:clasificador]`.
pub(crate) fn library_key(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    match parts.as_slice() {
        [g, a, _v, c, ..] => format!("{g}:{a}:{c}"),
        [g, a, ..] => format!("{g}:{a}"),
        _ => name.to_owned(),
    }
}

/// Combina un perfil hijo (loader) con su versión padre (vanilla).
pub fn merge(parent: VersionInfo, child: VersionInfo) -> VersionInfo {
    let child_keys: HashSet<String> = child
        .libraries
        .iter()
        .map(|l| library_key(&l.name))
        .collect();
    let mut libraries = child.libraries;
    // Si el loader trae su propia versión de una librería (p. ej. ASM), gana la del loader.
    libraries.extend(
        parent
            .libraries
            .into_iter()
            .filter(|l| !child_keys.contains(&library_key(&l.name))),
    );

    let arguments = match (parent.arguments, child.arguments) {
        (Some(mut p), Some(c)) => {
            p.jvm.extend(c.jvm);
            p.game.extend(c.game);
            Some(p)
        }
        (p, c) => p.or(c),
    };

    VersionInfo {
        id: child.id,
        kind: parent.kind.or(child.kind),
        main_class: child.main_class,
        arguments,
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        asset_index: parent.asset_index,
        assets: parent.assets,
        downloads: parent.downloads,
        libraries,
        java_version: child.java_version.or(parent.java_version),
        inherits_from: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VANILLA: &str = r#"{"id":"1.21.1","type":"release","mainClass":"net.minecraft.client.main.Main",
        "assetIndex":{"id":"17","sha1":"a","size":1,"url":"u"},
        "javaVersion":{"component":"java-runtime-delta","majorVersion":21},
        "downloads":{"client":{"sha1":"c","size":3,"url":"https://x/client.jar"}},
        "arguments":{"game":["--username","${auth_player_name}"],"jvm":["-cp","${classpath}"]},
        "libraries":[{"name":"org.ow2.asm:asm:9.0"},{"name":"com.mojang:brigadier:1.3.10"}]}"#;

    // Recortado de https://meta.fabricmc.net/v2/versions/loader/1.21.1/0.16.9/profile/json
    const FABRIC: &str = r#"{"id":"fabric-loader-0.16.9-1.21.1","inheritsFrom":"1.21.1",
        "type":"release","mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient",
        "arguments":{"game":[],"jvm":["-DFabricMcEmu= net.minecraft.client.main.Main "]},
        "libraries":[
          {"name":"org.ow2.asm:asm:9.7.1","url":"https://maven.fabricmc.net/",
           "sha1":"f0ed132a49244b042cd0e15702ab9f2ce3cc8436","size":126093},
          {"name":"net.fabricmc:fabric-loader:0.16.9","url":"https://maven.fabricmc.net/"}]}"#;

    #[test]
    fn merges_fabric_into_vanilla() {
        let merged = merge(
            serde_json::from_str(VANILLA).unwrap(),
            serde_json::from_str(FABRIC).unwrap(),
        );
        assert_eq!(
            merged.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert_eq!(merged.assets_id(), "17");
        assert_eq!(merged.java_component(), "java-runtime-delta");
        assert!(merged.downloads.client.is_some());

        let names: Vec<&str> = merged.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "org.ow2.asm:asm:9.7.1",
                "net.fabricmc:fabric-loader:0.16.9",
                "com.mojang:brigadier:1.3.10"
            ]
        );
        let args = merged.arguments.unwrap();
        assert_eq!(args.jvm.len(), 3);
        assert_eq!(args.game.len(), 2);
    }

    #[test]
    fn library_keys() {
        assert_eq!(library_key("org.ow2.asm:asm:9.7.1"), "org.ow2.asm:asm");
        assert_eq!(
            library_key("org.lwjgl:lwjgl:3.3.3:natives-linux"),
            "org.lwjgl:lwjgl:natives-linux"
        );
    }

    #[test]
    fn quilt_stability_from_version() {
        let beta = LoaderVersion {
            version: "0.27.0-beta.1".into(),
            stable: None,
        };
        let stable = LoaderVersion {
            version: "0.26.4".into(),
            stable: None,
        };
        assert!(!beta.is_stable());
        assert!(stable.is_stable());
    }
}
