//! Inicio de sesión con cuenta Microsoft.
//!
//! Cadena de tokens:
//! 1. Microsoft (device code flow, OAuth2)  -> access + refresh token
//! 2. Xbox Live (`user.auth.xboxlive.com`)  -> token XBL + user hash
//! 3. XSTS (`xsts.auth.xboxlive.com`)       -> token XSTS
//! 4. Minecraft (`login_with_xbox`)         -> token de Minecraft
//! 5. Perfil (`/minecraft/profile`)         -> UUID y nombre
//!
//! El device code flow es el más cómodo en escritorio: el usuario abre
//! microsoft.com/link, pone un código corto y nosotros esperamos.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::{Account, AccountKind, AuthError};
use crate::Result;

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SCOPE: &str = "XboxLive.signin offline_access";

/// Respuesta del paso 1: lo que hay que enseñar al usuario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct MsToken {
    access_token: String,
    refresh_token: String,
}

#[derive(Debug, Deserialize)]
struct MsTokenError {
    error: String,
    #[serde(default)]
    error_description: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxResponse {
    token: String,
    display_claims: XboxClaims,
}

#[derive(Debug, Deserialize)]
struct XboxClaims {
    xui: Vec<XboxUser>,
}

#[derive(Debug, Deserialize)]
struct XboxUser {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct XstsError {
    #[serde(rename = "XErr")]
    xerr: u64,
}

#[derive(Debug, Deserialize)]
struct McLogin {
    access_token: String,
    expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct McProfile {
    id: String,
    name: String,
}

#[derive(Debug, Clone)]
pub struct MicrosoftAuth {
    http: Client,
    client_id: String,
}

impl MicrosoftAuth {
    /// `client_id` es el "Application (client) ID" de tu app en Azure.
    pub fn new(http: Client, client_id: impl Into<String>) -> Result<Self> {
        let client_id = client_id.into();
        if client_id.trim().is_empty() {
            return Err(AuthError::MissingClientId.into());
        }
        Ok(Self { http, client_id })
    }

    /// Paso 1: pide un código para que el usuario lo introduzca en microsoft.com/link.
    pub async fn start_device_login(&self) -> Result<DeviceCode> {
        let res = self
            .http
            .post(DEVICE_CODE_URL)
            .form(&[("client_id", self.client_id.as_str()), ("scope", SCOPE)])
            .send()
            .await?;
        if !res.status().is_success() {
            let err: MsTokenError = res.json().await?;
            return Err(
                AuthError::Other(format!("{}: {}", err.error, err.error_description)).into(),
            );
        }
        Ok(res.json().await?)
    }

    /// Espera a que el usuario termine en el navegador y completa toda la cadena.
    pub async fn finish_device_login(&self, code: &DeviceCode) -> Result<Account> {
        let ms = self.poll_device_code(code).await?;
        self.login_with_ms_token(ms).await
    }

    /// Renueva una cuenta Microsoft usando su refresh token, sin abrir el navegador.
    pub async fn refresh(&self, account: &Account) -> Result<Account> {
        let AccountKind::Microsoft { refresh_token, .. } = &account.kind else {
            return Ok(account.clone());
        };
        let res = self
            .http
            .post(TOKEN_URL)
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token.as_str()),
                ("scope", SCOPE),
            ])
            .send()
            .await?;
        if !res.status().is_success() {
            let err: MsTokenError = res.json().await?;
            return Err(
                AuthError::Other(format!("{}: {}", err.error, err.error_description)).into(),
            );
        }
        self.login_with_ms_token(res.json().await?).await
    }

    async fn poll_device_code(&self, code: &DeviceCode) -> Result<MsToken> {
        let mut interval = Duration::from_secs(code.interval.max(1));
        let deadline = SystemTime::now() + Duration::from_secs(code.expires_in);

        loop {
            tokio::time::sleep(interval).await;
            if SystemTime::now() > deadline {
                return Err(AuthError::DeviceCodeExpired.into());
            }

            let res = self
                .http
                .post(TOKEN_URL)
                .form(&[
                    ("client_id", self.client_id.as_str()),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", code.device_code.as_str()),
                ])
                .send()
                .await?;

            if res.status().is_success() {
                return Ok(res.json().await?);
            }

            let err: MsTokenError = res.json().await?;
            match err.error.as_str() {
                "authorization_pending" => continue,
                "slow_down" => interval += Duration::from_secs(5),
                "expired_token" => return Err(AuthError::DeviceCodeExpired.into()),
                "authorization_declined" => return Err(AuthError::Declined.into()),
                _ => {
                    return Err(AuthError::Other(format!(
                        "{}: {}",
                        err.error, err.error_description
                    ))
                    .into());
                }
            }
        }
    }

    async fn login_with_ms_token(&self, ms: MsToken) -> Result<Account> {
        // Paso 2: Xbox Live
        let xbl: XboxResponse = self
            .http
            .post(XBL_URL)
            .json(&json!({
                "Properties": {
                    "AuthMethod": "RPS",
                    "SiteName": "user.auth.xboxlive.com",
                    "RpsTicket": format!("d={}", ms.access_token),
                },
                "RelyingParty": "http://auth.xboxlive.com",
                "TokenType": "JWT",
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let uhs = xbl
            .display_claims
            .xui
            .first()
            .map(|u| u.uhs.clone())
            .ok_or_else(|| AuthError::Other("Xbox Live no devolvió user hash".into()))?;

        // Paso 3: XSTS
        let res = self
            .http
            .post(XSTS_URL)
            .json(&json!({
                "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl.token] },
                "RelyingParty": "rp://api.minecraftservices.com/",
                "TokenType": "JWT",
            }))
            .send()
            .await?;
        if res.status() == StatusCode::UNAUTHORIZED {
            let err: XstsError = res.json().await?;
            return Err(xsts_error(err.xerr).into());
        }
        let xsts: XboxResponse = res.error_for_status()?.json().await?;

        // Paso 4: Minecraft
        let res = self
            .http
            .post(MC_LOGIN_URL)
            .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{}", xsts.token) }))
            .send()
            .await?;
        if res.status() == StatusCode::FORBIDDEN {
            return Err(AuthError::AppNotApproved.into());
        }
        let mc: McLogin = res.error_for_status()?.json().await?;

        // Paso 5: perfil
        let res = self
            .http
            .get(MC_PROFILE_URL)
            .bearer_auth(&mc.access_token)
            .send()
            .await?;
        if res.status() == StatusCode::NOT_FOUND {
            return Err(AuthError::NoMinecraftLicense.into());
        }
        let profile: McProfile = res.error_for_status()?.json().await?;

        let uuid = Uuid::parse_str(&profile.id)
            .map_err(|e| AuthError::Other(format!("UUID de perfil inválido: {e}")))?;

        Ok(Account {
            uuid,
            username: profile.name,
            kind: AccountKind::Microsoft {
                access_token: mc.access_token,
                expires_at: now_secs() + mc.expires_in,
                refresh_token: ms.refresh_token,
            },
        })
    }
}

fn xsts_error(code: u64) -> AuthError {
    match code {
        2148916233 => AuthError::NoXboxAccount,
        2148916235 => AuthError::XboxUnavailableInRegion,
        2148916236 | 2148916237 => {
            AuthError::Other("la cuenta necesita verificación de edad en xbox.com".into())
        }
        2148916238 => AuthError::ChildAccount,
        other => AuthError::Other(format!("XSTS rechazó la cuenta (XErr {other})")),
    }
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xbox_response() {
        let raw = r#"{"IssueInstant":"x","NotAfter":"y","Token":"tok",
            "DisplayClaims":{"xui":[{"uhs":"12345"}]}}"#;
        let r: XboxResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(r.token, "tok");
        assert_eq!(r.display_claims.xui[0].uhs, "12345");
    }

    #[test]
    fn maps_xsts_errors() {
        assert!(matches!(xsts_error(2148916233), AuthError::NoXboxAccount));
        assert!(matches!(xsts_error(2148916238), AuthError::ChildAccount));
    }

    #[test]
    fn empty_client_id_is_rejected() {
        assert!(MicrosoftAuth::new(Client::new(), " ").is_err());
    }
}
