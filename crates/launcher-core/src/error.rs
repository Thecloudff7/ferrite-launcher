use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("error de red: {0}")]
    Http(#[from] reqwest::Error),

    #[error("error de disco: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON inválido: {0}")]
    Json(#[from] serde_json::Error),

    #[error("zip inválido: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("{0}")]
    Auth(#[from] crate::auth::AuthError),

    #[error("no se encontró la carpeta de datos del sistema")]
    NoDataDir,

    #[error("descarga corrupta de {url} (sha1 esperado {expected}, recibido {got})")]
    HashMismatch {
        url: String,
        expected: String,
        got: String,
    },

    #[error("la versión {0} no existe")]
    UnknownVersion(String),

    #[error("la instancia {0} no existe")]
    UnknownInstance(String),

    #[error("Java: {0}")]
    Java(String),

    #[error("{0}")]
    Other(String),
}
