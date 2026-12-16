use md5::{Digest, Md5};
use uuid::{Builder, Uuid};

use super::AuthError;

/// El mismo UUID que genera el servidor vanilla en modo offline:
/// `UUID.nameUUIDFromBytes(("OfflinePlayer:" + name).getBytes(UTF_8))` en Java.
pub fn offline_uuid(username: &str) -> Uuid {
    let hash: [u8; 16] = Md5::digest(format!("OfflinePlayer:{username}")).into();
    Builder::from_md5_bytes(hash).into_uuid()
}

pub(super) fn validate_username(name: &str) -> Result<(), AuthError> {
    let ok = (3..=16).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(AuthError::InvalidUsername)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_java_name_uuid_from_bytes() {
        // Valor conocido: UUID offline de "Notch"
        assert_eq!(
            offline_uuid("Notch").to_string(),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    #[test]
    fn username_rules() {
        assert!(validate_username("Steve_01").is_ok());
        assert!(validate_username("ab").is_err());
        assert!(validate_username("con espacio").is_err());
        assert!(validate_username("abcdefghijklmnopq").is_err());
    }
}
