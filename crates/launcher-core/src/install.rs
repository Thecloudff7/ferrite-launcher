//! Deja una versión lista para jugar: JSON, cliente, librerías, nativos, assets y Java.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::download::{self, Download};
use crate::forge::ForgeInstall;
use crate::loader::{self, LoaderSpec};
use crate::meta::version::{Library, maven_path};
use crate::meta::{VersionInfo, VersionManifest};
use crate::os::Env;
use crate::paths::LauncherPaths;
use crate::{Error, Result, java};

const RESOURCES_URL: &str = "https://resources.download.minecraft.net";
const LIBRARIES_URL: &str = "https://libraries.minecraft.net";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Version,
    Libraries,
    Natives,
    Assets,
    Java,
    /// Forge/NeoForge: descargas y processors del instalador.
    Loader,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
}

pub type ProgressFn<'a> = &'a (dyn Fn(Progress) + Send + Sync);

/// Todo lo necesario para construir la línea de comandos.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub version: VersionInfo,
    pub java: PathBuf,
    pub client_jar: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub natives_dir: PathBuf,
    pub libraries_dir: PathBuf,
    pub assets_root: PathBuf,
    /// Carpeta de assets "virtual" para versiones anteriores a 1.7.
    pub game_assets: PathBuf,
}

#[derive(Debug, Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
    #[serde(default)]
    r#virtual: bool,
    #[serde(default)]
    map_to_resources: bool,
}

pub struct Installer<'a> {
    pub http: &'a reqwest::Client,
    pub paths: &'a LauncherPaths,
    pub env: &'a Env,
}

impl Installer<'_> {
    pub(crate) fn versions_dir(&self) -> PathBuf {
        self.paths.shared_dir().join("versions")
    }
    pub(crate) fn libraries_dir(&self) -> PathBuf {
        self.paths.shared_dir().join("libraries")
    }
    fn assets_dir(&self) -> PathBuf {
        self.paths.shared_dir().join("assets")
    }

    /// Java para `version` según las preferencias del usuario (ver [`java::managed`]).
    async fn select_java(
        &self,
        version: &VersionInfo,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<PathBuf> {
        let cfg = java::JavaConfig::load(&self.paths.java_config_file()).await;
        java::managed::JavaManager {
            http: self.http,
            paths: self.paths,
            env: self.env,
        }
        .select(
            version.java_major(),
            version.java_component(),
            &cfg,
            progress,
        )
        .await
    }

    /// Descarga o lee de caché el JSON de una versión.
    pub async fn version_info(&self, id: &str) -> Result<VersionInfo> {
        let path = self.versions_dir().join(id).join(format!("{id}.json"));
        if let Ok(bytes) = tokio::fs::read(&path).await
            && let Ok(v) = serde_json::from_slice(&bytes)
        {
            return Ok(v);
        }
        let manifest = VersionManifest::fetch(self.http).await?;
        let summary = manifest
            .find(id)
            .ok_or_else(|| Error::UnknownVersion(id.to_owned()))?;
        download::download_one(
            self.http,
            &Download::new(&summary.url, &path).sha1(&summary.sha1),
        )
        .await?;
        Ok(serde_json::from_slice(&tokio::fs::read(&path).await?)?)
    }

    /// `game_dir` solo se usa en versiones antiguas que leen los assets de `.minecraft/resources`.
    pub async fn install(
        &self,
        version_id: &str,
        loader: Option<&LoaderSpec>,
        game_dir: &Path,
        java_override: Option<&Path>,
        progress: ProgressFn<'_>,
    ) -> Result<Prepared> {
        let report = |stage| move |done, total| progress(Progress { stage, done, total });

        // 1. JSON de versión vanilla + jar del cliente
        report(Stage::Version)(0, 2);
        let vanilla = self.version_info(version_id).await?;
        let client = vanilla
            .downloads
            .client
            .clone()
            .ok_or_else(|| Error::Other(format!("la versión {version_id} no tiene cliente")))?;
        let client_jar = self
            .versions_dir()
            .join(version_id)
            .join(format!("{version_id}.jar"));
        download::download_one(
            self.http,
            &Download::new(&client.url, &client_jar)
                .sha1(&client.sha1)
                .size(client.size),
        )
        .await?;
        report(Stage::Version)(2, 2);

        // 2. Java (Forge lo necesita para su instalador)
        let java = match java_override {
            Some(p) => p.to_path_buf(),
            None => self.select_java(&vanilla, &report(Stage::Java)).await?,
        };

        // 3. Loader
        let version = match loader {
            None => vanilla,
            Some(spec) if spec.kind.uses_installer() => {
                let profile = ForgeInstall {
                    http: self.http,
                    versions_dir: &self.versions_dir(),
                    libraries_dir: &self.libraries_dir(),
                    client_jar: &client_jar,
                    java: &java,
                }
                .run(spec, version_id, &report(Stage::Loader))
                .await?;
                loader::merge(vanilla, profile)
            }
            Some(spec) => {
                let profile =
                    loader::profile(self.http, &self.versions_dir(), spec, version_id).await?;
                loader::merge(vanilla, profile)
            }
        };

        // Forge/NeoForge cargan su propio cliente parcheado: el jar vanilla
        // en el classpath chocaría con él ("Modules ... export package").
        let include_client = !loader.is_some_and(|l| {
            l.kind.uses_installer() && !crate::forge::is_legacy(l.kind, version_id)
        });
        self.finish(
            version,
            version_id,
            java,
            client_jar,
            include_client,
            game_dir,
            &progress,
        )
        .await
    }

    /// Prepara una instancia importada de Prism/MultiMC a partir de su perfil ya combinado.
    /// `natives_key` separa sus nativos de los de la versión vanilla (pueden ser otros, p. ej. LWJGL 3).
    pub async fn install_profile(
        &self,
        profile: VersionInfo,
        natives_key: &str,
        game_dir: &Path,
        java_override: Option<&Path>,
        progress: ProgressFn<'_>,
    ) -> Result<Prepared> {
        let report = |stage| move |done, total| progress(Progress { stage, done, total });

        report(Stage::Version)(0, 1);
        let client = profile
            .downloads
            .client
            .clone()
            .ok_or_else(|| Error::Other("el perfil no indica el jar del juego".into()))?;
        let client_jar = self
            .versions_dir()
            .join(&profile.id)
            .join(format!("{}.jar", profile.id));
        download::download_one(
            self.http,
            &Download::new(&client.url, &client_jar)
                .sha1(&client.sha1)
                .size(client.size),
        )
        .await?;
        report(Stage::Version)(1, 1);

        let java = match java_override {
            Some(p) => p.to_path_buf(),
            None => self.select_java(&profile, &report(Stage::Java)).await?,
        };
        self.finish(
            profile,
            natives_key,
            java,
            client_jar,
            true,
            game_dir,
            &progress,
        )
        .await
    }

    /// Pasos comunes: librerías, nativos y assets.
    #[allow(clippy::too_many_arguments)]
    async fn finish(
        &self,
        version: VersionInfo,
        natives_key: &str,
        java: PathBuf,
        client_jar: PathBuf,
        include_client: bool,
        game_dir: &Path,
        progress: &ProgressFn<'_>,
    ) -> Result<Prepared> {
        let report = |stage| move |done, total| progress(Progress { stage, done, total });

        // 4. Librerías
        let plan = self.plan_libraries(&version.libraries);
        download::download_all(self.http, plan.downloads, &report(Stage::Libraries)).await?;

        // 5. Nativos
        report(Stage::Natives)(0, 1);
        let natives = plan.natives.clone();
        let root = self.paths.shared_dir().join("natives");
        let key = natives_key.to_owned();
        let natives_dir = tokio::task::spawn_blocking(move || -> Result<PathBuf> {
            let target = root.join(format!("{key}-{}", natives_id(&natives)?));
            extract_natives(&natives, &target)?;
            Ok(target)
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))??;
        report(Stage::Natives)(1, 1);

        // 6. Assets
        let game_assets = self
            .install_assets(&version, game_dir, &report(Stage::Assets))
            .await?;

        let mut classpath = plan.classpath;
        if include_client {
            classpath.push(client_jar.clone());
        }
        Ok(Prepared {
            version,
            java,
            client_jar,
            classpath,
            natives_dir,
            libraries_dir: self.libraries_dir(),
            assets_root: self.assets_dir(),
            game_assets,
        })
    }

    fn plan_libraries(&self, libs: &[Library]) -> LibraryPlan {
        let root = self.libraries_dir();
        let mut plan = LibraryPlan::default();
        for lib in libs.iter().filter(|l| l.applies(self.env)) {
            // Jar normal (o jar de nativos en el formato nuevo)
            let main = match &lib.downloads.artifact {
                Some(a) => {
                    let rel = a.path.clone().or_else(|| maven_path(&lib.name, None));
                    rel.map(|rel| {
                        Download::new(&a.url, root.join(rel))
                            .sha1(&a.sha1)
                            .size(a.size)
                    })
                }
                // Sin bloque `downloads` (librerías de Fabric/Forge): se deduce de la coordenada Maven.
                None if lib.natives.is_empty() => maven_path(&lib.name, None).map(|rel| {
                    let base = lib
                        .url
                        .as_deref()
                        .unwrap_or(LIBRARIES_URL)
                        .trim_end_matches('/');
                    Download::new(format!("{base}/{rel}"), root.join(rel))
                }),
                None => None,
            };
            if let Some(d) = main {
                if lib.is_native_jar() {
                    plan.natives.push(NativeJar {
                        path: d.path.clone(),
                        exclude: vec![],
                        only_libs: true,
                    });
                }
                if !plan.classpath.contains(&d.path) {
                    plan.classpath.push(d.path.clone());
                }
                // URL vacía (Forge): la genera el instalador, solo va al classpath.
                if !d.url.is_empty() {
                    plan.downloads.push(d);
                }
            }

            // Nativos en el formato antiguo (clasificadores)
            if let Some(classifier) = lib.native_classifier(self.env)
                && let Some(a) = lib.downloads.classifiers.get(&classifier)
            {
                let rel = a
                    .path
                    .clone()
                    .or_else(|| maven_path(&lib.name, Some(&classifier)));
                if let Some(rel) = rel {
                    let path = root.join(rel);
                    let exclude = lib
                        .extract
                        .as_ref()
                        .map(|e| e.exclude.clone())
                        .unwrap_or_default();
                    plan.natives.push(NativeJar {
                        path: path.clone(),
                        exclude,
                        only_libs: false,
                    });
                    plan.downloads
                        .push(Download::new(&a.url, path).sha1(&a.sha1).size(a.size));
                }
            }
        }
        plan
    }

    async fn install_assets(
        &self,
        version: &VersionInfo,
        game_dir: &Path,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<PathBuf> {
        let root = self.assets_dir();
        let Some(index_ref) = &version.asset_index else {
            progress(0, 0);
            return Ok(root);
        };
        let index_path = root.join("indexes").join(format!("{}.json", index_ref.id));
        download::download_one(
            self.http,
            &Download::new(&index_ref.url, &index_path).sha1(&index_ref.sha1),
        )
        .await?;
        let index: AssetIndex = serde_json::from_slice(&tokio::fs::read(&index_path).await?)?;

        let object_path = |hash: &str| root.join("objects").join(&hash[..2]).join(hash);
        let downloads = index
            .objects
            .values()
            .map(|o| {
                Download::new(
                    format!("{RESOURCES_URL}/{}/{}", &o.hash[..2], o.hash),
                    object_path(&o.hash),
                )
                .sha1(&o.hash)
                .size(o.size)
                .size_only()
            })
            .collect();
        download::download_all(self.http, downloads, progress).await?;

        // Versiones antiguas esperan los archivos con su nombre real, no por hash.
        let legacy_dir = if index.map_to_resources {
            Some(game_dir.join("resources"))
        } else if index.r#virtual {
            Some(root.join("virtual").join(&index_ref.id))
        } else {
            None
        };
        if let Some(dir) = &legacy_dir {
            for (name, obj) in &index.objects {
                let dest = dir.join(name);
                if tokio::fs::try_exists(&dest).await.unwrap_or(false) {
                    continue;
                }
                if let Some(parent) = dest.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                tokio::fs::copy(object_path(&obj.hash), &dest).await?;
            }
        }
        Ok(legacy_dir.unwrap_or(root))
    }
}

#[derive(Default)]
struct LibraryPlan {
    downloads: Vec<Download>,
    classpath: Vec<PathBuf>,
    natives: Vec<NativeJar>,
}

#[derive(Debug, Clone)]
struct NativeJar {
    path: PathBuf,
    exclude: Vec<String>,
    /// Formato nuevo: extraer solo .so/.dll/.dylib, aplanados.
    only_libs: bool,
}

/// Identifica un conjunto de nativos por el contenido de sus jars. Con una carpeta para cada
/// uno, si cambia alguna librería se usa otra carpeta: no quedan archivos viejos y no hay que
/// sustituir los que esté usando un juego abierto.
fn natives_id(jars: &[NativeJar]) -> Result<String> {
    let mut parts = String::new();
    for jar in jars {
        let sha1 = download::sha1_file(&jar.path)?;
        parts += &format!("{sha1} {} {:?}\n", jar.only_libs, jar.exclude);
    }
    let mut id = download::sha1_hex(parts.as_bytes());
    id.truncate(12);
    Ok(id)
}

/// Extrae lo que falte o no tenga el tamaño que toca. Si dos jars traen el mismo archivo,
/// vale el primero.
fn extract_natives(jars: &[NativeJar], target: &Path) -> Result<()> {
    std::fs::create_dir_all(target)?;
    let mut seen = HashSet::new();
    for jar in jars {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&jar.path)?)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let Some(name) = entry.enclosed_name() else {
                continue;
            };
            let name_str = name.to_string_lossy().replace('\\', "/");
            if name_str.starts_with("META-INF/")
                || jar.exclude.iter().any(|e| name_str.starts_with(e.as_str()))
            {
                continue;
            }
            let dest = if jar.only_libs {
                let is_lib = [".so", ".dll", ".dylib", ".jnilib"]
                    .iter()
                    .any(|ext| name_str.ends_with(ext));
                if !is_lib {
                    continue;
                }
                target.join(name.file_name().unwrap_or_default())
            } else {
                target.join(&name)
            };
            if !seen.insert(dest.clone())
                || std::fs::metadata(&dest).is_ok_and(|m| m.len() == entry.size())
            {
                continue;
            }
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
    use std::io::Write;

    use super::*;
    use crate::os::{Arch, OsName};

    fn env(os: OsName) -> Env {
        Env {
            os,
            arch: Arch::X86_64,
            features: HashMap::new(),
        }
    }

    #[test]
    fn plans_libraries_for_each_os() {
        let libs: Vec<Library> = serde_json::from_str(
            r#"[
            {"name":"com.mojang:brigadier:1.3.10",
             "downloads":{"artifact":{"path":"com/mojang/brigadier/1.3.10/brigadier-1.3.10.jar","sha1":"d","size":4,"url":"https://x/b.jar"}}},
            {"name":"org.lwjgl:lwjgl:3.3.3:natives-linux",
             "downloads":{"artifact":{"path":"n.jar","sha1":"e","size":5,"url":"https://x/n.jar"}},
             "rules":[{"action":"allow","os":{"name":"linux"}}]},
            {"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4",
             "natives":{"linux":"natives-linux","windows":"natives-windows-${arch}"},
             "extract":{"exclude":["META-INF/"]},
             "downloads":{"classifiers":{"natives-windows-64":{"path":"w.jar","sha1":"f","size":6,"url":"https://x/w.jar"}}}},
            {"name":"net.fabricmc:fabric-loader:0.16.0","url":"https://maven.fabricmc.net/"}
        ]"#,
        )
        .unwrap();
        let paths = LauncherPaths::new("/data");
        let http = reqwest::Client::new();

        let linux = env(OsName::Linux);
        let plan = Installer {
            http: &http,
            paths: &paths,
            env: &linux,
        }
        .plan_libraries(&libs);
        assert_eq!(plan.classpath.len(), 3);
        assert_eq!(plan.natives.len(), 1);
        assert!(plan.downloads.iter().any(|d| d.url
            == "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar"));

        let windows = env(OsName::Windows);
        let plan = Installer {
            http: &http,
            paths: &paths,
            env: &windows,
        }
        .plan_libraries(&libs);
        assert_eq!(plan.classpath.len(), 2);
        assert_eq!(plan.natives.len(), 1);
        assert!(plan.natives[0].path.ends_with("w.jar"));
    }

    #[test]
    fn natives_folder_depends_on_the_content() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("n.jar");
        let jar = |content: &[u8]| {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("a.so", opts).unwrap();
            zip.write_all(content).unwrap();
            zip.finish().unwrap();
            vec![NativeJar {
                path: path.clone(),
                exclude: vec![],
                only_libs: true,
            }]
        };
        let old = natives_id(&jar(b"vieja")).unwrap();
        assert_eq!(old, natives_id(&jar(b"vieja")).unwrap());
        assert_ne!(old, natives_id(&jar(b"nueva")).unwrap());

        // Un archivo cortado a medias se vuelve a extraer
        let out = tmp.path().join("natives");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("a.so"), b"nu").unwrap();
        extract_natives(&jar(b"nueva"), &out).unwrap();
        assert_eq!(std::fs::read(out.join("a.so")).unwrap(), b"nueva");
    }

    #[test]
    fn extracts_natives() {
        let tmp = tempfile::tempdir().unwrap();
        let jar = tmp.path().join("n.jar");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for name in [
                "META-INF/MANIFEST.MF",
                "linux/x64/org/lwjgl/liblwjgl.so",
                "org/lwjgl/Foo.class",
            ] {
                zip.start_file(name, opts).unwrap();
                zip.write_all(b"x").unwrap();
            }
            zip.finish().unwrap();
        }
        let out = tmp.path().join("natives");
        extract_natives(
            &[NativeJar {
                path: jar.clone(),
                exclude: vec![],
                only_libs: true,
            }],
            &out,
        )
        .unwrap();
        assert!(out.join("liblwjgl.so").exists());
        assert!(!out.join("org").exists());

        let out2 = tmp.path().join("natives2");
        extract_natives(
            &[NativeJar {
                path: jar,
                exclude: vec!["org/".into()],
                only_libs: false,
            }],
            &out2,
        )
        .unwrap();
        assert!(out2.join("linux/x64/org/lwjgl/liblwjgl.so").exists());
        assert!(!out2.join("META-INF").exists());
        assert!(!out2.join("org").exists());
    }
}
