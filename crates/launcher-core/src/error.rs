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

    #[error("{0}")]
    Auth(#[from] crate::auth::AuthError),

    #[error("no se encontró la carpeta de datos del sistema")]
    NoDataDir,
}
