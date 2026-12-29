//! Clave de cifrado guardada en el llavero del sistema: Secret Service en Linux (GNOME Keyring,
//! KWallet, KeePassXC…) y el Administrador de credenciales en Windows.
//!
//! En macOS no se usa: la app no está firmada, y el Llavero pediría la contraseña tras cada
//! actualización.

use std::time::Duration;

pub(crate) type Key = [u8; 32];

/// Clave del llavero; la crea si no existe. `None` si no hay llavero o no se puede abrir.
/// `needed` indica que ya hay sesiones cifradas: solo entonces se pide desbloquearlo.
pub(crate) async fn key(needed: bool) -> Option<Key> {
    // Un llavero que no responde no puede impedir que se abra el launcher
    let timeout = Duration::from_secs(if needed { 60 } else { 5 });
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || tx.send(system::key("sesiones", needed)));
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(Ok(key))) => key,
        Ok(Ok(Err(e))) => {
            eprintln!("llavero no disponible: {e}");
            None
        }
        _ => {
            eprintln!("el llavero no responde");
            None
        }
    }
}

#[cfg(any(target_os = "linux", windows))]
fn new_key() -> Key {
    use chacha20poly1305::aead::Generate;
    chacha20poly1305::Key::generate().into()
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;

    use secret_service::blocking::SecretService;
    use secret_service::{EncryptionType, Error};

    use super::Key;

    /// `None` si está bloqueado y no se puede pedir la contraseña, o si nunca se ha
    /// configurado: crear uno abriría un asistente que el usuario no ha pedido.
    pub(super) fn key(name: &str, needed: bool) -> Result<Option<Key>, Error> {
        let service = SecretService::connect(EncryptionType::Dh)?;
        let attributes = HashMap::from([("application", "ferrite-launcher"), ("key", name)]);

        let find = || -> Result<Option<Key>, Error> {
            let found = service.search_items(attributes.clone())?;
            let item = match (found.unlocked.first(), found.locked.first()) {
                (Some(item), _) => item,
                (None, Some(item)) if needed => {
                    item.unlock()?;
                    item
                }
                (None, Some(_)) => return Err(Error::Locked),
                (None, None) => return Ok(None),
            };
            Ok(decode(&item.get_secret()?))
        };
        if let Some(key) = find()? {
            return Ok(Some(key));
        }

        let collection = match service.get_default_collection() {
            Err(Error::NoResult) => return Ok(None),
            c => c?,
        };
        if collection.is_locked()? {
            if !needed {
                return Ok(None);
            }
            // Algunos llaveros no dejan buscar mientras están bloqueados
            collection.unlock()?;
            if let Some(key) = find()? {
                return Ok(Some(key));
            }
        }
        // Como texto: KWallet y KeePassXC tratan mejor las contraseñas que los binarios
        let secret = hex::encode(super::new_key());
        collection.create_item(
            "Ferrite Launcher",
            attributes.clone(),
            secret.as_bytes(),
            true,
            "text/plain",
        )?;
        // Se usa la que ha quedado guardada de verdad
        find()
    }

    fn decode(secret: &[u8]) -> Option<Key> {
        hex::decode(secret).ok()?.try_into().ok()
    }
}

#[cfg(windows)]
mod system {
    use keyring::{Entry, Error};

    use super::Key;

    pub(super) fn key(name: &str, _needed: bool) -> Result<Option<Key>, Error> {
        let entry = Entry::new("Ferrite Launcher", name)?;
        let secret = match entry.get_secret() {
            Err(Error::NoEntry) => {
                entry.set_secret(&super::new_key())?;
                // Se usa la que ha quedado guardada de verdad
                entry.get_secret()?
            }
            other => other?,
        };
        Ok(secret.try_into().ok())
    }

    #[cfg(test)]
    pub(super) fn delete(name: &str) {
        let _ = Entry::new("Ferrite Launcher", name).and_then(|e| e.delete_credential());
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    pub(super) fn key(_: &str, _: bool) -> Result<Option<super::Key>, std::convert::Infallible> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn keeps_the_same_key() {
        let name = "prueba automática";
        super::system::delete(name);
        let first = super::system::key(name, false).unwrap();
        assert!(first.is_some());
        assert_eq!(super::system::key(name, true).unwrap(), first);
        super::system::delete(name);
    }

    /// Necesita un llavero desbloqueado:
    /// `dbus-run-session -- sh -c 'echo x | gnome-keyring-daemon --unlock --components=secrets
    /// && cargo test -p launcher-core keychain -- --ignored'`
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "usa el llavero de la sesión"]
    fn keeps_the_same_key() {
        let first = super::system::key("prueba", false).unwrap();
        assert!(first.is_some());
        assert_eq!(super::system::key("prueba", true).unwrap(), first);
    }
}
