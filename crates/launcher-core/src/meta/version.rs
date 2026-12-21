//! JSON de una versión concreta (`1.21.1.json`): qué descargar y cómo lanzarla.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::rules::{self, Rule};
use crate::os::Env;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDownload {
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub path: Option<String>,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: HashMap<String, Artifact>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    /// Coordenada Maven: `grupo:artefacto:versión[:clasificador]`.
    pub name: String,
    #[serde(default)]
    pub downloads: LibraryDownloads,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Formato antiguo de nativos: sistema -> clasificador (`natives-windows-${arch}`).
    #[serde(default)]
    pub natives: HashMap<String, String>,
    pub extract: Option<Extract>,
    /// Repositorio Maven alternativo (lo usan Fabric/Quilt).
    pub url: Option<String>,
    /// Fabric pone el hash y el tamaño aquí en vez de en `downloads`.
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

impl Library {
    pub fn applies(&self, env: &Env) -> bool {
        rules::allowed(&self.rules, env)
    }

    /// Clasificador de nativos para este sistema en el formato antiguo, si lo hay.
    /// Los perfiles de Prism añaden claves con arquitectura (`linux-arm64`): se prefieren si encajan.
    pub fn native_classifier(&self, env: &Env) -> Option<String> {
        let os = env.os.mojang_name();
        let with_arch = match env.arch {
            crate::os::Arch::Arm64 => Some(format!("{os}-arm64")),
            crate::os::Arch::X86 => Some(format!("{os}-x86")),
            crate::os::Arch::X86_64 => None,
        };
        with_arch
            .and_then(|k| self.natives.get(&k))
            .or_else(|| self.natives.get(os))
            .map(|c| c.replace("${arch}", env.arch.bits()))
    }

    /// `true` si es un jar de nativos en el formato nuevo (`...:natives-linux`).
    pub fn is_native_jar(&self) -> bool {
        self.name
            .split(':')
            .nth(3)
            .is_some_and(|c| c.starts_with("natives-"))
    }
}

/// Ruta Maven relativa: `org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar`.
pub fn maven_path(name: &str, classifier: Option<&str>) -> Option<String> {
    // La extensión va al final: `grupo:artefacto:versión[:clasificador]@ext`
    let (name, ext) = name.rsplit_once('@').unwrap_or((name, "jar"));
    let mut parts = name.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let classifier = classifier.or(parts.next());
    let file = match classifier {
        Some(c) => format!("{artifact}-{version}-{c}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!(
        "{}/{artifact}/{version}/{file}",
        group.replace('.', "/")
    ))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional { rules: Vec<Rule>, value: ArgValue },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

/// Aplica las reglas y aplana la lista de argumentos.
pub fn resolve_args(args: &[Argument], env: &Env) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Argument::Plain(s) => out.push(s.clone()),
            Argument::Conditional { rules, value } if rules::allowed(rules, env) => match value {
                ArgValue::One(s) => out.push(s.clone()),
                ArgValue::Many(v) => out.extend(v.iter().cloned()),
            },
            Argument::Conditional { .. } => {}
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Downloads {
    pub client: Option<FileDownload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub main_class: String,
    /// Formato moderno (1.13+).
    pub arguments: Option<Arguments>,
    /// Formato antiguo: una cadena con todos los argumentos del juego.
    pub minecraft_arguments: Option<String>,
    pub asset_index: Option<AssetIndexRef>,
    pub assets: Option<String>,
    #[serde(default)]
    pub downloads: Downloads,
    #[serde(default)]
    pub libraries: Vec<Library>,
    pub java_version: Option<JavaVersion>,
    /// Lo usan los modloaders para heredar de una versión vanilla (paso 3).
    pub inherits_from: Option<String>,
}

impl VersionInfo {
    /// Componente del runtime de Java de Mojang. Las versiones muy antiguas
    /// no lo indican y usan Java 8 (`jre-legacy`).
    pub fn java_component(&self) -> &str {
        self.java_version
            .as_ref()
            .map(|j| j.component.as_str())
            .unwrap_or("jre-legacy")
    }

    /// Versión principal de Java que pide el juego (8, 17, 21...). Si el JSON no la
    /// indica se deduce del componente; las versiones muy antiguas usan Java 8.
    pub fn java_major(&self) -> u32 {
        match &self.java_version {
            Some(j) if j.major_version > 0 => j.major_version,
            Some(j) => match j.component.as_str() {
                "java-runtime-alpha" => 16,
                "java-runtime-beta" | "java-runtime-gamma" | "java-runtime-gamma-snapshot" => 17,
                "java-runtime-delta" => 21,
                "java-runtime-epsilon" => 25,
                _ => 8,
            },
            None => 8,
        }
    }

    pub fn assets_id(&self) -> &str {
        self.asset_index
            .as_ref()
            .map(|a| a.id.as_str())
            .or(self.assets.as_deref())
            .unwrap_or("legacy")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::{Arch, OsName};

    const MODERN: &str = r#"{
      "id": "1.21.1", "type": "release", "mainClass": "net.minecraft.client.main.Main",
      "assetIndex": {"id":"17","sha1":"a","size":1,"totalSize":2,"url":"https://x/17.json"},
      "assets": "17",
      "javaVersion": {"component":"java-runtime-delta","majorVersion":21},
      "downloads": {"client": {"sha1":"c","size":3,"url":"https://x/client.jar"}},
      "arguments": {
        "game": ["--username", "${auth_player_name}",
                 {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"},
                 {"rules":[{"action":"allow","features":{"has_custom_resolution":true}}],
                  "value":["--width","${resolution_width}"]}],
        "jvm": [{"rules":[{"action":"allow","os":{"name":"osx"}}],"value":["-XstartOnFirstThread"]},
                "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
      },
      "libraries": [
        {"name":"com.mojang:brigadier:1.3.10",
         "downloads":{"artifact":{"path":"com/mojang/brigadier/1.3.10/brigadier-1.3.10.jar","sha1":"d","size":4,"url":"https://x/b.jar"}}},
        {"name":"org.lwjgl:lwjgl:3.3.3:natives-linux",
         "downloads":{"artifact":{"path":"p","sha1":"e","size":5,"url":"https://x/n.jar"}},
         "rules":[{"action":"allow","os":{"name":"linux"}}]}
      ]
    }"#;

    const LEGACY_NATIVES: &str = r#"{"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4",
      "natives":{"linux":"natives-linux","windows":"natives-windows-${arch}"},
      "extract":{"exclude":["META-INF/"]},
      "downloads":{"classifiers":{"natives-windows-64":{"path":"w","sha1":"f","size":6,"url":"https://x/w.jar"}}}}"#;

    fn env(os: OsName) -> Env {
        Env {
            os,
            arch: Arch::X86_64,
            features: HashMap::new(),
        }
    }

    #[test]
    fn parses_modern_version() {
        let v: VersionInfo = serde_json::from_str(MODERN).unwrap();
        assert_eq!(v.java_component(), "java-runtime-delta");
        assert_eq!(v.java_major(), 21);
        assert_eq!(v.assets_id(), "17");
        assert!(v.libraries[1].is_native_jar());
        assert!(!v.libraries[1].applies(&env(OsName::Windows)));

        let args = v.arguments.unwrap();
        assert_eq!(
            resolve_args(&args.game, &env(OsName::Linux)),
            ["--username", "${auth_player_name}"]
        );
        assert_eq!(
            resolve_args(&args.jvm, &env(OsName::Osx))[0],
            "-XstartOnFirstThread"
        );
        assert_eq!(resolve_args(&args.jvm, &env(OsName::Linux)).len(), 3);
    }

    #[test]
    fn legacy_native_classifier() {
        let lib: Library = serde_json::from_str(LEGACY_NATIVES).unwrap();
        assert_eq!(
            lib.native_classifier(&env(OsName::Windows)).unwrap(),
            "natives-windows-64"
        );
        assert_eq!(
            lib.native_classifier(&env(OsName::Linux)).unwrap(),
            "natives-linux"
        );
        assert!(lib.native_classifier(&env(OsName::Osx)).is_none());
    }

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.0", None).unwrap(),
            "net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-linux", None).unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar"
        );
        assert_eq!(
            maven_path("a.b:c:1.0@zip", Some("x")).unwrap(),
            "a/b/c/1.0/c-1.0-x.zip"
        );
    }
}
