//! Cuenta del launcher en Supabase para guardar la lista de instancias.
//!
//! Solo se suben metadatos (nombre, grupo, versión, loader, modpack de origen y RAM)
//! para poder reinstalar las instancias en otro PC. No se suben mundos, mods ni
//! tokens de Microsoft: las cuentas de Minecraft siguen siendo locales.
//!
//! El servidor es un proyecto de Supabase con la tabla de `supabase/schema.sql`.
//! La clave publicable (`sb_publishable_...`) no es secreta: va dentro de la app,
//! y las políticas RLS impiden que un usuario lea las filas de otro.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::instance::{Instance, InstanceSettings, PackSource};
use crate::loader::LoaderSpec;
use crate::stats::InstanceStats;
use crate::{Error, Result};

const TABLE: &str = "launcher_instances";
const STATS_TABLE: &str = "launcher_stats";

/// Dirección del proyecto de Supabase y su clave publicable.
#[derive(Debug, Clone)]
pub struct CloudConfig {
    pub url: String,
    pub key: String,
}

impl CloudConfig {
    /// `None` si falta alguno de los dos valores.
    pub fn new(url: Option<String>, key: Option<String>) -> Option<Self> {
        let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        Some(Self {
            url: clean(url)?.trim_end_matches('/').to_owned(),
            key: clean(key)?,
        })
    }
}

/// Sesión iniciada. Se guarda en `cloud.json` para no pedir la contraseña cada vez.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    /// Segundos UNIX en los que caduca `access_token`.
    pub expires_at: u64,
    pub user_id: String,
    pub email: String,
}

impl Session {
    pub fn needs_refresh(&self, now: u64) -> bool {
        self.expires_at <= now + 60
    }
}

/// Lo que se guarda de cada instancia.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudInstance {
    /// Clave estable (el id de la instancia en el PC donde se creó).
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
    pub version: String,
    #[serde(default)]
    pub loader: Option<LoaderSpec>,
    #[serde(default)]
    pub source: Option<PackSource>,
    /// Loader de las importadas de Prism/MultiMC ("Forge", "Fabric"...), solo informativo.
    #[serde(default)]
    pub custom_loader: Option<String>,
    #[serde(default)]
    pub custom_loader_version: Option<String>,
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    #[serde(default)]
    pub extra_jvm_args: Vec<String>,
    #[serde(default)]
    pub favorite: bool,
    /// Segundos UNIX de la última subida.
    #[serde(default)]
    pub updated_at: u64,
}

impl CloudInstance {
    pub fn from_instance(inst: &Instance, now: u64) -> Self {
        Self {
            key: inst.cloud_key().to_owned(),
            name: inst.name.clone(),
            group: inst.group.clone(),
            version: inst.version.clone(),
            loader: inst.loader.clone(),
            source: inst.source.clone(),
            custom_loader: inst.custom.as_ref().and_then(|c| c.loader.clone()),
            custom_loader_version: inst.custom.as_ref().and_then(|c| c.loader_version.clone()),
            min_memory_mb: inst.settings.min_memory_mb,
            max_memory_mb: inst.settings.max_memory_mb,
            extra_jvm_args: inst.settings.extra_jvm_args.clone(),
            favorite: inst.favorite,
            updated_at: now,
        }
    }

    /// Ajustes para la instancia restaurada. La ruta de Java no viaja: es de cada PC.
    pub fn settings(&self) -> InstanceSettings {
        let s = InstanceSettings {
            min_memory_mb: self.min_memory_mb,
            max_memory_mb: self.max_memory_mb,
            java_path: None,
            extra_jvm_args: self.extra_jvm_args.clone(),
        };
        if s.validate().is_ok() {
            s
        } else {
            InstanceSettings::default()
        }
    }
}

/// Resultado de crear una cuenta: con la confirmación por correo activada
/// Supabase no devuelve sesión hasta que se pulsa el enlace.
#[derive(Debug)]
pub enum SignUp {
    Session(Session),
    ConfirmEmail,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
    user: User,
}

#[derive(Debug, Deserialize)]
struct User {
    id: String,
    #[serde(default)]
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Row {
    data: CloudInstance,
}

/// Estadísticas de una instancia en un PC concreto.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudStats {
    pub instance_key: String,
    pub device_id: String,
    pub data: InstanceStats,
}

#[derive(Debug, Clone)]
pub struct Cloud {
    http: reqwest::Client,
    cfg: CloudConfig,
}

impl Cloud {
    pub fn new(http: reqwest::Client, cfg: CloudConfig) -> Self {
        Self { http, cfg }
    }

    fn auth_url(&self, path: &str) -> String {
        format!("{}/auth/v1/{path}", self.cfg.url)
    }

    fn rest_url(&self) -> String {
        format!("{}/rest/v1/{TABLE}", self.cfg.url)
    }

    fn stats_url(&self) -> String {
        format!("{}/rest/v1/{STATS_TABLE}", self.cfg.url)
    }

    fn authed(&self, req: reqwest::RequestBuilder, s: &Session) -> reqwest::RequestBuilder {
        req.header("apikey", &self.cfg.key)
            .bearer_auth(&s.access_token)
    }

    pub async fn sign_up(&self, email: &str, password: &str, now: u64) -> Result<SignUp> {
        let res = self
            .http
            .post(self.auth_url("signup"))
            .header("apikey", &self.cfg.key)
            .json(&json!({ "email": email.trim(), "password": password }))
            .send()
            .await?;
        let body: serde_json::Value = check(res).await?.json().await?;
        if body.get("access_token").is_some() {
            let t: TokenResponse = serde_json::from_value(body)?;
            Ok(SignUp::Session(session(t, now)))
        } else {
            Ok(SignUp::ConfirmEmail)
        }
    }

    pub async fn sign_in(&self, email: &str, password: &str, now: u64) -> Result<Session> {
        self.token(
            "password",
            json!({ "email": email.trim(), "password": password }),
            now,
        )
        .await
    }

    pub async fn refresh(&self, s: &Session, now: u64) -> Result<Session> {
        self.token(
            "refresh_token",
            json!({ "refresh_token": s.refresh_token }),
            now,
        )
        .await
    }

    async fn token(&self, grant: &str, body: serde_json::Value, now: u64) -> Result<Session> {
        let res = self
            .http
            .post(self.auth_url("token"))
            .query(&[("grant_type", grant)])
            .header("apikey", &self.cfg.key)
            .json(&body)
            .send()
            .await?;
        let t: TokenResponse = check(res).await?.json().await?;
        Ok(session(t, now))
    }

    /// Cierra la sesión en el servidor (invalida el refresh token). Los errores se ignoran.
    pub async fn sign_out(&self, s: &Session) {
        let _ = self
            .authed(self.http.post(self.auth_url("logout")), s)
            .send()
            .await;
    }

    /// Envía el correo de recuperación. Supabase responde igual exista o no la cuenta.
    pub async fn recover(&self, email: &str) -> Result<()> {
        let res = self
            .http
            .post(self.auth_url("recover"))
            .header("apikey", &self.cfg.key)
            .json(&json!({ "email": email.trim() }))
            .send()
            .await?;
        check(res).await?;
        Ok(())
    }

    /// Entra con lo que llega en el correo de recuperación: el código de 6 dígitos
    /// o el enlace entero (aunque el navegador no abra la página, la URL lleva la sesión).
    pub async fn verify_recovery(&self, email: &str, code: &str, now: u64) -> Result<Session> {
        let code = code.trim();
        if let Some(refresh_token) = recovery_refresh_token(code) {
            return self
                .token(
                    "refresh_token",
                    json!({ "refresh_token": refresh_token }),
                    now,
                )
                .await;
        }
        let token: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        if token.is_empty() || !token.chars().all(|c| c.is_ascii_digit()) {
            return Err(Error::Other(
                "pega el código del correo o el enlace entero".into(),
            ));
        }
        let res = self
            .http
            .post(self.auth_url("verify"))
            .header("apikey", &self.cfg.key)
            .json(&json!({ "type": "recovery", "email": email.trim(), "token": token }))
            .send()
            .await?;
        let t: TokenResponse = check(res).await?.json().await?;
        Ok(session(t, now))
    }

    /// Cambia la contraseña de la sesión iniciada.
    pub async fn set_password(&self, s: &Session, password: &str) -> Result<()> {
        let res = self
            .authed(self.http.put(self.auth_url("user")), s)
            .json(&json!({ "password": password }))
            .send()
            .await?;
        check(res).await?;
        Ok(())
    }

    pub async fn list(&self, s: &Session) -> Result<Vec<CloudInstance>> {
        let res = self
            .authed(self.http.get(self.rest_url()), s)
            .query(&[("select", "data"), ("order", "updated_at.desc")])
            .send()
            .await?;
        let rows: Vec<Row> = check(res).await?.json().await?;
        Ok(rows.into_iter().map(|r| r.data).collect())
    }

    /// Crea o sustituye las instancias dadas (una fila por clave).
    pub async fn upsert(&self, s: &Session, items: &[CloudInstance]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let rows: Vec<_> = items
            .iter()
            .map(|i| json!({ "user_id": s.user_id, "instance_key": i.key, "data": i }))
            .collect();
        let res = self
            .authed(self.http.post(self.rest_url()), s)
            .query(&[("on_conflict", "user_id,instance_key")])
            .header("Prefer", "resolution=merge-duplicates,return=minimal")
            .json(&rows)
            .send()
            .await?;
        check(res).await?;
        Ok(())
    }

    /// Estadísticas de todos los PCs de la cuenta.
    pub async fn list_stats(&self, s: &Session) -> Result<Vec<CloudStats>> {
        let res = self
            .authed(self.http.get(self.stats_url()), s)
            .query(&[("select", "instance_key,device_id,data")])
            .send()
            .await?;
        Ok(check(res).await?.json().await?)
    }

    /// Sube las cifras de este PC (una fila por instancia y PC).
    pub async fn upsert_stats(&self, s: &Session, items: &[CloudStats]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let rows: Vec<_> = items
            .iter()
            .map(|i| {
                json!({
                    "user_id": s.user_id,
                    "instance_key": i.instance_key,
                    "device_id": i.device_id,
                    "data": i.data,
                })
            })
            .collect();
        let res = self
            .authed(self.http.post(self.stats_url()), s)
            .query(&[("on_conflict", "user_id,instance_key,device_id")])
            .header("Prefer", "resolution=merge-duplicates,return=minimal")
            .json(&rows)
            .send()
            .await?;
        check(res).await?;
        Ok(())
    }

    pub async fn delete(&self, s: &Session, key: &str) -> Result<()> {
        let res = self
            .authed(self.http.delete(self.rest_url()), s)
            .query(&[("instance_key", format!("eq.{key}"))])
            .send()
            .await?;
        check(res).await?;
        Ok(())
    }
}

/// Saca el refresh token de un enlace de recuperación de Supabase
/// (`...#access_token=...&refresh_token=...&type=recovery`).
fn recovery_refresh_token(link: &str) -> Option<String> {
    let (_, fragment) = link.split_once('#')?;
    let fragment = fragment.replace("&amp;", "&");
    let mut refresh = None;
    let mut recovery = false;
    for pair in fragment.split('&') {
        match pair.split_once('=') {
            Some(("refresh_token", v)) if !v.is_empty() => refresh = Some(v.trim().to_owned()),
            Some(("type", "recovery")) => recovery = true,
            _ => {}
        }
    }
    refresh.filter(|_| recovery)
}

fn session(t: TokenResponse, now: u64) -> Session {
    Session {
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        expires_at: now + t.expires_in,
        user_id: t.user.id,
        email: t.user.email.unwrap_or_default(),
    }
}

/// Convierte las respuestas de error de Supabase en mensajes legibles.
async fn check(res: reqwest::Response) -> Result<reqwest::Response> {
    let status = res.status();
    if status.is_success() {
        return Ok(res);
    }
    let body: serde_json::Value = res.json().await.unwrap_or_default();
    let code = body
        .get("error_code")
        .or_else(|| body.get("code"))
        .or_else(|| body.get("error"))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let msg = body
        .get("msg")
        .or_else(|| body.get("message"))
        .or_else(|| body.get("error_description"))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    Err(Error::Other(friendly(status.as_u16(), code, msg)))
}

fn friendly(status: u16, code: &str, msg: &str) -> String {
    match code {
        "invalid_credentials" => "correo o contraseña incorrectos".into(),
        "email_not_confirmed" => "confirma tu correo con el enlace que te hemos enviado".into(),
        "user_already_exists" | "email_exists" => "ya hay una cuenta con ese correo".into(),
        "email_address_not_authorized" => {
            "ahora mismo la nube no puede mandar correos a esa dirección".into()
        }
        "otp_expired" => "el código ha caducado o no es válido, pide otro".into(),
        "same_password" => "la contraseña nueva tiene que ser distinta de la anterior".into(),
        "weak_password" => "la contraseña es demasiado débil (mínimo 6 caracteres)".into(),
        "validation_failed" | "email_address_invalid" => "el correo no es válido".into(),
        "over_email_send_rate_limit" | "over_request_rate_limit" => {
            "demasiados intentos, espera un poco".into()
        }
        "refresh_token_not_found" | "refresh_token_already_used" | "session_not_found" => {
            SESSION_EXPIRED.into()
        }
        _ if status == 401 => SESSION_EXPIRED.into(),
        _ if msg.is_empty() => format!("la nube respondió con un error {status}"),
        _ => format!("la nube respondió: {msg}"),
    }
}

pub const SESSION_EXPIRED: &str = "la sesión de la nube ha caducado, vuelve a entrar";

/// Sesión guardada en disco.
#[derive(Debug, Clone)]
pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub async fn load(&self) -> Option<Session> {
        let bytes = tokio::fs::read(&self.path).await.ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub async fn save(&self, s: &Session) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        crate::download::write_atomic(&self.path, &serde_json::to_vec_pretty(s)?).await
    }

    pub async fn clear(&self) -> Result<()> {
        match tokio::fs::remove_file(&self.path).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::InstanceManager;
    use crate::loader::LoaderKind;

    #[test]
    fn config_needs_both_values() {
        assert!(CloudConfig::new(Some("https://x.supabase.co".into()), None).is_none());
        assert!(CloudConfig::new(Some(" ".into()), Some("k".into())).is_none());
        let c =
            CloudConfig::new(Some("https://x.supabase.co/".into()), Some(" k ".into())).unwrap();
        assert_eq!(c.url, "https://x.supabase.co");
        assert_eq!(c.key, "k");
    }

    #[tokio::test]
    async fn snapshot_of_instance() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = InstanceManager::new(tmp.path());
        let loader = LoaderSpec {
            kind: LoaderKind::Fabric,
            version: "0.16.0".into(),
        };
        let mut inst = mgr
            .create(
                "Pack",
                "1.21.1",
                Some(loader.clone()),
                Some("Modpacks".into()),
            )
            .await
            .unwrap();
        inst.source = Some(PackSource::Modrinth {
            project_id: "abc".into(),
            version_id: "v1".into(),
        });
        inst.settings.java_path = Some("/opt/java".into());

        let c = CloudInstance::from_instance(&inst, 42);
        assert_eq!(c.key, "pack");
        assert_eq!(c.loader, Some(loader));
        assert_eq!(c.updated_at, 42);
        assert_eq!(c.settings().java_path, None);

        // Viaja como JSON y vuelve igual
        let back: CloudInstance =
            serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        let v = serde_json::to_value(&c.source).unwrap();
        assert_eq!(v["platform"], "modrinth");

        // Una instancia restaurada conserva la clave original
        inst.cloud_id = Some("otra".into());
        assert_eq!(CloudInstance::from_instance(&inst, 0).key, "otra");
    }

    #[test]
    fn bad_memory_falls_back_to_defaults() {
        let c: CloudInstance = serde_json::from_value(json!({
            "key": "a", "name": "A", "version": "1.21.1",
            "min_memory_mb": 9000, "max_memory_mb": 1024
        }))
        .unwrap();
        assert_eq!(c.settings(), InstanceSettings::default());
    }

    #[test]
    fn recovery_link() {
        let link = "http://localhost:3000/#access_token=eyJ.x.y&amp;expires_at=1&amp;refresh_token=abc123&amp;sb=&amp;token_type=bearer&amp;type=recovery";
        assert_eq!(recovery_refresh_token(link).as_deref(), Some("abc123"));
        let plain = "http://localhost:3000/#refresh_token=r&type=recovery";
        assert_eq!(recovery_refresh_token(plain).as_deref(), Some("r"));
        assert_eq!(
            recovery_refresh_token("http://x/#refresh_token=r&type=signup"),
            None
        );
        assert_eq!(recovery_refresh_token("123456"), None);
    }

    #[test]
    fn friendly_errors() {
        assert_eq!(
            friendly(400, "invalid_credentials", ""),
            "correo o contraseña incorrectos"
        );
        assert_eq!(friendly(401, "", "JWT expired"), SESSION_EXPIRED);
        assert_eq!(friendly(500, "", ""), "la nube respondió con un error 500");
    }

    #[tokio::test]
    async fn session_store_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SessionStore::new(tmp.path().join("cloud.json"));
        assert!(store.load().await.is_none());
        let s = Session {
            access_token: "a".into(),
            refresh_token: "r".into(),
            expires_at: 100,
            user_id: "u".into(),
            email: "e@x.com".into(),
        };
        store.save(&s).await.unwrap();
        assert_eq!(store.load().await, Some(s.clone()));
        assert!(s.needs_refresh(50));
        assert!(!s.needs_refresh(10));
        store.clear().await.unwrap();
        store.clear().await.unwrap();
        assert!(store.load().await.is_none());
    }

    // ---------- Servidor falso de Supabase ----------

    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[derive(Debug, Clone)]
    struct Req {
        line: String,
        headers: String,
        body: String,
    }

    /// Responde a cada petición con `respond(línea)` y guarda lo recibido.
    async fn mock(respond: fn(&str) -> (u16, &'static str)) -> (String, Arc<Mutex<Vec<Req>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let log = Arc::new(Mutex::new(Vec::new()));
        let log2 = log.clone();
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let (head, body) = loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(i) = text.find("\r\n\r\n") {
                        let head = text[..i].to_owned();
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if buf.len() >= i + 4 + len {
                            break (head, text[i + 4..i + 4 + len].to_owned());
                        }
                    }
                    if n == 0 {
                        break (text, String::new());
                    }
                };
                let (line, headers) = head.split_once("\r\n").unwrap_or((&head, ""));
                let (status, reply) = respond(line);
                log2.lock().unwrap().push(Req {
                    line: line.to_owned(),
                    headers: headers.to_lowercase(),
                    body,
                });
                let res = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                sock.write_all(res.as_bytes()).await.unwrap();
            }
        });
        (url, log)
    }

    const TOKEN: &str = r#"{"access_token":"at","refresh_token":"rt","expires_in":3600,"token_type":"bearer","user":{"id":"u1","email":"a@b.com"}}"#;

    fn supabase(line: &str) -> (u16, &'static str) {
        if line.starts_with("POST /auth/v1/token?grant_type=password") {
            (200, TOKEN)
        } else if line.starts_with("POST /auth/v1/signup") {
            (200, r#"{"id":"u1","email":"a@b.com"}"#)
        } else if line.starts_with("GET /rest/v1/launcher_instances") {
            (
                200,
                r#"[{"data":{"key":"k","name":"Pack","version":"1.21.1","min_memory_mb":512,"max_memory_mb":4096}}]"#,
            )
        } else if line.starts_with("GET /rest/v1/launcher_stats") {
            (
                200,
                r#"[{"instance_key":"k","device_id":"d1","data":{"launches":2,"total_secs":90}}]"#,
            )
        } else if line.starts_with("POST /rest/v1/") {
            (201, "")
        } else if line.starts_with("DELETE /rest/v1/") {
            (204, "")
        } else {
            (
                400,
                r#"{"code":400,"error_code":"invalid_credentials","msg":"Invalid login credentials"}"#,
            )
        }
    }

    #[tokio::test]
    async fn talks_to_supabase() {
        let (url, log) = mock(supabase).await;
        let cloud = Cloud::new(
            reqwest::Client::new(),
            CloudConfig::new(Some(url), Some("pk".into())).unwrap(),
        );

        let s = cloud.sign_in("a@b.com ", "secret", 100).await.unwrap();
        assert_eq!(s.user_id, "u1");
        assert_eq!(s.expires_at, 3700);
        assert!(matches!(
            cloud.sign_up("a@b.com", "secret", 0).await.unwrap(),
            SignUp::ConfirmEmail
        ));

        let items = cloud.list(&s).await.unwrap();
        assert_eq!(items[0].name, "Pack");

        let mut item = items[0].clone();
        item.key = "mi-pack".into();
        cloud.upsert(&s, &[item]).await.unwrap();
        cloud.delete(&s, "mi-pack").await.unwrap();

        let e = cloud.refresh(&s, 0).await.unwrap_err();
        assert_eq!(e.to_string(), "correo o contraseña incorrectos");

        let log = log.lock().unwrap().clone();
        assert!(log.iter().all(|r| r.headers.contains("apikey: pk")));
        assert!(log[0].body.contains(r#""email":"a@b.com""#));
        assert!(log[2].line.contains("select=data"));
        assert!(log[2].headers.contains("authorization: bearer at"));
        let up = &log[3];
        assert!(
            up.line.contains("on_conflict=user_id%2Cinstance_key"),
            "{}",
            up.line
        );
        assert!(up.headers.contains("prefer: resolution=merge-duplicates"));
        let body: serde_json::Value = serde_json::from_str(&up.body).unwrap();
        assert_eq!(body[0]["user_id"], "u1");
        assert_eq!(body[0]["instance_key"], "mi-pack");
        assert_eq!(body[0]["data"]["key"], "mi-pack");
        assert!(
            log[4]
                .line
                .starts_with("DELETE /rest/v1/launcher_instances?instance_key=eq.mi-pack")
        );
    }

    #[tokio::test]
    async fn syncs_stats() {
        let (url, log) = mock(supabase).await;
        let cloud = Cloud::new(
            reqwest::Client::new(),
            CloudConfig::new(Some(url), Some("pk".into())).unwrap(),
        );
        let s = cloud.sign_in("a@b.com", "secret", 0).await.unwrap();
        let rows = cloud.list_stats(&s).await.unwrap();
        assert_eq!(rows[0].device_id, "d1");
        assert_eq!(rows[0].data.total_secs, 90);
        cloud.upsert_stats(&s, &rows).await.unwrap();
        cloud.upsert_stats(&s, &[]).await.unwrap();

        let log = log.lock().unwrap().clone();
        assert_eq!(log.len(), 3);
        assert!(
            log[2]
                .line
                .contains("on_conflict=user_id%2Cinstance_key%2Cdevice_id")
        );
        let body: serde_json::Value = serde_json::from_str(&log[2].body).unwrap();
        assert_eq!(body[0]["user_id"], "u1");
        assert_eq!(body[0]["data"]["launches"], 2);
    }

    fn recovery(line: &str) -> (u16, &'static str) {
        if line.starts_with("POST /auth/v1/recover") {
            (200, "{}")
        } else if line.starts_with("POST /auth/v1/verify")
            || line.starts_with("POST /auth/v1/token?grant_type=refresh_token")
        {
            (200, TOKEN)
        } else if line.starts_with("PUT /auth/v1/user") {
            (200, r#"{"id":"u1"}"#)
        } else {
            (
                403,
                r#"{"code":403,"error_code":"otp_expired","msg":"Token has expired or is invalid"}"#,
            )
        }
    }

    #[tokio::test]
    async fn password_recovery() {
        let (url, log) = mock(recovery).await;
        let cloud = Cloud::new(
            reqwest::Client::new(),
            CloudConfig::new(Some(url), Some("pk".into())).unwrap(),
        );
        cloud.recover("a@b.com").await.unwrap();
        let s = cloud
            .verify_recovery("a@b.com", " 123 456 ", 0)
            .await
            .unwrap();
        assert_eq!(s.user_id, "u1");
        cloud.set_password(&s, "nueva-clave").await.unwrap();
        let link = "http://localhost:3000/#access_token=x&amp;refresh_token=rt9&amp;type=recovery";
        cloud.verify_recovery("", link, 0).await.unwrap();
        assert!(cloud.verify_recovery("a@b.com", "hola", 0).await.is_err());

        let log = log.lock().unwrap().clone();
        assert_eq!(log.len(), 4);
        let verify: serde_json::Value = serde_json::from_str(&log[1].body).unwrap();
        assert_eq!(verify["token"], "123456");
        assert_eq!(verify["type"], "recovery");
        assert!(log[2].headers.contains("authorization: bearer at"));
        assert!(log[2].body.contains("nueva-clave"));
        assert!(log[3].body.contains(r#""refresh_token":"rt9""#));
    }
}
