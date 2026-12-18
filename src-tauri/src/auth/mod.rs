//! Spotify OAuth 2.0 (PKCE) & OS Keyring token management.
//! Uses Spotify's built-in desktop PKCE client ID by default for 1-click login,
//! while still supporting an optional user-supplied custom Developer Client ID.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use url::Url;

pub const DEFAULT_SPOTIFY_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
pub const OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:8898/login";
const OAUTH_BIND_ADDR: &str = "127.0.0.1:8898";
const SPOTIFY_AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const KEYRING_SERVICE: &str = "dev.ripperxox.spox";
const KEYRING_USER: &str = "spotify_oauth_tokens";

const SPOTIFY_SCOPES: &str = concat!(
    "user-read-private ",
    "user-read-email ",
    "user-library-read ",
    "user-library-modify ",
    "playlist-read-private ",
    "playlist-read-collaborative ",
    "playlist-modify-public ",
    "playlist-modify-private ",
    "user-read-playback-state ",
    "user-modify-playback-state ",
    "user-read-currently-playing ",
    "user-read-recently-played ",
    "user-top-read ",
    "streaming"
);

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("Oturum açılmadı")]
    NotAuthenticated,
    #[error("Giriş sunucusu başlatılamadı (port 8898 kullanımda olabilir): {0}")]
    BindFailed(String),
    #[error("Tarayıcı açılamadı: {0}")]
    BrowserOpenFailed(String),
    #[error("Giriş zaman aşımına uğradı")]
    Timeout,
    #[error("Güvenlik doğrulaması (state) eşleşmedi")]
    StateMismatch,
    #[error("Spotify giriş reddedildi veya hata döndü: {0}")]
    ProviderError(String),
    #[error("Ağ hatası: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Sistem anahtarlığı hatası: {0}")]
    Keyring(String),
    #[error("Token yanıtı çözümlenemedi: {0}")]
    InvalidResponse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: i64,
    pub client_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub authenticated: bool,
    pub using_custom_client_id: bool,
    pub custom_client_id: Option<String>,
    pub redirect_uri: String,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct SpotifyTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: i64,
}

pub struct AuthManager {
    http: Client,
    tokens: RwLock<Option<StoredTokens>>,
}

impl AuthManager {
    pub fn new(http: Client) -> Self {
        let initial = load_tokens_from_keyring().ok().flatten();
        Self {
            http,
            tokens: RwLock::new(initial),
        }
    }

    pub fn resolve_client_id(custom: Option<&str>) -> String {
        custom
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| option_env!("SPOX_SPOTIFY_CLIENT_ID").map(ToString::to_string))
            .unwrap_or_else(|| DEFAULT_SPOTIFY_CLIENT_ID.to_string())
    }

    pub async fn status(&self, configured_custom_id: Option<String>) -> AuthStatus {
        let guard = self.tokens.read().await;
        let custom = configured_custom_id.filter(|s| !s.trim().is_empty());

        AuthStatus {
            authenticated: guard.is_some(),
            using_custom_client_id: custom.is_some(),
            custom_client_id: custom,
            redirect_uri: OAUTH_REDIRECT_URI.to_string(),
            expires_at: guard.as_ref().map(|t| t.expires_at),
        }
    }

    pub async fn start_pkce_login(&self, custom_client_id: Option<&str>) -> Result<StoredTokens, AuthError> {
        let client_id = Self::resolve_client_id(custom_client_id);

        let verifier = generate_random_url_safe(64);
        let challenge = compute_s256_challenge(&verifier);
        let expected_state = generate_random_url_safe(24);

        let listener = TcpListener::bind(OAUTH_BIND_ADDR)
            .await
            .map_err(|e| AuthError::BindFailed(e.to_string()))?;

        let mut auth_url = Url::parse(SPOTIFY_AUTHORIZE_URL)
            .map_err(|e| AuthError::InvalidResponse(e.to_string()))?;
        auth_url
            .query_pairs_mut()
            .append_pair("client_id", &client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", OAUTH_REDIRECT_URI)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &challenge)
            .append_pair("state", &expected_state)
            .append_pair("scope", SPOTIFY_SCOPES);

        open::that(auth_url.as_str()).map_err(|e| AuthError::BrowserOpenFailed(e.to_string()))?;

        let code = wait_for_oauth_callback(listener, &expected_state).await?;
        let tokens = self.exchange_code(&client_id, &code, &verifier).await?;

        save_tokens_to_keyring(&tokens)?;
        *self.tokens.write().await = Some(tokens.clone());

        Ok(tokens)
    }

    pub async fn get_valid_access_token(&self) -> Result<String, AuthError> {
        let current = { self.tokens.read().await.clone() };
        let Some(tokens) = current else {
            return Err(AuthError::NotAuthenticated);
        };

        let now = Utc::now().timestamp();
        if tokens.expires_at - now > 90 {
            return Ok(tokens.access_token);
        }

        let Some(refresh_token) = tokens.refresh_token.clone() else {
            return Err(AuthError::NotAuthenticated);
        };

        let refreshed = self.refresh_tokens(&tokens.client_id, &refresh_token).await?;
        save_tokens_to_keyring(&refreshed)?;
        *self.tokens.write().await = Some(refreshed.clone());

        Ok(refreshed.access_token)
    }

    pub async fn logout(&self) -> Result<(), AuthError> {
        *self.tokens.write().await = None;
        let _ = delete_tokens_from_keyring();
        Ok(())
    }

    async fn exchange_code(
        &self,
        client_id: &str,
        code: &str,
        verifier: &str,
    ) -> Result<StoredTokens, AuthError> {
        let params = [
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", OAUTH_REDIRECT_URI),
            ("code_verifier", verifier),
        ];

        let resp = self.http.post(SPOTIFY_TOKEN_URL).form(&params).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AuthError::ProviderError(format!("{status}: {body}")));
        }

        let parsed: SpotifyTokenResponse = resp
            .json()
            .await
            .map_err(|e| AuthError::InvalidResponse(e.to_string()))?;

        Ok(StoredTokens {
            access_token: parsed.access_token,
            refresh_token: parsed.refresh_token,
            expires_at: Utc::now().timestamp() + parsed.expires_in,
            client_id: client_id.to_string(),
        })
    }

    async fn refresh_tokens(
        &self,
        client_id: &str,
        refresh_token: &str,
    ) -> Result<StoredTokens, AuthError> {
        let params = [
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ];

        let resp = self.http.post(SPOTIFY_TOKEN_URL).form(&params).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AuthError::ProviderError(format!("{status}: {body}")));
        }

        let parsed: SpotifyTokenResponse = resp
            .json()
            .await
            .map_err(|e| AuthError::InvalidResponse(e.to_string()))?;

        Ok(StoredTokens {
            access_token: parsed.access_token,
            refresh_token: parsed.refresh_token.or_else(|| Some(refresh_token.to_string())),
            expires_at: Utc::now().timestamp() + parsed.expires_in,
            client_id: client_id.to_string(),
        })
    }
}

fn generate_random_url_safe(byte_len: usize) -> String {
    let mut bytes = vec![0u8; byte_len];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn compute_s256_challenge(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    URL_SAFE_NO_PAD.encode(digest)
}

async fn wait_for_oauth_callback(
    listener: TcpListener,
    expected_state: &str,
) -> Result<String, AuthError> {
    let accept_result = tokio::time::timeout(Duration::from_secs(180), listener.accept())
        .await
        .map_err(|_| AuthError::Timeout)?;

    let (mut stream, _) = accept_result.map_err(|e| AuthError::BindFailed(e.to_string()))?;
    let mut buffer = [0u8; 4096];
    let bytes_read = stream
        .read(&mut buffer)
        .await
        .map_err(|e| AuthError::InvalidResponse(e.to_string()))?;

    let request = String::from_utf8_lossy(&buffer[..bytes_read]);
    let request_line = request.lines().next().unwrap_or_default();
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");

    let full_url = Url::parse(&format!("http://127.0.0.1:8898{path}"))
        .map_err(|e| AuthError::InvalidResponse(e.to_string()))?;

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;

    for (key, value) in full_url.query_pairs() {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            _ => {}
        }
    }

    let (status_line, html_body, result) = if let Some(err) = error {
        (
            "HTTP/1.1 400 Bad Request",
            "<!doctype html><html><body style='background:#141518;color:#e57373;font-family:-apple-system,Segoe UI,sans-serif;display:grid;place-items:center;height:100vh;margin:0'><div style='text-align:center'><h2 style='font-weight:500'>Giriş iptal edildi</h2><p style='color:#8e939e;font-size:14px'>Bu sekmeyi kapatabilirsin.</p></div></body></html>",
            Err(AuthError::ProviderError(err)),
        )
    } else if state.as_deref() != Some(expected_state) {
        (
            "HTTP/1.1 400 Bad Request",
            "<!doctype html><html><body style='background:#141518;color:#e57373;font-family:-apple-system,Segoe UI,sans-serif;display:grid;place-items:center;height:100vh;margin:0'><h2>Güvenlik doğrulaması başarısız.</h2></body></html>",
            Err(AuthError::StateMismatch),
        )
    } else if let Some(auth_code) = code {
        (
            "HTTP/1.1 200 OK",
            "<!doctype html><html><head><script>setTimeout(()=>window.close(),1200)</script></head><body style='background:#141518;color:#eceef2;font-family:-apple-system,Segoe UI,sans-serif;display:grid;place-items:center;height:100vh;margin:0'><div style='text-align:center'><h2 style='font-weight:500;margin-bottom:8px'>Spox'a bağlandın</h2><p style='color:#8e939e;font-size:14px'>Bu sekme kapanacaktır, Spox penceresine dönebilirsin.</p></div></body></html>",
            Ok(auth_code),
        )
    } else {
        (
            "HTTP/1.1 400 Bad Request",
            "<!doctype html><html><body style='background:#141518;color:#e57373;font-family:-apple-system,Segoe UI,sans-serif;display:grid;place-items:center;height:100vh;margin:0'><h2>Eksik yetkilendirme kodu.</h2></body></html>",
            Err(AuthError::InvalidResponse("Missing code parameter".to_string())),
        )
    };

    let response = format!(
        "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html_body}",
        html_body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;

    result
}

fn keyring_entry() -> Result<keyring::Entry, AuthError> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| AuthError::Keyring(e.to_string()))
}

fn save_tokens_to_keyring(tokens: &StoredTokens) -> Result<(), AuthError> {
    let serialized =
        serde_json::to_string(tokens).map_err(|e| AuthError::InvalidResponse(e.to_string()))?;
    keyring_entry()?
        .set_password(&serialized)
        .map_err(|e| AuthError::Keyring(e.to_string()))
}

fn load_tokens_from_keyring() -> Result<Option<StoredTokens>, AuthError> {
    let entry = keyring_entry()?;
    match entry.get_password() {
        Ok(raw) => {
            let parsed = serde_json::from_str(&raw)
                .map_err(|e| AuthError::InvalidResponse(e.to_string()))?;
            Ok(Some(parsed))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AuthError::Keyring(e.to_string())),
    }
}

fn delete_tokens_from_keyring() -> Result<(), AuthError> {
    let entry = keyring_entry()?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AuthError::Keyring(e.to_string())),
    }
}
