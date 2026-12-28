//! Archivos con tokens: solo los puede leer el usuario que ejecuta el launcher.
//!
//! En Windows la carpeta de datos ya hereda los permisos privados del perfil.

use std::path::Path;

use crate::Result;

/// Guarda `bytes` en `path` a través de un temporal que nace ya con permisos privados.
pub(crate) async fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    #[allow(unused_mut)]
    let mut options = tokio::fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    crate::download::write_with(path, bytes, options).await
}

/// Lee el archivo y, si lo guardó una versión anterior con permisos abiertos, los cierra.
pub(crate) async fn read(path: &Path) -> std::io::Result<Vec<u8>> {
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
