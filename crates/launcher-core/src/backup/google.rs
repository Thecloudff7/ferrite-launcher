//! Google Drive. Las copias van a una carpeta visible «Ferrite Launcher» del Drive del
//! usuario, con el permiso `drive.file`: el launcher solo ve los archivos que ha
//! creado él, nunca el resto del Drive.
//!
//! Hace falta un cliente OAuth de tipo «App de escritorio» (ver README). En las apps
//! de escritorio Google no trata el «secreto» como secreto, pero aun así se pasa por
//! variable de entorno o al compilar en vez de dejarlo en el repositorio.

use std::path::Path;

use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use super::archive::BackupMeta;
use super::oauth::{OAuthSession, PendingLogin};
use super::{Progress, RemoteBackup};
use crate::{Error, Result};

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const FOLDER_NAME: &str = "Ferrite Launcher";
/// Nombre de la carpeta cuando el launcher se llamaba «Rust Launcher».
const OLD_FOLDER_NAME: &str = "Rust Launcher";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
/// Propiedad que marca los archivos del launcher, para encontrarlos.
const TAG_KEY: &str = "rmcl";
const TAG_VALUE: &str = "backup";
const FIELDS: &str = "id,name,size,createdTime,description,appProperties";
/// Trozos de la subida reanudable. Tiene que ser múltiplo de 256 KiB.
const CHUNK: u64 = 8 * 1024 * 1024;

pub const SESSION_EXPIRED: &str = "la conexión con Google Drive ha caducado, vuelve a conectarla";

#[derive(Debug, Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
}

/// Direcciones de Google. Se cambian en los tests por un servidor local.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub api: String,
    pub upload: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com/drive/v3".into(),
            upload: "https://www.googleapis.com/upload/drive/v3".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GoogleDrive {
    http: reqwest::Client,
    cfg: GoogleConfig,
    ep: Endpoints,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct FileList {
    #[serde(default)]
    files: Vec<DriveFile>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct DriveFile {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

impl DriveFile {
    fn into_backup(self) -> Option<RemoteBackup> {
        let meta: BackupMeta = serde_json::from_str(self.description.as_deref()?).ok()?;
        Some(RemoteBackup {
            id: self.id,
            name: self.name,
            size: self.size.and_then(|s| s.parse().ok()).unwrap_or(0),
            meta,
        })
    }
}

impl GoogleDrive {
    /// `http` no debe seguir redirecciones: la subida reanudable responde 308.
    pub fn new(http: reqwest::Client, cfg: GoogleConfig) -> Self {
        Self::with_endpoints(http, cfg, Endpoints::default())
    }

    pub fn with_endpoints(http: reqwest::Client, cfg: GoogleConfig, ep: Endpoints) -> Self {
        Self { http, cfg, ep }
    }

    pub async fn begin_login(&self) -> Result<PendingLogin> {
        PendingLogin::start(
            &self.ep.auth,
            &[
                ("client_id", &self.cfg.client_id),
                ("scope", SCOPE),
                // Para recibir refresh token y no pedir permiso cada hora.
                ("access_type", "offline"),
                ("prompt", "consent"),
            ],
        )
        .await
    }

    pub async fn finish_login(&self, pending: &PendingLogin, now: u64) -> Result<OAuthSession> {
        let code = pending.wait_code().await?;
        let mut form = vec![
            ("client_id", self.cfg.client_id.as_str()),
            ("code", &code),
            ("code_verifier", &pending.verifier),
            ("redirect_uri", &pending.redirect_uri),
            ("grant_type", "authorization_code"),
        ];
        if let Some(s) = &self.cfg.client_secret {
            form.push(("client_secret", s));
        }
        let res = self.http.post(&self.ep.token).form(&form).send().await?;
        let t: TokenResponse = check(res).await?.json().await?;
        let mut s = OAuthSession {
            access_token: t.access_token,
            refresh_token: t
                .refresh_token
                .ok_or_else(|| Error::Other("Google no ha devuelto un refresh token".into()))?,
            expires_at: now + t.expires_in,
            email: String::new(),
        };
        s.email = self.email(&s.access_token).await.unwrap_or_default();
        Ok(s)
    }

    async fn email(&self, token: &str) -> Result<String> {
        let res = self
            .http
            .get(format!("{}/about", self.ep.api))
            .query(&[("fields", "user(emailAddress)")])
            .bearer_auth(token)
            .send()
            .await?;
        let v: serde_json::Value = check(res).await?.json().await?;
        Ok(v["user"]["emailAddress"]
            .as_str()
            .unwrap_or_default()
            .to_owned())
    }

    pub async fn refresh(&self, s: &OAuthSession, now: u64) -> Result<OAuthSession> {
        let mut form = vec![
            ("client_id", self.cfg.client_id.as_str()),
            ("refresh_token", &s.refresh_token),
            ("grant_type", "refresh_token"),
        ];
        if let Some(secret) = &self.cfg.client_secret {
            form.push(("client_secret", secret));
        }
        let res = self.http.post(&self.ep.token).form(&form).send().await?;
        let t: TokenResponse = check(res).await?.json().await?;
        Ok(OAuthSession {
            access_token: t.access_token,
            refresh_token: t.refresh_token.unwrap_or_else(|| s.refresh_token.clone()),
            expires_at: now + t.expires_in,
            email: s.email.clone(),
        })
    }

    /// Retira el permiso del launcher en la cuenta de Google. Los errores se ignoran.
    pub async fn revoke(&self, s: &OAuthSession) {
        let _ = self
            .http
            .post(&self.ep.revoke)
            .form(&[("token", &s.refresh_token)])
            .send()
            .await;
    }

    /// Id de la carpeta del launcher con ese nombre, si existe.
    async fn find_folder(&self, token: &str, name: &str) -> Result<Option<String>> {
        let q = format!("name = '{name}' and mimeType = '{FOLDER_MIME}' and trashed = false");
        let res = self
            .http
            .get(format!("{}/files", self.ep.api))
            .query(&[
                ("q", q.as_str()),
                ("fields", "files(id)"),
                ("spaces", "drive"),
            ])
            .bearer_auth(token)
            .send()
            .await?;
        let list: FileList = check(res).await?.json().await?;
        Ok(list.files.into_iter().next().map(|f| f.id))
    }

    /// Carpeta de las copias; se crea la primera vez.
    async fn folder(&self, token: &str) -> Result<String> {
        if let Some(id) = self.find_folder(token, FOLDER_NAME).await? {
            return Ok(id);
        }
        // La carpeta de antes del cambio de nombre se renombra y se sigue usando.
        if let Some(id) = self.find_folder(token, OLD_FOLDER_NAME).await? {
            let res = self
                .http
                .patch(format!("{}/files/{id}", self.ep.api))
                .query(&[("fields", "id")])
                .bearer_auth(token)
                .json(&json!({ "name": FOLDER_NAME }))
                .send()
                .await?;
            // Si no se puede renombrar, las copias siguen yendo a la carpeta vieja.
            let _ = check(res).await;
            return Ok(id);
        }
        let res = self
            .http
            .post(format!("{}/files", self.ep.api))
            .query(&[("fields", "id")])
            .bearer_auth(token)
            .json(&json!({ "name": FOLDER_NAME, "mimeType": FOLDER_MIME }))
            .send()
            .await?;
        let f: DriveFile = check(res).await?.json().await?;
        Ok(f.id)
    }

    /// Todas las copias del launcher, de la más nueva a la más antigua.
    pub async fn list(&self, token: &str) -> Result<Vec<RemoteBackup>> {
        let q = format!(
            "appProperties has {{ key='{TAG_KEY}' and value='{TAG_VALUE}' }} and trashed = false"
        );
        let fields = format!("nextPageToken,files({FIELDS})");
        let mut out = vec![];
        let mut page: Option<String> = None;
        loop {
            let mut query = vec![
                ("q", q.clone()),
                ("fields", fields.clone()),
                ("orderBy", "createdTime desc".into()),
                ("pageSize", "200".into()),
                ("spaces", "drive".into()),
            ];
            if let Some(p) = page.take() {
                query.push(("pageToken", p));
            }
            let res = self
                .http
                .get(format!("{}/files", self.ep.api))
                .query(&query)
                .bearer_auth(token)
                .send()
                .await?;
            let list: FileList = check(res).await?.json().await?;
            out.extend(list.files.into_iter().filter_map(DriveFile::into_backup));
            match list.next {
                Some(n) => page = Some(n),
                None => break,
            }
        }
        out.sort_by_key(|b| std::cmp::Reverse(b.meta.created_at));
        Ok(out)
    }

    /// Sube el zip en trozos con la subida reanudable de Drive.
    pub async fn upload(
        &self,
        token: &str,
        path: &Path,
        name: &str,
        meta: &BackupMeta,
        progress: Progress<'_>,
    ) -> Result<RemoteBackup> {
        let folder = self.folder(token).await?;
        let total = tokio::fs::metadata(path).await?.len();
        let res = self
            .http
            .post(format!("{}/files", self.ep.upload))
            .query(&[("uploadType", "resumable"), ("fields", FIELDS)])
            .bearer_auth(token)
            .header("X-Upload-Content-Type", "application/zip")
            .header("X-Upload-Content-Length", total.to_string())
            .json(&json!({
                "name": name,
                "parents": [folder],
                "mimeType": "application/zip",
                "description": serde_json::to_string(meta)?,
                "appProperties": { TAG_KEY: TAG_VALUE, "instance": short(&meta.instance_key) },
            }))
            .send()
            .await?;
        let session = check(res)
            .await?
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| Error::Other("Google Drive no ha aceptado la subida".into()))?;

        let mut file = tokio::fs::File::open(path).await?;
        let mut offset = 0u64;
        let mut failures = 0;
        progress(0, total);
        loop {
            let len = CHUNK.min(total - offset);
            let mut buf = vec![0u8; len as usize];
            file.seek(std::io::SeekFrom::Start(offset)).await?;
            file.read_exact(&mut buf).await?;
            let range = if len == 0 {
                format!("bytes */{total}")
            } else {
                format!("bytes {offset}-{}/{total}", offset + len - 1)
            };
            let sent = self
                .http
                .put(&session)
                .header(reqwest::header::CONTENT_RANGE, range)
                .body(buf)
                .send()
                .await;
            let res = match sent {
                Ok(r) if r.status().as_u16() == 308 => {
                    offset = next_offset(&r);
                    failures = 0;
                    progress(offset, total);
                    continue;
                }
                Ok(r) if r.status().is_success() => r,
                Ok(r) if r.status().is_client_error() => return Err(check(r).await.unwrap_err()),
                // Error de red o 5xx: se pregunta cuánto ha llegado y se sigue desde ahí.
                other => {
                    failures += 1;
                    if failures > 4 {
                        return match other {
                            Ok(r) => Err(check(r).await.err().unwrap_or_else(|| {
                                Error::Other("Google Drive no responde".into())
                            })),
                            Err(e) => Err(e.into()),
                        };
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(1 << failures)).await;
                    let status = self
                        .http
                        .put(&session)
                        .header(reqwest::header::CONTENT_RANGE, format!("bytes */{total}"))
                        .body(Vec::new())
                        .send()
                        .await;
                    match status {
                        Ok(r) if r.status().as_u16() == 308 => offset = next_offset(&r),
                        Ok(r) if r.status().is_success() => {
                            let f: DriveFile = r.json().await?;
                            progress(total, total);
                            return finished(f);
                        }
                        _ => {}
                    }
                    continue;
                }
            };
            let f: DriveFile = res.json().await?;
            progress(total, total);
            return finished(f);
        }
    }

    /// Descarga una copia a `dest`.
    pub async fn download(
        &self,
        token: &str,
        id: &str,
        dest: &Path,
        progress: Progress<'_>,
    ) -> Result<()> {
        let res = self
            .http
            .get(format!("{}/files/{id}", self.ep.api))
            .query(&[("alt", "media")])
            .bearer_auth(token)
            .send()
            .await?;
        let mut res = check(res).await?;
        let total = res.content_length().unwrap_or(0);
        let mut out = tokio::io::BufWriter::new(tokio::fs::File::create(dest).await?);
        let mut done = 0;
        progress(0, total);
        while let Some(chunk) = res.chunk().await? {
            out.write_all(&chunk).await?;
            done += chunk.len() as u64;
            progress(done, total.max(done));
        }
        out.flush().await?;
        Ok(())
    }

    /// Borra la copia para siempre (no pasa por la papelera).
    pub async fn delete(&self, token: &str, id: &str) -> Result<()> {
        let res = self
            .http
            .delete(format!("{}/files/{id}", self.ep.api))
            .bearer_auth(token)
            .send()
            .await?;
        if res.status().as_u16() == 404 {
            return Ok(());
        }
        check(res).await?;
        Ok(())
    }
}

fn finished(f: DriveFile) -> Result<RemoteBackup> {
    f.into_backup()
        .ok_or_else(|| Error::Other("Google Drive devolvió una respuesta inesperada".into()))
}

/// Siguiente byte que espera Drive según la cabecera `Range: bytes=0-N`.
fn next_offset(r: &reqwest::Response) -> u64 {
    r.headers()
        .get(reqwest::header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('-').next())
        .and_then(|n| n.parse::<u64>().ok())
        .map(|n| n + 1)
        .unwrap_or(0)
}

/// Las appProperties admiten 124 bytes entre clave y valor.
fn short(s: &str) -> &str {
    let mut end = s.len().min(100);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

async fn check(res: reqwest::Response) -> Result<reqwest::Response> {
    let status = res.status();
    if status.is_success() {
        return Ok(res);
    }
    let body: serde_json::Value = res.json().await.unwrap_or_default();
    // Errores de OAuth: {"error": "invalid_grant", ...}
    if let Some(code) = body["error"].as_str() {
        return Err(Error::Other(match code {
            "invalid_grant" => SESSION_EXPIRED.into(),
            "invalid_client" | "unauthorized_client" => {
                "el cliente de Google del launcher no es válido (revisa el client ID y el secreto)"
                    .into()
            }
            _ => format!("Google respondió: {code}"),
        }));
    }
    // Errores de Drive: {"error": {"code": 403, "message": ..., "errors": [{"reason": ...}]}}
    let reason = body["error"]["errors"][0]["reason"]
        .as_str()
        .unwrap_or_default();
    let msg = body["error"]["message"].as_str().unwrap_or_default();
    Err(Error::Other(match reason {
        "storageQuotaExceeded" => "tu Google Drive está lleno".into(),
        "notFound" => "esa copia ya no está en Google Drive".into(),
        "rateLimitExceeded" | "userRateLimitExceeded" => {
            "Google Drive pide esperar un poco, inténtalo en un momento".into()
        }
        _ if status.as_u16() == 401 => SESSION_EXPIRED.into(),
        _ if msg.is_empty() => format!("Google Drive respondió con un error {}", status.as_u16()),
        _ => format!("Google Drive respondió: {msg}"),
    }))
}
