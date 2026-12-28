//! Archivos con tokens: solo los puede leer el usuario que ejecuta el launcher.
//!
//! En Windows la carpeta de datos ya hereda los permisos privados del perfil.

use std::path::Path;

use tokio::io::AsyncWriteExt;

use crate::Result;

/// Guarda `bytes` en `path` a través de un temporal que nace ya con permisos privados.
pub(crate) async fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.part", uuid::Uuid::new_v4().simple()));
    let result = write_and_rename(Path::new(&tmp), path, bytes).await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    result
}

async fn write_and_rename(tmp: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(tmp).await?;
    file.write_all(bytes).await?;
    file.flush().await?;
    drop(file);
    tokio::fs::rename(tmp, path).await?;
    Ok(())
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
