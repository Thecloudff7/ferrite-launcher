//! Javas que instala el propio launcher, y la elección del que necesita cada versión.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::config::JavaConfig;
use super::detect::{self, JavaInfo};
use super::provider::{self, Archive, Build, Provider};
use crate::os::{Env, OsName};
use crate::paths::LauncherPaths;
use crate::{Error, Result};

const META_FILE: &str = ".ferrite-java.json";

/// Un Java instalado por el launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedJava {
    pub provider: Provider,
    pub major: u32,
    pub version: String,
    /// Ejecutable. No se guarda en el archivo de metadatos: depende de dónde esté la carpeta.
    #[serde(default, skip_deserializing)]
    pub path: PathBuf,
}

/// Ejecutable del juego dentro de la carpeta de un Java (`javaw` en Windows: sin consola).
pub fn home_executable(home: &Path, os: OsName) -> PathBuf {
    match os {
        OsName::Windows => home.join("bin").join("javaw.exe"),
        _ => home.join("bin").join("java"),
    }
}

/// Turno para instalar o borrar el Java de una carpeta. Es global porque también se
/// instala al lanzar una instancia, desde otro [`JavaManager`].
async fn lock_dir(dir: &Path) -> tokio::sync::OwnedMutexGuard<()> {
    type Locks = Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>;
    static LOCKS: LazyLock<Locks> = LazyLock::new(Default::default);
    let lock = LOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(dir.to_owned())
        .or_default()
        .clone();
    lock.lock_owned().await
}

pub struct JavaManager<'a> {
    pub http: &'a reqwest::Client,
    pub paths: &'a LauncherPaths,
    pub env: &'a Env,
}

pub type ProgressFn<'a> = &'a (dyn Fn(u64, u64) + Send + Sync);

impl JavaManager<'_> {
    fn dir_for(&self, provider: Provider, major: u32) -> PathBuf {
        self.paths
            .managed_java_dir()
            .join(format!("{}-{major}", provider.id()))
    }

    /// Instalación de `provider`/`major`, si está completa.
    pub async fn installed(&self, provider: Provider, major: u32) -> Option<ManagedJava> {
        let dir = self.dir_for(provider, major);
        let bytes = tokio::fs::read(dir.join(META_FILE)).await.ok()?;
        let mut java: ManagedJava = serde_json::from_slice(&bytes).ok()?;
        java.path = home_executable(&dir, self.env.os);
        java.path.is_file().then_some(java)
    }

    /// Todos los Javas instalados por el launcher (cualquier versión, no solo las LTS).
    pub async fn list(&self) -> Vec<ManagedJava> {
        let mut out = Vec::new();
        let Ok(mut dir) = tokio::fs::read_dir(self.paths.managed_java_dir()).await else {
            return out;
        };
        while let Ok(Some(entry)) = dir.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((id, major)) = name.rsplit_once('-') else {
                continue;
            };
            let (Some(provider), Ok(major)) = (
                Provider::ALL.into_iter().find(|p| p.id() == id),
                major.parse::<u32>(),
            ) else {
                continue;
            };
            out.extend(self.installed(provider, major).await);
        }
        out.sort_by_key(|j| (std::cmp::Reverse(j.major), j.provider.id()));
        out
    }

    pub async fn remove(&self, provider: Provider, major: u32) -> Result<()> {
        let dir = self.dir_for(provider, major);
        let _turn = lock_dir(&dir).await;
        match tokio::fs::remove_dir_all(dir).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Descarga e instala `provider`/`major`. Si ya está instalado lo devuelve sin más.
    pub async fn install(
        &self,
        provider: Provider,
        major: u32,
        progress: ProgressFn<'_>,
    ) -> Result<ManagedJava> {
        self.install_from(provider, major, None, progress).await
    }

    /// Como [`install`](Self::install), con otra URL base para la API del proveedor (pruebas).
    pub async fn install_from(
        &self,
        provider: Provider,
        major: u32,
        api_base: Option<&str>,
        progress: ProgressFn<'_>,
    ) -> Result<ManagedJava> {
        let final_dir = self.dir_for(provider, major);
        // Si otra instalación del mismo Java está en marcha, se espera y se aprovecha.
        let _turn = lock_dir(&final_dir).await;
        if let Some(java) = self.installed(provider, major).await {
            return Ok(java);
        }
        let build = provider::resolve_at(self.http, provider, major, self.env, api_base).await?;

        let work = self
            .paths
            .managed_java_dir()
            .join(format!(".tmp-{}-{major}", provider.id()));
        let _ = tokio::fs::remove_dir_all(&work).await;
        tokio::fs::create_dir_all(&work).await?;
        let result = self
            .install_build(&build, provider, major, &work, &final_dir, progress)
            .await;
        let _ = tokio::fs::remove_dir_all(&work).await;
        result
    }

    async fn install_build(
        &self,
        build: &Build,
        provider: Provider,
        major: u32,
        work: &Path,
        final_dir: &Path,
        progress: ProgressFn<'_>,
    ) -> Result<ManagedJava> {
        let archive = work.join("archive");
        download_archive(self.http, build, &archive, progress).await?;

        let extract_dir = work.join("extract");
        let (kind, src, dst) = (build.archive, archive.clone(), extract_dir.clone());
        tokio::task::spawn_blocking(move || extract(kind, &src, &dst))
            .await
            .map_err(|e| Error::Other(e.to_string()))??;

        let os = self.env.os;
        let home = find_home(&extract_dir, os).ok_or_else(|| {
            Error::Java("el paquete descargado no contiene un Java (falta bin/java)".into())
        })?;

        let meta = ManagedJava {
            provider,
            major,
            version: build.version.clone(),
            path: PathBuf::new(),
        };
        tokio::fs::write(home.join(META_FILE), serde_json::to_vec(&meta)?).await?;
        // La carpeta final solo aparece con el Java completo y el archivo de metadatos.
        let _ = tokio::fs::remove_dir_all(final_dir).await;
        tokio::fs::rename(&home, final_dir).await?;

        let exe = home_executable(final_dir, os);
        if !exe.is_file() {
            return Err(Error::Java(format!("falta {}", exe.display())));
        }
        progress(1, 1);
        Ok(ManagedJava { path: exe, ..meta })
    }

    /// Elige (y si hace falta descarga) el Java para una versión de Minecraft que pide
    /// `required` (la versión principal) y, en el runtime de Mojang, el componente `component`.
    ///
    /// Orden: uno ya instalado por el launcher > uno del sistema con la misma versión >
    /// descargar del proveedor elegido, con los demás como alternativa si falla.
    pub async fn select(
        &self,
        required: u32,
        component: &str,
        cfg: &JavaConfig,
        progress: ProgressFn<'_>,
    ) -> Result<PathBuf> {
        let major = provider::open_major(required);
        let mojang_dir = self.paths.shared_dir().join("java");

        // 1. Ya descargado
        if cfg.provider == Provider::Mojang {
            if let Some(exe) = super::installed_runtime(&mojang_dir, component, self.env) {
                return Ok(exe);
            }
        } else if let Some(j) = self.installed(cfg.provider, major).await {
            return Ok(j.path);
        }

        // 2. Java del sistema
        if cfg.use_system
            && let Some(j) = find_system(&detect::detect_system().await, major, self.env)
        {
            return Ok(detect::windowed(&j.path, self.env.os));
        }

        // 3. Descargar, con el proveedor elegido primero
        let mut order = vec![cfg.provider];
        order.extend(Provider::ALL.into_iter().filter(|p| *p != cfg.provider));
        let mut first_error = None;
        for p in order {
            let attempt = if p == Provider::Mojang {
                super::ensure_runtime(self.http, &mojang_dir, component, self.env, progress).await
            } else {
                self.install(p, major, progress).await.map(|j| j.path)
            };
            match attempt {
                Ok(exe) => return Ok(exe),
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        Err(first_error.expect("al menos un proveedor"))
    }
}

/// Un Java del sistema que sirve para `major`: misma versión principal y la arquitectura del
/// launcher (si se sabe).
pub fn find_system(list: &[JavaInfo], major: u32, env: &Env) -> Option<JavaInfo> {
    list.iter()
        .find(|j| j.major == major && j.arch.is_none_or(|a| a == env.arch))
        .cloned()
}

async fn download_archive(
    http: &reqwest::Client,
    build: &Build,
    dest: &Path,
    progress: ProgressFn<'_>,
) -> Result<()> {
    use tokio::io::AsyncWriteExt;

    let mut resp = http.get(&build.url).send().await?.error_for_status()?;
    let total = resp.content_length().or(build.size).unwrap_or(0);
    let mut file = tokio::fs::File::create(dest).await?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    progress(0, total);
    while let Some(chunk) = resp.chunk().await? {
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        progress(done, total.max(done));
    }
    file.flush().await?;
    if let Some(expected) = &build.sha256 {
        let got = hex::encode(hasher.finalize());
        if !got.eq_ignore_ascii_case(expected) {
            return Err(Error::HashMismatch {
                url: build.url.clone(),
                expected: expected.clone(),
                got,
            });
        }
    }
    Ok(())
}

fn extract(kind: Archive, archive: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    match kind {
        Archive::TarGz => {
            let file = std::fs::File::open(archive)?;
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
            tar.set_preserve_permissions(true);
            // `unpack` descarta las entradas que se salen de `dest` (`..`, rutas absolutas).
            tar.unpack(dest)?;
        }
        Archive::Zip => {
            let mut zip = zip::ZipArchive::new(std::fs::File::open(archive)?)?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                let Some(rel) = entry.enclosed_name() else {
                    continue;
                };
                let out = dest.join(rel);
                if entry.is_dir() {
                    std::fs::create_dir_all(&out)?;
                    continue;
                }
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut f = std::fs::File::create(&out)?;
                std::io::copy(&mut entry.by_ref().take(u64::MAX), &mut f)?;
                #[cfg(unix)]
                if let Some(mode) = entry.unix_mode() {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode))?;
                }
            }
        }
    }
    Ok(())
}

/// La carpeta con `bin/java` dentro de lo extraído (hasta 4 niveles). En macOS es
/// `*.jdk/Contents/Home`. Se ignoran los atajos (`bin` como enlace) que dejan algunos paquetes.
fn find_home(root: &Path, os: OsName) -> Option<PathBuf> {
    let mut level = vec![root.to_path_buf()];
    for _ in 0..5 {
        let mut next = Vec::new();
        for dir in &level {
            let bin_is_link = std::fs::symlink_metadata(dir.join("bin"))
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            if !bin_is_link && detect::exe_in_home(dir, os).is_some() {
                return Some(dir.clone());
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.path())
                .collect();
            dirs.sort();
            next.extend(dirs);
        }
        level = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::Arch;
    use std::collections::HashMap;
    use std::io::Write;

    fn env() -> Env {
        Env {
            os: OsName::current(),
            arch: Arch::current(),
            features: HashMap::new(),
        }
    }

    fn java(major: u32, arch: Option<Arch>) -> JavaInfo {
        JavaInfo {
            path: PathBuf::from(format!("/j{major}/bin/java")),
            major,
            version: major.to_string(),
            arch,
            vendor: None,
        }
    }

    #[test]
    fn system_java_must_match_version_and_arch() {
        let env = env();
        let other = if env.arch == Arch::Arm64 {
            Arch::X86_64
        } else {
            Arch::Arm64
        };
        let list = [
            java(17, Some(other)),
            java(21, None),
            java(17, Some(env.arch)),
        ];
        assert_eq!(find_system(&list, 17, &env).unwrap().arch, Some(env.arch));
        assert!(find_system(&list, 21, &env).is_some());
        assert!(find_system(&list, 8, &env).is_none());
        assert!(find_system(&list[..1], 17, &env).is_none());
    }

    /// `.tar.gz` con un Java falso dentro de `jdk-X-jre/`.
    fn fake_tar_gz(top: &str) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (name, mode) in [("bin/java", 0o755), ("lib/modules", 0o644)] {
            let data = b"contenido";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(mode);
            h.set_cksum();
            tar.append_data(&mut h, format!("{top}/{name}"), &data[..])
                .unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn fake_zip(top: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for name in ["bin/java", "bin/java.exe", "lib/modules"] {
            zip.start_file(format!("{top}/{name}"), opts).unwrap();
            zip.write_all(b"contenido").unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn extracts_tar_gz_and_finds_home() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("a.tar.gz");
        std::fs::write(&archive, fake_tar_gz("jdk-21-jre")).unwrap();
        let out = tmp.path().join("out");
        extract(Archive::TarGz, &archive, &out).unwrap();
        assert_eq!(find_home(&out, OsName::Linux), Some(out.join("jdk-21-jre")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(out.join("jdk-21-jre/bin/java"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111);
        }
    }

    #[test]
    fn extracts_zip_and_finds_home() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("a.zip");
        std::fs::write(&archive, fake_zip("jdk-17-jre")).unwrap();
        let out = tmp.path().join("out");
        extract(Archive::Zip, &archive, &out).unwrap();
        assert_eq!(
            find_home(&out, OsName::Windows),
            Some(out.join("jdk-17-jre"))
        );
    }

    #[test]
    fn find_home_handles_macos_layout_and_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("jdk-21.jdk/Contents/Home");
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin/java"), b"").unwrap();
        assert_eq!(find_home(tmp.path(), OsName::Osx), Some(home));
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(find_home(empty.path(), OsName::Linux), None);
    }

    #[cfg(unix)]
    #[test]
    fn find_home_skips_symlinked_shortcuts() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("zulu.jre/Contents/Home");
        std::fs::create_dir_all(real.join("bin")).unwrap();
        std::fs::write(real.join("bin/java"), b"").unwrap();
        std::os::unix::fs::symlink("zulu.jre/Contents/Home/bin", tmp.path().join("bin")).unwrap();
        assert_eq!(find_home(tmp.path(), OsName::Linux), Some(real));
    }

    /// Servidor HTTP mínimo: una ruta de API y la descarga.
    async fn serve(archive: Vec<u8>, sha256: String) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let api = format!(
            r#"[{{"binary":{{"package":{{"checksum":"{sha256}","link":"{base}/dl/jre.tar.gz","name":"jre.tar.gz","size":{}}}}},"version":{{"semver":"21.0.5+11"}}}}]"#,
            archive.len()
        );
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let (api, archive) = (api.clone(), archive.clone());
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let body = if req.starts_with("GET /dl/") {
                        archive
                    } else {
                        api.into_bytes()
                    };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(head.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });
        base
    }

    fn manager<'a>(
        http: &'a reqwest::Client,
        paths: &'a LauncherPaths,
        env: &'a Env,
    ) -> JavaManager<'a> {
        JavaManager { http, paths, env }
    }

    #[tokio::test]
    async fn installs_lists_and_removes_a_managed_java() {
        let archive = fake_tar_gz("jdk-21.0.5+11-jre");
        let base = serve(archive.clone(), hex::encode(Sha256::digest(&archive))).await;
        let tmp = tempfile::tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path());
        let http = reqwest::Client::new();
        let mut env = env();
        env.os = OsName::Linux; // el archivo de prueba es de Linux
        let m = manager(&http, &paths, &env);

        let last = std::sync::atomic::AtomicU64::new(0);
        let progress =
            |done: u64, _total: u64| last.store(done, std::sync::atomic::Ordering::Relaxed);
        let j = m
            .install_from(Provider::Temurin, 21, Some(&base), &progress)
            .await
            .unwrap();
        assert_eq!((j.major, j.version.as_str()), (21, "21.0.5+11"));
        assert!(j.path.ends_with("temurin-21/bin/java") && j.path.is_file());
        assert!(last.load(std::sync::atomic::Ordering::Relaxed) > 0);
        assert!(!paths.managed_java_dir().join(".tmp-temurin-21").exists());

        assert_eq!(m.list().await, std::slice::from_ref(&j));
        // segunda vez: ya instalado, no vuelve a pedir nada (la API ya no existe)
        let again = m
            .install_from(
                Provider::Temurin,
                21,
                Some("http://127.0.0.1:1"),
                &|_, _| {},
            )
            .await
            .unwrap();
        assert_eq!(again, j);

        // `select` lo reutiliza sin red
        let cfg = JavaConfig {
            use_system: false,
            ..JavaConfig::default()
        };
        assert_eq!(
            m.select(21, "java-runtime-delta", &cfg, &|_, _| {})
                .await
                .unwrap(),
            j.path
        );

        m.remove(Provider::Temurin, 21).await.unwrap();
        assert!(m.list().await.is_empty());
        m.remove(Provider::Temurin, 21).await.unwrap();
    }

    #[tokio::test]
    async fn simultaneous_installs_and_removals_take_turns() {
        let archive = fake_tar_gz("jdk-21-jre");
        let base = serve(archive.clone(), hex::encode(Sha256::digest(&archive))).await;
        let tmp = tempfile::tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path());
        let http = reqwest::Client::new();
        let mut env = env();
        env.os = OsName::Linux;
        // Uno desde Ajustes y otro al lanzar una instancia
        let (a, b) = (manager(&http, &paths, &env), manager(&http, &paths, &env));
        let downloads = std::sync::atomic::AtomicU64::new(0);
        let progress = |done: u64, _: u64| {
            if done == 0 {
                downloads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        };

        let (x, y) = tokio::join!(
            a.install_from(Provider::Temurin, 21, Some(&base), &progress),
            b.install_from(Provider::Temurin, 21, Some(&base), &progress),
        );
        assert_eq!(x.unwrap(), y.unwrap());
        assert_eq!(downloads.load(std::sync::atomic::Ordering::Relaxed), 1);

        a.remove(Provider::Temurin, 21).await.unwrap();
        let (installed, removed) = tokio::join!(
            a.install_from(Provider::Temurin, 21, Some(&base), &progress),
            b.remove(Provider::Temurin, 21),
        );
        // El borrado espera a que la instalación acabe bien
        installed.unwrap();
        removed.unwrap();
        assert!(a.list().await.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_corrupt_download() {
        let archive = fake_tar_gz("jdk-21-jre");
        let base = serve(archive, "00".repeat(32)).await;
        let tmp = tempfile::tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path());
        let http = reqwest::Client::new();
        let mut env = env();
        env.os = OsName::Linux;
        let err = manager(&http, &paths, &env)
            .install_from(Provider::Temurin, 21, Some(&base), &|_, _| {})
            .await
            .unwrap_err();
        assert!(matches!(err, Error::HashMismatch { .. }), "{err}");
        let m = manager(&http, &paths, &env);
        assert!(m.installed(Provider::Temurin, 21).await.is_none());
        // no deja restos
        let left: Vec<_> = std::fs::read_dir(paths.managed_java_dir())
            .unwrap()
            .flatten()
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
