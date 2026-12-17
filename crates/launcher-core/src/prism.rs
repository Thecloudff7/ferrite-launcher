//! Importa instancias exportadas desde Prism Launcher o MultiMC.
//!
//! ```text
//! GT New Horizons 2.9.3/          <- carpeta raíz (opcional)
//!   instance.cfg                  <- nombre y ajustes (formato INI sin secciones)
//!   mmc-pack.json                 <- componentes: net.minecraft, Forge, LWJGL...
//!   patches/<uid>.json            <- definición local de un componente (si la hay)
//!   libraries/*.jar               <- librerías "MMC-hint: local"
//!   .minecraft/                   <- mods, config, saves... (o `minecraft/`)
//! ```
//!
//! Si el pack solo usa componentes estándar (Minecraft + Fabric/Quilt/Forge/NeoForge)
//! sin parches locales, se crea una instancia normal y se instala con el flujo de siempre.
//! Si trae parches (GT New Horizons monta 1.7.10 sobre LWJGL 3 con su propio arranque),
//! se combinan en un perfil (`profile.json`) que se lanza tal cual.

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::Path;

use serde::Deserialize;

use crate::instance::{CustomProfile, Instance, InstanceManager, InstanceSettings};
use crate::loader::{LoaderKind, LoaderSpec, library_key};
use crate::meta::VersionInfo;
use crate::meta::version::{
    ArgValue, Argument, Arguments, Artifact, AssetIndexRef, FileDownload, JavaVersion, Library,
    maven_path,
};
use crate::modrinth::safe_join;
use crate::paths::LauncherPaths;
use crate::{Error, Result};

const META_URL: &str = "https://meta.prismlauncher.org/v1";

#[derive(Debug, Deserialize)]
struct MmcPack {
    components: Vec<Component>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Component {
    uid: String,
    version: Option<String>,
    cached_version: Option<String>,
}

impl Component {
    fn version(&self) -> Option<&str> {
        self.version.as_deref().or(self.cached_version.as_deref())
    }
}

#[derive(Debug, Clone, Deserialize)]
struct PatchLibrary {
    #[serde(flatten)]
    lib: Library,
    #[serde(rename = "MMC-hint")]
    hint: Option<String>,
}

/// Un componente de Prism (formato "OneSix"). Solo los campos que usamos.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Patch {
    uid: String,
    version: Option<String>,
    #[serde(default)]
    order: i32,
    #[serde(rename = "type")]
    kind: Option<String>,
    main_class: Option<String>,
    main_jar: Option<PatchLibrary>,
    minecraft_arguments: Option<String>,
    asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    libraries: Vec<PatchLibrary>,
    #[serde(rename = "+libraries", default)]
    plus_libraries: Vec<PatchLibrary>,
    #[serde(rename = "+tweakers", default)]
    tweakers: Vec<String>,
    #[serde(rename = "+jvmArgs", default)]
    jvm_args: Vec<String>,
    #[serde(rename = "+traits", default)]
    traits: Vec<String>,
    #[serde(default)]
    compatible_java_majors: Vec<u32>,
    compatible_java_name: Option<String>,
}

/// Lo leído del zip antes de tocar el disco.
#[derive(Debug)]
struct PackContents {
    /// Prefijo de la carpeta raíz dentro del zip (`"GT New Horizons 2.9.3/"` o `""`).
    root: String,
    cfg: HashMap<String, String>,
    components: Vec<Component>,
    /// uid -> parche local
    patches: HashMap<String, Patch>,
}

/// `true` si el zip parece una exportación de Prism/MultiMC.
pub fn is_prism_pack<R: Read + Seek>(reader: R) -> bool {
    zip::ZipArchive::new(reader).is_ok_and(|z| find_root(&z).is_some())
}

/// Carpeta donde está `mmc-pack.json`: la raíz del zip o una carpeta de primer nivel.
fn find_root<R: Read + Seek>(zip: &zip::ZipArchive<R>) -> Option<String> {
    zip.file_names()
        .map(|n| n.replace('\\', "/"))
        .filter_map(|n| n.strip_suffix("mmc-pack.json").map(str::to_owned))
        .filter(|prefix| {
            prefix.is_empty() || (prefix.ends_with('/') && prefix.matches('/').count() == 1)
        })
        .min_by_key(String::len)
}

fn read_text<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<String> {
    let mut entry = zip.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

/// `instance.cfg` es `clave=valor` por línea (a veces con una cabecera `[General]`).
fn parse_cfg(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn read_contents<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<PackContents> {
    let root = find_root(zip)
        .ok_or_else(|| Error::Other("no es una exportación de Prism/MultiMC".into()))?;
    let pack: MmcPack = serde_json::from_str(
        &read_text(zip, &format!("{root}mmc-pack.json"))
            .ok_or_else(|| Error::Other("falta mmc-pack.json".into()))?,
    )?;
    let cfg = read_text(zip, &format!("{root}instance.cfg"))
        .map(|t| parse_cfg(&t))
        .unwrap_or_default();
    let mut patches = HashMap::new();
    for c in &pack.components {
        if let Some(text) = read_text(zip, &format!("{root}patches/{}.json", c.uid)) {
            let patch: Patch = serde_json::from_str(&text)
                .map_err(|e| Error::Other(format!("parche {} no válido: {e}", c.uid)))?;
            patches.insert(c.uid.clone(), patch);
        }
    }
    Ok(PackContents {
        root,
        cfg,
        components: pack.components,
        patches,
    })
}

/// Loaders que sabemos instalar nosotros mismos.
fn known_loader(uid: &str) -> Option<LoaderKind> {
    match uid {
        "net.fabricmc.fabric-loader" => Some(LoaderKind::Fabric),
        "org.quiltmc.quilt-loader" => Some(LoaderKind::Quilt),
        "net.minecraftforge" => Some(LoaderKind::Forge),
        "net.neoforged" => Some(LoaderKind::NeoForge),
        _ => None,
    }
}

fn loader_name(uid: &str) -> Option<&'static str> {
    Some(match known_loader(uid)? {
        LoaderKind::Fabric => "Fabric",
        LoaderKind::Quilt => "Quilt",
        LoaderKind::Forge => "Forge",
        LoaderKind::NeoForge => "NeoForge",
    })
}

/// Componentes que nuestro instalador ya resuelve por su cuenta.
fn is_standard(uid: &str) -> bool {
    matches!(
        uid,
        "net.minecraft"
            | "org.lwjgl"
            | "org.lwjgl3"
            | "net.fabricmc.intermediary"
            | "org.quiltmc.hashed"
    ) || known_loader(uid).is_some()
}

/// En Prism el nombre de sistema incluye la arquitectura si no es x86_64
/// (`linux-arm64`, `windows-x86`). Lo pasamos al formato de Mojang (nombre + arch).
fn convert_rules(lib: &mut Library) {
    for rule in &mut lib.rules {
        let Some(os) = rule.os.as_mut() else { continue };
        let Some(name) = os.name.clone() else {
            continue;
        };
        if os.arch.is_some() {
            continue;
        }
        let (base, arch) = match name.split_once('-') {
            Some((base, arch)) => (base.to_owned(), arch.to_owned()),
            None => (name, "x86_64".to_owned()),
        };
        os.name = Some(if base == "macos" {
            "osx".to_owned()
        } else {
            base
        });
        os.arch = Some(arch);
    }
}

/// Coordenada Maven -> nombre de archivo en `libraries/` del pack (`artefacto-versión[-clasificador].jar`).
fn local_file_name(name: &str) -> Option<String> {
    maven_path(name, None).and_then(|p| p.rsplit('/').next().map(str::to_owned))
}

/// Combina los parches en orden en un único perfil.
/// Devuelve el perfil y la lista de librerías locales (ruta Maven -> archivo en el pack).
fn build_profile(patches: &[Patch]) -> Result<(VersionInfo, Vec<(String, String)>)> {
    let mut ordered: Vec<&Patch> = patches.iter().collect();
    ordered.sort_by_key(|p| p.order);

    let mut main_class = None;
    let mut minecraft_arguments = None;
    let mut asset_index = None;
    let mut main_jar = None;
    let mut kind = None;
    let mut mc_version = None;
    let mut tweakers = Vec::new();
    let mut jvm_args = Vec::new();
    let mut first_thread = false;
    let mut java = None;
    let mut libraries: Vec<Library> = Vec::new();
    let mut local = Vec::new();

    for p in ordered {
        if p.uid == "net.minecraft" {
            mc_version = p.version.clone();
            kind = p.kind.clone();
        }
        if p.main_class.is_some() {
            main_class = p.main_class.clone();
        }
        if p.minecraft_arguments.is_some() {
            minecraft_arguments = p.minecraft_arguments.clone();
        }
        if p.asset_index.is_some() {
            asset_index = p.asset_index.clone();
        }
        if p.main_jar.is_some() {
            main_jar = p.main_jar.clone();
        }
        tweakers.extend(p.tweakers.iter().cloned());
        jvm_args.extend(p.jvm_args.iter().cloned());
        first_thread |= p.traits.iter().any(|t| t == "FirstThreadOnMacOS");
        if p.compatible_java_name.is_some() || !p.compatible_java_majors.is_empty() {
            java = Some(java_runtime(
                p.compatible_java_name.as_deref(),
                &p.compatible_java_majors,
            ));
        }
        for pl in p.libraries.iter().chain(&p.plus_libraries) {
            let mut lib = pl.lib.clone();
            convert_rules(&mut lib);
            if pl.hint.as_deref() == Some("local") {
                let rel = maven_path(&lib.name, None).ok_or_else(|| {
                    Error::Other(format!("librería local no válida: {}", lib.name))
                })?;
                let file = local_file_name(&lib.name).unwrap_or_default();
                local.push((rel.clone(), file));
                // URL vacía: ya está en disco, solo va al classpath
                lib.downloads.artifact = Some(Artifact {
                    path: Some(rel),
                    sha1: String::new(),
                    size: 0,
                    url: String::new(),
                });
            }
            // Un componente posterior sustituye a la misma librería de uno anterior
            let key = library_key(&lib.name);
            libraries.retain(|l| library_key(&l.name) != key);
            libraries.push(lib);
        }
    }

    let mc_version =
        mc_version.ok_or_else(|| Error::Other("el pack no incluye net.minecraft".into()))?;
    let main_class =
        main_class.ok_or_else(|| Error::Other("el pack no indica la clase principal".into()))?;
    let client = main_jar
        .and_then(|j| j.lib.downloads.artifact)
        .map(|a| FileDownload {
            sha1: a.sha1,
            size: a.size,
            url: a.url,
        });

    let mut jvm = Vec::new();
    if first_thread {
        jvm.push(Argument::Conditional {
            rules: serde_json::from_str(r#"[{"action":"allow","os":{"name":"osx"}}]"#)?,
            value: ArgValue::One("-XstartOnFirstThread".into()),
        });
    }
    jvm.extend(jvm_args.into_iter().map(Argument::Plain));
    jvm.extend(
        [
            "-Djava.library.path=${natives_directory}",
            "-cp",
            "${classpath}",
        ]
        .map(|s| Argument::Plain(s.into())),
    );
    let mut game: Vec<Argument> = minecraft_arguments
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .map(|s| Argument::Plain(s.into()))
        .collect();
    for t in tweakers {
        game.push(Argument::Plain("--tweakClass".into()));
        game.push(Argument::Plain(t));
    }

    let (component, major) = java.unwrap_or_else(|| default_java(&mc_version));
    let profile = VersionInfo {
        id: mc_version,
        kind,
        main_class,
        arguments: Some(Arguments { game, jvm }),
        minecraft_arguments: None,
        assets: asset_index.as_ref().map(|a| a.id.clone()),
        asset_index,
        downloads: crate::meta::version::Downloads { client },
        libraries,
        java_version: Some(JavaVersion {
            component,
            major_version: major,
        }),
        inherits_from: None,
    };
    Ok((profile, local))
}

/// Runtime de Mojang para un perfil de Prism.
fn java_runtime(name: Option<&str>, majors: &[u32]) -> (String, u32) {
    const RUNTIMES: [(u32, &str); 5] = [
        (25, "java-runtime-epsilon"),
        (21, "java-runtime-delta"),
        (17, "java-runtime-gamma"),
        (16, "java-runtime-alpha"),
        (8, "jre-legacy"),
    ];
    if let Some(name) = name
        && let Some((major, n)) = RUNTIMES.iter().find(|(_, n)| *n == name)
    {
        return ((*n).to_owned(), *major);
    }
    // La versión más alta de las compatibles que Mojang publica
    for (major, n) in RUNTIMES {
        if majors.contains(&major) {
            return (n.to_owned(), major);
        }
    }
    ("jre-legacy".to_owned(), 8)
}

/// Sin indicación en el perfil: lo que usaría la versión vanilla (aproximado por versión).
fn default_java(mc: &str) -> (String, u32) {
    let minor: u32 = mc
        .split('.')
        .nth(1)
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    match minor {
        0..=16 => ("jre-legacy".into(), 8),
        17 => ("java-runtime-alpha".into(), 16),
        18..=20 => ("java-runtime-gamma".into(), 17),
        _ => ("java-runtime-delta".into(), 21),
    }
}

async fn fetch_patch(http: &reqwest::Client, c: &Component) -> Result<Patch> {
    let version = c
        .version()
        .ok_or_else(|| Error::Other(format!("el componente {} no indica versión", c.uid)))?;
    let url = format!("{META_URL}/{}/{version}.json", c.uid);
    Ok(http
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

fn settings_from_cfg(cfg: &HashMap<String, String>, mods: usize) -> InstanceSettings {
    let mut s = InstanceSettings::default();
    let on = |k: &str| cfg.get(k).is_some_and(|v| v == "true");
    let num = |k: &str| cfg.get(k).and_then(|v| v.parse::<u32>().ok());
    if on("OverrideMemory") {
        if let Some(min) = num("MinMemAlloc") {
            s.min_memory_mb = min;
        }
        if let Some(max) = num("MaxMemAlloc") {
            s.max_memory_mb = max;
        }
    } else if mods > 150 {
        // Packs grandes (GTNH, ATM...) no arrancan con 4 GB
        s.max_memory_mb = 6144;
    }
    if on("OverrideJavaArgs")
        && let Some(args) = cfg.get("JvmArgs")
    {
        s.extra_jvm_args = args.split_whitespace().map(str::to_owned).collect();
    }
    if s.validate().is_err() {
        s = InstanceSettings::default();
    }
    s
}

/// Copia `.minecraft/` (o `minecraft/`) al juego y las librerías locales a `libraries_dir`.
/// Devuelve el número de mods.
fn extract<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    root: &str,
    game_dir: &Path,
    libraries_dir: &Path,
    local: &[(String, String)],
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<()> {
    let game_prefixes = [format!("{root}.minecraft/"), format!("{root}minecraft/")];
    let local_by_file: HashMap<String, &str> = local
        .iter()
        .map(|(rel, file)| (format!("{root}libraries/{file}"), rel.as_str()))
        .collect();
    let total = zip.len() as u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().replace('\\', "/");
        let dest = if let Some(rel) = local_by_file.get(&name) {
            safe_join(libraries_dir, rel)
                .ok_or_else(|| Error::Other(format!("ruta peligrosa en el pack: {rel}")))?
        } else if let Some(rel) = game_prefixes
            .iter()
            .find_map(|p| name.strip_prefix(p.as_str()))
        {
            if entry.is_dir() || rel.is_empty() {
                continue;
            }
            safe_join(game_dir, rel)
                .ok_or_else(|| Error::Other(format!("ruta peligrosa en el pack: {name}")))?
        } else {
            continue;
        };
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        if i % 200 == 0 {
            progress(i as u64, total);
        }
    }
    progress(total, total);
    for (rel, file) in local {
        if !safe_join(libraries_dir, rel).is_some_and(|p| p.exists()) {
            return Err(Error::Other(format!(
                "falta la librería local {file} en el pack"
            )));
        }
    }
    Ok(())
}

fn count_mods<R: Read + Seek>(zip: &zip::ZipArchive<R>, root: &str) -> usize {
    let dirs = [
        format!("{root}.minecraft/mods/"),
        format!("{root}minecraft/mods/"),
    ];
    zip.file_names()
        .filter(|n| dirs.iter().any(|d| n.starts_with(d.as_str())) && n.ends_with(".jar"))
        .count()
}

/// Crea una instancia a partir de un zip de Prism/MultiMC.
/// `progress(hechos, total)` cuenta los archivos extraídos.
pub async fn import<R: Read + Seek + Send + 'static>(
    http: &reqwest::Client,
    instances: &InstanceManager,
    paths: &LauncherPaths,
    reader: R,
    group: Option<String>,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<Instance> {
    // 1. Leer metadatos (bloqueante: el zip puede pesar cientos de MB)
    let (mut zip, contents, mods) = tokio::task::spawn_blocking(move || -> Result<_> {
        let mut zip = zip::ZipArchive::new(reader)?;
        let contents = read_contents(&mut zip)?;
        let mods = count_mods(&zip, &contents.root);
        Ok((zip, contents, mods))
    })
    .await
    .map_err(|e| Error::Other(e.to_string()))??;

    let name = contents
        .cfg
        .get("name")
        .filter(|n| !n.is_empty())
        .cloned()
        .unwrap_or_else(|| contents.root.trim_end_matches('/').to_owned());
    let name = if name.is_empty() {
        "Instancia importada".to_owned()
    } else {
        name
    };
    let mc = contents
        .components
        .iter()
        .find(|c| c.uid == "net.minecraft")
        .and_then(|c| c.version().map(str::to_owned))
        .ok_or_else(|| Error::Other("el pack no indica la versión de Minecraft".into()))?;
    let loader_comp = contents
        .components
        .iter()
        .find(|c| known_loader(&c.uid).is_some());

    // 2. ¿Basta con nuestro instalador o hace falta un perfil propio?
    let needs_profile =
        !contents.patches.is_empty() || contents.components.iter().any(|c| !is_standard(&c.uid));
    let mut local = Vec::new();
    let mut profile = None;
    let mut loader = None;
    if needs_profile {
        let mut patches = Vec::new();
        for c in &contents.components {
            let patch = match contents.patches.get(&c.uid) {
                Some(p) => p.clone(),
                None => fetch_patch(http, c).await.map_err(|e| {
                    Error::Other(format!(
                        "no se pudo obtener el componente {} de Prism: {e}",
                        c.uid
                    ))
                })?,
            };
            patches.push(patch);
        }
        let (p, l) = build_profile(&patches)?;
        profile = Some(p);
        local = l;
    } else if let Some(c) = loader_comp {
        loader = Some(LoaderSpec {
            kind: known_loader(&c.uid).expect("filtrado arriba"),
            version: c
                .version()
                .ok_or_else(|| Error::Other(format!("el componente {} no indica versión", c.uid)))?
                .to_owned(),
        });
    }

    let mut instance = instances.create(&name, &mc, loader, group).await?;
    let game_dir = instances.game_dir(&instance.id);

    let result = async {
        if let Some(p) = &profile {
            crate::download::write_atomic(
                &instances.profile_path(&instance.id),
                &serde_json::to_vec_pretty(p)?,
            )
            .await?;
            instance.custom = Some(CustomProfile {
                loader: loader_comp
                    .and_then(|c| loader_name(&c.uid))
                    .map(str::to_owned),
                loader_version: loader_comp.and_then(|c| c.version()).map(str::to_owned),
            });
        }
        instance.settings = settings_from_cfg(&contents.cfg, mods);
        instances.save(&instance).await?;

        // 3. Extraer archivos del juego y librerías locales
        let root = contents.root.clone();
        let libraries_dir = paths.shared_dir().join("libraries");
        let target = game_dir.clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let task = tokio::task::spawn_blocking(move || {
            extract(
                &mut zip,
                &root,
                &target,
                &libraries_dir,
                &local,
                &move |d, t| {
                    let _ = tx.send((d, t));
                },
            )
        });
        while let Some((d, t)) = rx.recv().await {
            progress(d, t);
        }
        task.await.map_err(|e| Error::Other(e.to_string()))??;
        Ok::<_, Error>(())
    }
    .await;

    if let Err(e) = result {
        let _ = instances.delete(&instance.id).await;
        return Err(e);
    }
    Ok(instance)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::*;
    use crate::os::{Arch, Env, OsName};

    fn env(os: OsName, arch: Arch) -> Env {
        Env {
            os,
            arch,
            features: HashMap::new(),
        }
    }

    const MINECRAFT: &str = r#"{"formatVersion":1,"uid":"net.minecraft","version":"1.7.10","order":-2,"type":"release",
      "mainClass":"net.minecraft.client.main.Main","compatibleJavaMajors":[17,21,25,26],"compatibleJavaName":"java-runtime-epsilon",
      "mainJar":{"name":"com.mojang:minecraft:1.7.10:client","downloads":{"artifact":{"sha1":"e80d","size":5256245,"url":"https://launcher.mojang.com/v1/objects/e80d/client.jar"}}},
      "assetIndex":{"id":"1.7.10","sha1":"1863","size":72996,"totalSize":112396854,"url":"https://piston-meta.mojang.com/1.7.10.json"},
      "minecraftArguments":"--username ${auth_player_name} --version ${version_name} --gameDir ${game_directory}",
      "libraries":[{"name":"com.google.guava:guava:15.0","downloads":{"artifact":{"sha1":"a","size":1,"url":"https://libraries.minecraft.net/g15.jar"}}}]}"#;
    const LWJGL: &str = r#"{"formatVersion":1,"uid":"org.lwjgl3","version":"3.4.3","order":-1,"libraries":[
      {"name":"org.lwjgl:lwjgl:3.4.3","downloads":{"artifact":{"sha1":"b","size":1,"url":"https://repo1.maven.org/l.jar"}}},
      {"name":"org.lwjgl:lwjgl:3.4.3:natives-linux","downloads":{"artifact":{"sha1":"c","size":1,"url":"https://repo1.maven.org/ln.jar"}},"rules":[{"action":"allow","os":{"name":"linux"}}]},
      {"name":"org.lwjgl:lwjgl:3.4.3:natives-linux-arm64","downloads":{"artifact":{"sha1":"d","size":1,"url":"https://repo1.maven.org/la.jar"}},"rules":[{"action":"allow","os":{"name":"linux-arm64"}}]}]}"#;
    const FORGE: &str = r#"{"formatVersion":1,"uid":"net.minecraftforge","version":"10.13.4.1614","order":5,
      "+tweakers":["cpw.mods.fml.common.launcher.FMLTweaker"],"mainClass":"com.gtnewhorizons.retrofuturabootstrap.Main",
      "libraries":[{"name":"com.google.guava:guava:17.0","downloads":{"artifact":{"sha1":"e","size":1,"url":"https://libraries.minecraft.net/g17.jar"}}}]}"#;
    const PATCHES_EARLY: &str = r#"{"formatVersion":1,"uid":"me.eigenraven.lwjgl3ify.forgepatches","version":"3.1.0","order":3,
      "+jvmArgs":["-Dfile.encoding=UTF-8","--add-opens","java.base/java.io=ALL-UNNAMED"],
      "libraries":[{"name":"com.github.GTNewHorizons:lwjgl3ify:3.1.0:forgePatches","MMC-hint":"local"}]}"#;
    const LAUNCHARGS: &str = r#"{"formatVersion":1,"uid":"me.eigenraven.lwjgl3ify.launchargs","version":"3.1.0","order":100,
      "mainClass":"com.gtnewhorizons.retrofuturabootstrap.MainStartOnFirstThread","+traits":["FirstThreadOnMacOS"]}"#;

    fn patches() -> Vec<Patch> {
        // Mismo orden que mmc-pack.json de GTNH
        [LWJGL, MINECRAFT, PATCHES_EARLY, FORGE, LAUNCHARGS]
            .iter()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect()
    }

    #[test]
    fn builds_gtnh_profile() {
        let (p, local) = build_profile(&patches()).unwrap();
        assert_eq!(p.id, "1.7.10");
        assert_eq!(
            p.main_class,
            "com.gtnewhorizons.retrofuturabootstrap.MainStartOnFirstThread"
        );
        assert_eq!(p.java_component(), "java-runtime-epsilon");
        assert_eq!(p.assets_id(), "1.7.10");
        assert!(
            p.downloads
                .client
                .as_ref()
                .unwrap()
                .url
                .ends_with("client.jar")
        );

        // Forge (order 5) sustituye la guava de Minecraft
        let names: Vec<&str> = p.libraries.iter().map(|l| l.name.as_str()).collect();
        assert!(names.contains(&"com.google.guava:guava:17.0"));
        assert!(!names.contains(&"com.google.guava:guava:15.0"));

        assert_eq!(
            local,
            [(
                "com/github/GTNewHorizons/lwjgl3ify/3.1.0/lwjgl3ify-3.1.0-forgePatches.jar"
                    .to_owned(),
                "lwjgl3ify-3.1.0-forgePatches.jar".to_owned()
            )]
        );

        let linux = env(OsName::Linux, Arch::X86_64);
        let args = p.arguments.as_ref().unwrap();
        let jvm = crate::meta::version::resolve_args(&args.jvm, &linux);
        assert_eq!(jvm[0], "-Dfile.encoding=UTF-8");
        assert_eq!(jvm.last().unwrap(), "${classpath}");
        let mac = crate::meta::version::resolve_args(&args.jvm, &env(OsName::Osx, Arch::Arm64));
        assert_eq!(mac[0], "-XstartOnFirstThread");
        let game = crate::meta::version::resolve_args(&args.game, &linux);
        assert_eq!(
            &game[game.len() - 2..],
            ["--tweakClass", "cpw.mods.fml.common.launcher.FMLTweaker"]
        );
    }

    #[test]
    fn prism_rules_pick_the_right_natives() {
        let (p, _) = build_profile(&patches()).unwrap();
        let natives = |e: &Env| -> Vec<String> {
            p.libraries
                .iter()
                .filter(|l| l.is_native_jar() && l.applies(e))
                .map(|l| l.name.clone())
                .collect()
        };
        assert_eq!(
            natives(&env(OsName::Linux, Arch::X86_64)),
            ["org.lwjgl:lwjgl:3.4.3:natives-linux"]
        );
        assert_eq!(
            natives(&env(OsName::Linux, Arch::Arm64)),
            ["org.lwjgl:lwjgl:3.4.3:natives-linux-arm64"]
        );
        assert!(natives(&env(OsName::Windows, Arch::X86_64)).is_empty());
    }

    #[test]
    fn java_choice() {
        assert_eq!(
            java_runtime(None, &[17, 21]),
            ("java-runtime-delta".into(), 21)
        );
        assert_eq!(
            java_runtime(Some("java-runtime-gamma"), &[]),
            ("java-runtime-gamma".into(), 17)
        );
        assert_eq!(default_java("1.7.10").1, 8);
        assert_eq!(default_java("1.21.1").1, 21);
    }

    fn zip_with(files: &[(&str, &[u8])]) -> Vec<u8> {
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
    fn reads_pack_and_extracts() {
        let pack = br#"{"components":[{"uid":"org.lwjgl3","version":"3.4.3"},{"uid":"net.minecraft","version":"1.7.10"},
          {"uid":"me.eigenraven.lwjgl3ify.forgepatches","cachedVersion":"3.1.0"},{"uid":"net.minecraftforge","version":"10.13.4.1614"},
          {"uid":"me.eigenraven.lwjgl3ify.launchargs","cachedVersion":"3.1.0"}],"formatVersion":1}"#;
        let bytes = zip_with(&[
            (
                "GTNH/instance.cfg",
                b"InstanceType=OneSix\nname=GTNH 2.9.3\nOverrideMemory=false\n",
            ),
            ("GTNH/mmc-pack.json", pack),
            ("GTNH/patches/net.minecraft.json", MINECRAFT.as_bytes()),
            ("GTNH/patches/org.lwjgl3.json", LWJGL.as_bytes()),
            ("GTNH/patches/net.minecraftforge.json", FORGE.as_bytes()),
            (
                "GTNH/patches/me.eigenraven.lwjgl3ify.forgepatches.json",
                PATCHES_EARLY.as_bytes(),
            ),
            (
                "GTNH/patches/me.eigenraven.lwjgl3ify.launchargs.json",
                LAUNCHARGS.as_bytes(),
            ),
            ("GTNH/libraries/lwjgl3ify-3.1.0-forgePatches.jar", b"jar"),
            ("GTNH/.minecraft/mods/gregtech.jar", b"mod"),
            ("GTNH/.minecraft/config/a.cfg", b"cfg"),
            ("GTNH/.minecraft/../evil.txt", b"x"),
        ]);
        assert!(is_prism_pack(Cursor::new(&bytes)));

        let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let c = read_contents(&mut zip).unwrap();
        assert_eq!(c.root, "GTNH/");
        assert_eq!(c.cfg["name"], "GTNH 2.9.3");
        assert_eq!(c.patches.len(), 5);
        assert_eq!(c.components[2].version(), Some("3.1.0"));
        assert_eq!(count_mods(&zip, &c.root), 1);

        let patches: Vec<Patch> = c
            .components
            .iter()
            .map(|x| c.patches[&x.uid].clone())
            .collect();
        let (_, local) = build_profile(&patches).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let (game, libs) = (tmp.path().join("game"), tmp.path().join("libs"));
        // La ruta con `..` hace fallar la importación
        assert!(extract(&mut zip, &c.root, &game, &libs, &local, &|_, _| {}).is_err());
    }

    #[test]
    fn extracts_clean_pack() {
        let bytes = zip_with(&[
            (
                "mmc-pack.json",
                br#"{"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#,
            ),
            ("minecraft/mods/a.jar", b"mod"),
            ("minecraft/options.txt", b"o"),
        ]);
        let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let c = read_contents(&mut zip).unwrap();
        assert_eq!(c.root, "");
        let tmp = tempfile::tempdir().unwrap();
        extract(
            &mut zip,
            "",
            tmp.path(),
            &tmp.path().join("l"),
            &[],
            &|_, _| {},
        )
        .unwrap();
        assert!(tmp.path().join("mods/a.jar").exists());
        assert!(tmp.path().join("options.txt").exists());
    }

    #[test]
    fn settings_for_big_packs() {
        let cfg = parse_cfg("[General]\nOverrideMemory=true\nMinMemAlloc=2048\nMaxMemAlloc=8192\n");
        let s = settings_from_cfg(&cfg, 10);
        assert_eq!((s.min_memory_mb, s.max_memory_mb), (2048, 8192));
        assert_eq!(settings_from_cfg(&HashMap::new(), 255).max_memory_mb, 6144);
    }
}
