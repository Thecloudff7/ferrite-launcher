//! Descargas concurrentes con verificación SHA-1 y reintentos.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use futures::{StreamExt, TryStreamExt};
use sha1::{Digest, Sha1};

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
}

impl Download {
    pub fn new(url: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            path: path.into(),
            sha1: None,
            size: None,
            executable: false,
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

    pub fn executable(mut self, yes: bool) -> Self {
        self.executable = yes;
        self
    }
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    hex::encode(Sha1::digest(bytes))
}

/// ¿Ya está el archivo en disco y es correcto?
///
/// Si conocemos el tamaño basta con compararlo (comprobar el hash de miles de
/// assets en cada arranque sería lento); el hash se verifica al descargar.
async fn is_present(d: &Download) -> bool {
    let Ok(meta) = tokio::fs::metadata(&d.path).await else {
        return false;
    };
    match (d.size, &d.sha1) {
        (Some(size), _) => meta.len() == size,
        (None, Some(sha1)) => tokio::fs::read(&d.path)
            .await
            .is_ok_and(|b| sha1_hex(&b).eq_ignore_ascii_case(sha1)),
        (None, None) => true,
    }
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
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, path).await?;
    Ok(())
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
