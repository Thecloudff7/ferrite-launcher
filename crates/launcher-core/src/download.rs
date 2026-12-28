//! Descargas concurrentes con verificación SHA-1 y reintentos.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use futures::{StreamExt, TryStreamExt};
use sha1::{Digest, Sha1};
use tokio::io::AsyncWriteExt;

use crate::{Error, Result};

const CONCURRENCY: usize = 16;
const RETRIES: u32 = 3;

#[derive(Debug, Clone)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    /// Marca el archivo como ejecutable en Unix (binarios de Java).
    pub executable: bool,
    /// Si ya está en disco, comprobar solo el tamaño y no el hash.
    pub size_only: bool,
}

impl Download {
    pub fn new(url: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            path: path.into(),
            sha1: None,
            size: None,
            executable: false,
            size_only: false,
        }
    }

    pub fn sha1(mut self, sha1: impl Into<String>) -> Self {
        self.sha1 = Some(sha1.into());
        self
    }

    pub fn size(mut self, size: u64) -> Self {
        self.size = Some(size);
        self
    }

    /// Para los assets: son miles y leerlos enteros retrasaría el arranque.
    pub fn size_only(mut self) -> Self {
        self.size_only = true;
        self
    }

    pub fn executable(mut self, yes: bool) -> Self {
        self.executable = yes;
        self
    }
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    hex::encode(Sha1::digest(bytes))
}

/// Tamaño y fecha de los archivos con el hash ya comprobado desde que se abrió el launcher.
/// Así cada uno se lee entero una vez, y otra si cambia.
static VERIFIED: LazyLock<Mutex<HashMap<PathBuf, Stamp>>> = LazyLock::new(Default::default);

#[derive(PartialEq)]
struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
    sha1: String,
}

/// ¿Ya está el archivo en disco y es correcto?
async fn is_present(d: &Download) -> bool {
    let Ok(meta) = tokio::fs::metadata(&d.path).await else {
        return false;
    };
    if d.size.is_some_and(|size| meta.len() != size) {
        return false;
    }
    let Some(sha1) = &d.sha1 else {
        return true;
    };
    if d.size_only && d.size.is_some() {
        return true;
    }
    let stamp = Stamp {
        size: meta.len(),
        modified: meta.modified().ok(),
        sha1: sha1.to_ascii_lowercase(),
    };
    let known = || VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if stamp.modified.is_some() && known().get(&d.path) == Some(&stamp) {
        return true;
    }
    let path = d.path.clone();
    let got = tokio::task::spawn_blocking(move || sha1_file(&path)).await;
    let ok = matches!(got, Ok(Ok(got)) if got == stamp.sha1);
    if ok {
        known().insert(d.path.clone(), stamp);
    }
    ok
}

async fn fetch(http: &reqwest::Client, d: &Download) -> Result<()> {
    let bytes = http
        .get(&d.url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    if let Some(expected) = &d.sha1 {
        let got = sha1_hex(&bytes);
        if !got.eq_ignore_ascii_case(expected) {
            return Err(Error::HashMismatch {
                url: d.url.clone(),
                expected: expected.clone(),
                got,
            });
        }
    }
    write_atomic(&d.path, &bytes).await?;
    #[cfg(unix)]
    if d.executable {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&d.path, std::fs::Permissions::from_mode(0o755)).await?;
    }
    Ok(())
}

pub(crate) async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_with(path, bytes, tokio::fs::OpenOptions::new()).await
}

/// Escribe en un temporal propio de esta escritura (creado con `options`) y lo renombra: dos
/// guardados a la vez del mismo archivo no se mezclan.
pub(crate) async fn write_with(
    path: &Path,
    bytes: &[u8],
    mut options: tokio::fs::OpenOptions,
) -> Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.part", uuid::Uuid::new_v4().simple()));
    options.write(true).create_new(true);
    let result = async {
        let mut file = options.open(&tmp).await?;
        file.write_all(bytes).await?;
        file.flush().await?;
        drop(file);
        tokio::fs::rename(&tmp, path).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    Ok(result?)
}

pub async fn download_one(http: &reqwest::Client, d: &Download) -> Result<()> {
    if is_present(d).await {
        return Ok(());
    }
    let mut last = None;
    for attempt in 0..RETRIES {
        match fetch(http, d).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                tokio::time::sleep(std::time::Duration::from_millis(500 * (attempt as u64 + 1)))
                    .await;
            }
        }
    }
    Err(last.expect("al menos un intento"))
}

/// Descarga un archivo grande a `dest` sin tenerlo entero en memoria, comprobando el SHA-1.
pub async fn download_to_file(
    http: &reqwest::Client,
    url: &str,
    sha1: Option<&str>,
    dest: &Path,
) -> Result<()> {
    let mut res = http.get(url).send().await?.error_for_status()?;
    let mut out = tokio::io::BufWriter::new(tokio::fs::File::create(dest).await?);
    let mut hasher = Sha1::new();
    while let Some(chunk) = res.chunk().await? {
        hasher.update(&chunk);
        out.write_all(&chunk).await?;
    }
    out.flush().await?;
    let got = hex::encode(hasher.finalize());
    match sha1 {
        Some(expected) if !got.eq_ignore_ascii_case(expected) => Err(Error::HashMismatch {
            url: url.to_owned(),
            expected: expected.to_owned(),
            got,
        }),
        _ => Ok(()),
    }
}

/// SHA-1 de un archivo, leído por trozos. Bloquea: llamar desde `spawn_blocking`.
pub fn sha1_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex::encode(hasher.finalize())),
            n => hasher.update(&buf[..n]),
        }
    }
}

/// Descarga todo lo que falte. `progress(hechos, total)` se llama tras cada archivo.
pub async fn download_all(
    http: &reqwest::Client,
    items: Vec<Download>,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<()> {
    let total = items.len() as u64;
    let done = AtomicU64::new(0);
    progress(0, total);
    futures::stream::iter(items)
        .map(|d| {
            let done = &done;
            async move {
                download_one(http, &d).await?;
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                Ok::<_, Error>(())
            }
        })
        .buffer_unordered(CONCURRENCY)
        .try_collect::<()>()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_of_known_value() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[tokio::test]
    async fn downloads_to_file_and_checks_the_hash() {
        use tokio::io::AsyncReadExt;
        let body = vec![7u8; 700_000];
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/pack.zip", listener.local_addr().unwrap());
        let served = body.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let _ = sock.read(&mut [0u8; 4096]).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    served.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&served).await;
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("pack.zip");
        let http = reqwest::Client::new();
        let sha1 = sha1_hex(&body);
        download_to_file(&http, &url, Some(&sha1), &dest)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(sha1_file(&dest).unwrap(), sha1);
        let bad = download_to_file(&http, &url, Some("00"), &dest).await;
        assert!(matches!(bad, Err(Error::HashMismatch { .. })));
    }

    #[tokio::test]
    async fn simultaneous_writes_do_not_mix() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("instance.json");
        let bodies: Vec<Vec<u8>> = (0..20u8).map(|n| vec![n; 50_000]).collect();
        let writes = bodies.iter().map(|b| write_atomic(&path, b));
        for r in futures::future::join_all(writes).await {
            r.unwrap();
        }
        assert!(bodies.contains(&std::fs::read(&path).unwrap()));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn same_size_corruption_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lib.jar");
        let d = Download::new("u", &path).size(3).sha1(sha1_hex(b"abc"));
        std::fs::write(&path, b"abX").unwrap();
        assert!(!is_present(&d).await);
        assert!(is_present(&d.clone().size_only()).await);
        std::fs::write(&path, b"abc").unwrap();
        assert!(is_present(&d).await);

        // Ya comprobado, pero cambia después
        std::fs::write(&path, b"abX").unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(later).unwrap();
        assert!(!is_present(&d).await);
    }

    #[tokio::test]
    async fn presence_by_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        tokio::fs::write(&path, b"abc").await.unwrap();
        assert!(is_present(&Download::new("u", &path).size(3)).await);
        assert!(!is_present(&Download::new("u", &path).size(4)).await);
        assert!(
            is_present(&Download::new("u", &path).sha1("a9993e364706816aba3e25717850c26c9cd0d89d"))
                .await
        );
        assert!(!is_present(&Download::new("u", dir.path().join("nope"))).await);
    }
}
