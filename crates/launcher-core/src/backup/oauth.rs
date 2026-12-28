//! Inicio de sesión OAuth para apps de escritorio: se abre el navegador y el
//! proveedor vuelve a `http://127.0.0.1:<puerto>/` con el código (RFC 8252 + PKCE).
//! Lo comparten todos los proveedores de copias.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::{Error, Result};

/// Tokens de un proveedor. Se guardan solo en este PC (`backup_accounts.json`):
/// nunca se suben a la cuenta del launcher.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OAuthSession {
    pub access_token: String,
    pub refresh_token: String,
    /// Segundos UNIX en los que caduca `access_token`.
    pub expires_at: u64,
    /// Cuenta conectada, para mostrarla.
    #[serde(default)]
    pub email: String,
}

impl OAuthSession {
    pub fn needs_refresh(&self, now: u64) -> bool {
        self.expires_at <= now + 60
    }
}

/// Login a medias: el navegador está abierto y se espera la vuelta.
#[derive(Debug)]
pub struct PendingLogin {
    /// Dirección que hay que abrir en el navegador.
    pub url: String,
    pub(crate) redirect_uri: String,
    pub(crate) verifier: String,
    state: String,
    listener: TcpListener,
}

/// Cuánto se espera a que el usuario termine en el navegador.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

pub const CANCELLED: &str = "inicio de sesión cancelado";

impl PendingLogin {
    /// Abre el puerto local y prepara la dirección de autorización.
    /// `params` son los propios del proveedor (client_id, scope...).
    pub async fn start(auth_url: &str, params: &[(&str, &str)]) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let redirect_uri = format!("http://127.0.0.1:{port}");
        let verifier = format!("{}{}", random(), random());
        let state = random();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut all: Vec<(&str, &str)> = params.to_vec();
        all.extend([
            ("response_type", "code"),
            ("redirect_uri", &redirect_uri),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ]);
        let url = reqwest::Url::parse_with_params(auth_url, &all)
            .map_err(|e| Error::Other(format!("dirección de login no válida: {e}")))?
            .to_string();
        Ok(Self {
            url,
            redirect_uri,
            verifier,
            state,
            listener,
        })
    }

    /// Espera a que el navegador vuelva y devuelve el código de autorización.
    pub async fn wait_code(&self) -> Result<String> {
        tokio::time::timeout(LOGIN_TIMEOUT, self.accept_loop())
            .await
            .map_err(|_| {
                Error::Other("se acabó el tiempo para iniciar sesión, inténtalo otra vez".into())
            })?
    }

    async fn accept_loop(&self) -> Result<String> {
        loop {
            let (mut sock, _) = self.listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let mut len = 0;
            // Basta con la primera línea de la petición.
            while len < buf.len() {
                let n = sock.read(&mut buf[len..]).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                len += n;
                if buf[..len].windows(2).any(|w| w == b"\r\n") {
                    break;
                }
            }
            let req = String::from_utf8_lossy(&buf[..len]);
            let Some(outcome) = parse_callback(&req, &self.state) else {
                // favicon.ico y similares
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                continue;
            };
            let (title, text) = match &outcome {
                Ok(_) => (
                    "Listo",
                    "Ya puedes cerrar esta pestaña y volver al launcher.",
                ),
                Err(_) => (
                    "No se ha podido conectar",
                    "Vuelve al launcher e inténtalo otra vez.",
                ),
            };
            let html = format!(
                "<!doctype html><meta charset=utf-8><title>{title}</title>\
                 <body style=\"font-family:system-ui;background:#111;color:#eee;display:grid;place-items:center;height:90vh\">\
                 <div style=\"text-align:center\"><h2>{title}</h2><p>{text}</p></div>"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
            return outcome;
        }
    }
}

/// `None` si la petición no es la vuelta del login.
fn parse_callback(req: &str, state: &str) -> Option<Result<String>> {
    let line = req.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let target = parts.next()?;
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/" {
        return None;
    }
    let get = |k: &str| {
        url.query_pairs()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.into_owned())
    };
    // Sin el `state` de este login no viene del proveedor: puede ser cualquier web o programa
    // del PC. Se ignora y se sigue esperando.
    if get("state").as_deref() != Some(state) {
        return None;
    }
    if let Some(err) = get("error") {
        return Some(Err(Error::Other(if err == "access_denied" {
            CANCELLED.into()
        } else {
            format!("el proveedor rechazó el inicio de sesión: {err}")
        })));
    }
    get("code").map(Ok)
}

fn random() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_parsing() {
        let ok = parse_callback("GET /?state=abc&code=4%2F0Ab&scope=x HTTP/1.1\r\n", "abc");
        assert_eq!(ok.unwrap().unwrap(), "4/0Ab");
        assert!(parse_callback("GET /favicon.ico HTTP/1.1\r\n", "abc").is_none());
        for forged in [
            "/?state=zzz&code=1",
            "/?code=1",
            "/?error=access_denied",
            "/?error=access_denied&state=zzz",
        ] {
            let req = format!("GET {forged} HTTP/1.1\r\n");
            assert!(parse_callback(&req, "abc").is_none(), "{forged}");
        }
        let denied = parse_callback("GET /?error=access_denied&state=abc HTTP/1.1\r\n", "abc");
        assert_eq!(denied.unwrap().unwrap_err().to_string(), CANCELLED);
    }

    #[tokio::test]
    async fn loopback_roundtrip() {
        let p = PendingLogin::start("https://example.com/auth", &[("client_id", "id")])
            .await
            .unwrap();
        assert!(p.url.contains("code_challenge_method=S256"));
        assert!(p.verifier.len() >= 43);
        let url = format!("{}/?code=xyz&state={}", p.redirect_uri, p.state);
        let forged = format!("{}/?error=access_denied", p.redirect_uri);
        let browser = tokio::spawn(async move {
            // Un intento ajeno no corta el login
            assert_eq!(reqwest::get(forged).await.unwrap().status(), 404);
            reqwest::get(url).await.unwrap().text().await.unwrap()
        });
        assert_eq!(p.wait_code().await.unwrap(), "xyz");
        assert!(browser.await.unwrap().contains("volver al launcher"));
    }
}
