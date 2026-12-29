//! Archivos con tokens.
//!
//! Si hay llavero del sistema se guardan cifrados (`accounts.json.enc`) con una clave que solo
//! está en el llavero. Los tokens no van directamente al llavero porque el de Windows no admite
//! más de 2560 bytes. Sin llavero se guardan como siempre (`accounts.json`): solo los puede leer
//! el usuario que ejecuta el launcher. En Windows la carpeta de datos ya hereda los permisos
//! privados del perfil.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chacha20poly1305::aead::{Aead, Generate, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Error, Result, keychain};

const NONCE_LEN: usize = 24;

/// Lee y guarda los archivos con tokens. Se abre una vez al arrancar y se comparte.
#[derive(Clone, Default)]
pub struct Vault {
    /// `None`: no hay llavero o no se ha podido abrir, se guarda sin cifrar.
    cipher: Option<XChaCha20Poly1305>,
    unreadable: Arc<AtomicBool>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("encrypted", &self.cipher.is_some())
            .finish()
    }
}

impl Vault {
    /// Abre el llavero. Solo se le puede pedir al usuario que lo desbloquee si alguno de
    /// `files` ya está cifrado.
    pub async fn open(files: &[PathBuf]) -> Self {
        let needed = files.iter().any(|f| sealed_path(f).exists());
        Self::with_key(keychain::key(needed).await)
    }

    fn with_key(key: Option<keychain::Key>) -> Self {
        Self {
            cipher: key.map(|k| XChaCha20Poly1305::new(&k.into())),
            unreadable: Default::default(),
        }
    }

    /// Hay sesiones cifradas que no se han podido leer: el llavero sigue bloqueado o ya no
    /// tiene la clave.
    pub fn unreadable(&self) -> bool {
        self.unreadable.load(Ordering::Relaxed)
    }

    /// Lee `path`, cifrado o no. Si están los dos, el normal es más nuevo (se guardó con el
    /// llavero cerrado o con una versión anterior) y `merge` le añade lo que falte del cifrado.
    pub(crate) async fn load<T: Serialize + DeserializeOwned>(
        &self,
        path: &Path,
        merge: impl FnOnce(&mut T, T),
    ) -> Result<Option<T>> {
        let plain: Option<T> = parse(optional(read(path).await)?)?;
        let sealed = match optional(tokio::fs::read(sealed_path(path)).await)? {
            Some(bytes) => match self.unseal(path, &bytes) {
                Some(bytes) => parse(Some(bytes))?,
                None => {
                    if plain.is_none() {
                        self.unreadable.store(true, Ordering::Relaxed);
                    }
                    None
                }
            },
            None => None,
        };
        let Some(mut value) = plain else {
            return Ok(sealed);
        };
        if self.cipher.is_some() {
            if let Some(old) = sealed {
                merge(&mut value, old);
            }
            // Si no se puede cifrar ahora, la sesión sigue valiendo
            if let Err(e) = self.save(path, &value).await {
                eprintln!("no se pudo cifrar {}: {e}", path.display());
            }
        }
        Ok(Some(value))
    }

    pub(crate) async fn save<T: Serialize>(&self, path: &Path, value: &T) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(value)?;
        let Some(cipher) = &self.cipher else {
            // Lo cifrado se conserva por si el llavero vuelve
            return write(path, &bytes).await;
        };
        let nonce = XNonce::generate();
        let payload = Payload {
            msg: &bytes,
            aad: &file_id(path),
        };
        let data = cipher
            .encrypt(&nonce, payload)
            .map_err(|_| Error::Other("no se pudo cifrar la sesión".into()))?;
        write(&sealed_path(path), &[nonce.as_slice(), &data].concat()).await?;
        remove(path).await
    }

    pub(crate) async fn clear(&self, path: &Path) -> Result<()> {
        remove(path).await?;
        remove(&sealed_path(path)).await
    }

    fn unseal(&self, path: &Path, bytes: &[u8]) -> Option<Vec<u8>> {
        let (nonce, msg) = bytes.split_at_checked(NONCE_LEN)?;
        let aad = file_id(path);
        let nonce = XNonce::try_from(nonce).ok()?;
        self.cipher
            .as_ref()?
            .decrypt(&nonce, Payload { msg, aad: &aad })
            .ok()
    }
}

/// Va autenticado con el contenido: un archivo cifrado no vale en el sitio de otro.
fn file_id(path: &Path) -> Vec<u8> {
    let name = path.file_name().unwrap_or_default();
    name.as_encoded_bytes().to_vec()
}

fn sealed_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".enc");
    p.into()
}

fn parse<T: DeserializeOwned>(bytes: Option<Vec<u8>>) -> Result<Option<T>> {
    Ok(bytes.map(|b| serde_json::from_slice(&b)).transpose()?)
}

fn optional<T>(r: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

async fn remove(path: &Path) -> Result<()> {
    optional(tokio::fs::remove_file(path).await)?;
    Ok(())
}

/// Guarda `bytes` en `path` a través de un temporal que nace ya con permisos privados.
async fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    #[allow(unused_mut)]
    let mut options = tokio::fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    crate::download::write_with(path, bytes, options).await
}

/// Lee el archivo y, si lo guardó una versión anterior con permisos abiertos, los cierra.
async fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = tokio::fs::metadata(path).await
            && meta.permissions().mode() & 0o077 != 0
        {
            // Si no se puede (disco sin permisos de Unix), la sesión tiene que seguir valiendo
            let _ = tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).await;
        }
    }
    tokio::fs::read(path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    type List = Vec<String>;

    fn list(items: &[&str]) -> List {
        items.iter().map(|s| s.to_string()).collect()
    }

    async fn load(vault: &Vault, path: &Path) -> Option<List> {
        vault
            .load(path, |new, old: List| new.extend(old))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn encrypts_existing_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("accounts.json");
        Vault::default()
            .save(&path, &list(&["token-secreto"]))
            .await
            .unwrap();

        let vault = Vault::with_key(Some([7; 32]));
        let expected = Some(list(&["token-secreto"]));
        assert_eq!(load(&vault, &path).await, expected);
        assert!(!path.exists());
        let raw = std::fs::read(sealed_path(&path)).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("token-secreto"));
        assert_eq!(load(&vault, &path).await, expected);
        assert!(!vault.unreadable());

        vault.clear(&path).await.unwrap();
        assert_eq!(load(&vault, &path).await, None);
    }

    #[tokio::test]
    async fn locked_keychain_loses_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("accounts.json");
        let open = Vault::with_key(Some([7; 32]));
        open.save(&path, &list(&["vieja"])).await.unwrap();

        // Llavero cerrado: no se lee, y lo nuevo se guarda aparte
        let locked = Vault::default();
        assert_eq!(load(&locked, &path).await, None);
        assert!(locked.unreadable());
        locked.save(&path, &list(&["nueva"])).await.unwrap();
        let locked = Vault::default();
        assert_eq!(load(&locked, &path).await, Some(list(&["nueva"])));
        assert!(!locked.unreadable());

        // Al volver, se juntan
        let expected = Some(list(&["nueva", "vieja"]));
        assert_eq!(load(&open, &path).await, expected);
        assert!(!path.exists());
        assert_eq!(load(&open, &path).await, expected);
    }

    #[tokio::test]
    async fn rejects_another_key_or_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("accounts.json");
        let vault = Vault::with_key(Some([7; 32]));
        vault.save(&path, &list(&["a"])).await.unwrap();

        let other = Vault::with_key(Some([8; 32]));
        assert_eq!(load(&other, &path).await, None);
        assert!(other.unreadable());

        let moved = tmp.path().join("cloud.json");
        std::fs::rename(sealed_path(&path), sealed_path(&moved)).unwrap();
        assert_eq!(load(&vault, &moved).await, None);
    }

    #[tokio::test]
    async fn writes_and_leaves_no_temporary_files() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("datos/token.json");
        write(&path, b"uno").await.unwrap();
        write(&path, b"dos").await.unwrap();
        assert_eq!(read(&path).await.unwrap(), b"dos");
        let files = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(files, 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_the_owner_can_read() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let tmp = tempfile::tempdir().unwrap();

        let path = tmp.path().join("nuevo.json");
        write(&path, b"x").await.unwrap();
        assert_eq!(mode(&path), 0o600);

        // Guardado por una versión anterior
        let old = tmp.path().join("viejo.json");
        std::fs::write(&old, "x").unwrap();
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(read(&old).await.unwrap(), b"x");
        assert_eq!(mode(&old), 0o600);
    }
}
