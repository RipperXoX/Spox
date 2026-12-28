//! Spotify OAuth 2.0 (PKCE) & OS Keyring token management.
//! Uses Spotify's built-in desktop PKCE client ID by default for 1-click login,
//! while still supporting an optional user-supplied custom Developer Client ID.

use crate::i18n::tr;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock};
use url::Url;

pub const DEFAULT_SPOTIFY_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
pub const OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:8898/login";
const OAUTH_BIND_ADDR: &str = "127.0.0.1:8898";
const SPOTIFY_AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const KEYRING_SERVICE: &str = "dev.ripperxox.spox";
const KEYRING_USER: &str = "spotify_oauth_tokens";
const KEYRING_WEBSDK_USER: &str = "spotify_websdk_tokens";

const WEBSDK_SCOPES: &str =
    "streaming user-read-email user-read-private user-read-playback-state user-modify-playback-state";

const SPOTIFY_SCOPES: &str = concat!(
    "user-read-private ",
    "user-read-email ",
    "user-library-read ",
    "user-library-modify ",
    "playlist-read-private ",
    "playlist-read-collaborative ",
    "playlist-modify-public ",
    "playlist-modify-private ",
    "ugc-image-upload ",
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
    pub websdk_client_id: Option<String>,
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
    sdk_tokens: RwLock<Option<StoredTokens>>,
    refresh_lock: Mutex<()>,
    session_epoch: AtomicU64,
}

impl AuthManager {
    pub fn new(http: Client) -> Self {
        // Main Spox login MUST use Spotify's built-in desktop Client ID so SpClient & librespot
        // stay 100% online and rate-limit-free.
        let initial = match load_tokens_from_keyring_user(KEYRING_USER).ok().flatten() {
            Some(t) if t.client_id != DEFAULT_SPOTIFY_CLIENT_ID => {
                let _ = delete_tokens_from_keyring_user(KEYRING_USER);
                None
            }
            other => other,
        };
        let initial_sdk = load_tokens_from_keyring_user(KEYRING_WEBSDK_USER)
            .ok()
            .flatten();
        Self {
            http,
            tokens: RwLock::new(initial),
            sdk_tokens: RwLock::new(initial_sdk),
            refresh_lock: Mutex::new(()),
            session_epoch: AtomicU64::new(1),
        }
    }

    pub fn resolve_client_id(_custom: Option<&str>) -> String {
        DEFAULT_SPOTIFY_CLIENT_ID.to_string()
    }

    pub async fn status(&self, _configured_custom_id: Option<String>) -> AuthStatus {
        let guard = self.tokens.read().await;
        let sdk_guard = self.sdk_tokens.read().await;
        let now = Utc::now().timestamp();
        let authenticated = guard
            .as_ref()
            .is_some_and(|t| t.refresh_token.is_some() || t.expires_at - now > 90);
        let websdk_client_id = sdk_guard
            .as_ref()
            .filter(|t| t.refresh_token.is_some() || t.expires_at - now > 90)
            .map(|t| t.client_id.clone());

        AuthStatus {
            authenticated,
            using_custom_client_id: false,
            custom_client_id: None,
            websdk_client_id,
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

        self.session_epoch.fetch_add(1, Ordering::AcqRel);
        let to_save = tokens.clone();
        tokio::task::spawn_blocking(move || save_tokens_to_keyring(&to_save))
            .await
            .map_err(|e| AuthError::Keyring(e.to_string()))??;
        *self.tokens.write().await = Some(tokens.clone());

        Ok(tokens)
    }

    pub async fn get_valid_access_token(&self) -> Result<String, AuthError> {
        // Fast path: valid non-expiring token in memory.
        {
            let guard = self.tokens.read().await;
            let Some(tokens) = guard.as_ref() else {
                return Err(AuthError::NotAuthenticated);
            };
            if tokens.expires_at - Utc::now().timestamp() > 90 {
                return Ok(tokens.access_token.clone());
            }
        }

        // Slow path: serialize refreshes to prevent PKCE refresh-token rotation races.
        let _refresh_guard = self.refresh_lock.lock().await;
        let epoch_before = self.session_epoch.load(Ordering::Acquire);

        let tokens = {
            let guard = self.tokens.read().await;
            let Some(tokens) = guard.as_ref() else {
                return Err(AuthError::NotAuthenticated);
            };
            if tokens.expires_at - Utc::now().timestamp() > 90 {
                return Ok(tokens.access_token.clone());
            }
            tokens.clone()
        };

        let Some(refresh_token) = tokens.refresh_token.clone() else {
            return Err(AuthError::NotAuthenticated);
        };

        let refreshed = match self.refresh_tokens(&tokens.client_id, &refresh_token).await {
            Ok(t) => t,
            Err(AuthError::NotAuthenticated) => {
                // Permanently revoked refresh token (invalid_grant): clear dead session cleanly.
                if self.session_epoch.load(Ordering::Acquire) == epoch_before {
                    *self.tokens.write().await = None;
                    let _ = tokio::task::spawn_blocking(delete_tokens_from_keyring).await;
                }
                return Err(AuthError::NotAuthenticated);
            }
            Err(e) => return Err(e),
        };

        // Never resurrect a session that was logged out or replaced while refresh was in flight.
        if self.session_epoch.load(Ordering::Acquire) != epoch_before {
            return Err(AuthError::NotAuthenticated);
        }

        let to_save = refreshed.clone();
        tokio::task::spawn_blocking(move || save_tokens_to_keyring(&to_save))
            .await
            .map_err(|e| AuthError::Keyring(e.to_string()))??;
        *self.tokens.write().await = Some(refreshed.clone());

        Ok(refreshed.access_token)
    }

    pub async fn logout(&self) -> Result<(), AuthError> {
        self.session_epoch.fetch_add(1, Ordering::AcqRel);
        *self.tokens.write().await = None;
        *self.sdk_tokens.write().await = None;
        let _ = tokio::task::spawn_blocking(|| {
            let _ = delete_tokens_from_keyring_user(KEYRING_USER);
            let _ = delete_tokens_from_keyring_user(KEYRING_WEBSDK_USER);
        })
        .await;
        Ok(())
    }

    /// Dedicated secondary PKCE login for Official Spotify Web Playback SDK using a user's
    /// personal Spotify Developer Client ID (never touches main SpClient/librespot tokens).
    pub async fn start_websdk_pkce_login(&self, custom_client_id: &str) -> Result<StoredTokens, AuthError> {
        let client_id = custom_client_id.trim().to_string();
        if client_id.is_empty() {
            return Err(AuthError::InvalidResponse("Client ID boş olamaz".to_string()));
        }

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
            .append_pair("scope", WEBSDK_SCOPES);

        open::that(auth_url.as_str()).map_err(|e| AuthError::BrowserOpenFailed(e.to_string()))?;

        let code = wait_for_oauth_callback(listener, &expected_state).await?;
        let tokens = self.exchange_code(&client_id, &code, &verifier).await?;

        let to_save = tokens.clone();
        tokio::task::spawn_blocking(move || {
            save_tokens_to_keyring_user(KEYRING_WEBSDK_USER, &to_save)
        })
        .await
        .map_err(|e| AuthError::Keyring(e.to_string()))??;
        *self.sdk_tokens.write().await = Some(tokens.clone());

        Ok(tokens)
    }

    pub async fn clear_websdk_tokens(&self) -> Result<(), AuthError> {
        self.session_epoch.fetch_add(1, Ordering::AcqRel);
        *self.sdk_tokens.write().await = None;
        let _ = tokio::task::spawn_blocking(|| {
            let _ = delete_tokens_from_keyring_user(KEYRING_WEBSDK_USER);
        })
        .await;
        Ok(())
    }

    /// Returns a valid access token ONLY if the user configured a personal Developer Web SDK Client ID.
    /// Never falls back to the shared desktop Client ID (safe for zero-429 Web API calls).
    pub async fn get_personal_websdk_access_token(&self) -> Option<String> {
        let maybe_sdk = { self.sdk_tokens.read().await.clone() };
        let tokens = maybe_sdk?;
        if tokens.expires_at - Utc::now().timestamp() > 90 {
            return Some(tokens.access_token);
        }
        let _refresh_guard = self.refresh_lock.lock().await;
        let epoch_before = self.session_epoch.load(Ordering::Acquire);
        let current = { self.sdk_tokens.read().await.clone() };
        let tokens = current?;
        if tokens.expires_at - Utc::now().timestamp() > 90 {
            return Some(tokens.access_token);
        }
        let refresh_token = tokens.refresh_token.clone()?;
        let refreshed = match self.refresh_tokens(&tokens.client_id, &refresh_token).await {
            Ok(t) => t,
            Err(AuthError::NotAuthenticated) => {
                if self.session_epoch.load(Ordering::Acquire) == epoch_before {
                    *self.sdk_tokens.write().await = None;
                    let _ = tokio::task::spawn_blocking(|| {
                        let _ = delete_tokens_from_keyring_user(KEYRING_WEBSDK_USER);
                    })
                    .await;
                }
                return None;
            }
            Err(_) => return None,
        };
        if self.session_epoch.load(Ordering::Acquire) != epoch_before {
            return None;
        }
        let to_save = refreshed.clone();
        let _ = tokio::task::spawn_blocking(move || {
            save_tokens_to_keyring_user(KEYRING_WEBSDK_USER, &to_save)
        })
        .await;
        *self.sdk_tokens.write().await = Some(refreshed.clone());
        Some(refreshed.access_token)
    }

    pub async fn get_valid_websdk_access_token(&self) -> Result<String, AuthError> {
        if let Some(tok) = self.get_personal_websdk_access_token().await {
            return Ok(tok);
        }
        self.get_valid_access_token().await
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
            if (status == reqwest::StatusCode::BAD_REQUEST
                || status == reqwest::StatusCode::UNAUTHORIZED)
                && body.contains("invalid_grant")
            {
                return Err(AuthError::NotAuthenticated);
            }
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
            if (status == reqwest::StatusCode::BAD_REQUEST
                || status == reqwest::StatusCode::UNAUTHORIZED)
                && body.contains("invalid_grant")
            {
                return Err(AuthError::NotAuthenticated);
            }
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

pub(crate) fn generate_random_url_safe(byte_len: usize) -> String {
    let mut bytes = vec![0u8; byte_len];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn compute_s256_challenge(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    URL_SAFE_NO_PAD.encode(digest)
}

/// What the page in the browser says after signing in.
const PAGE_TEXTS: [&str; 6] = [
    "Giriş iptal edildi",
    "Bu sekmeyi kapatabilirsin.",
    "Güvenlik doğrulaması başarısız.",
    "Spox'a bağlandın",
    "Bu sekme kapanacaktır, Spox penceresine dönebilirsin.",
    "Eksik yetkilendirme kodu.",
];

pub(crate) async fn wait_for_oauth_callback(
    listener: TcpListener,
    expected_state: &str,
) -> Result<String, AuthError> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    let base_url =
        Url::parse("http://127.0.0.1:8898").map_err(|e| AuthError::InvalidResponse(e.to_string()))?;

    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(AuthError::Timeout);
        }

        let accept_result = tokio::time::timeout(deadline - now, listener.accept())
            .await
            .map_err(|_| AuthError::Timeout)?;

        let (mut stream, _) = accept_result.map_err(|e| AuthError::BindFailed(e.to_string()))?;

        // Read full HTTP request headers with a short per-connection timeout so speculative
        // browser preconnects cannot hang the login listener.
        let mut request_bytes = Vec::with_capacity(2048);
        let mut chunk = [0u8; 2048];
        let read_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while request_bytes.len() < 16_384 {
            let remaining = read_deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(remaining, stream.read(&mut chunk)).await {
                Ok(Ok(0)) | Err(_) => break,
                Ok(Ok(n)) => {
                    request_bytes.extend_from_slice(&chunk[..n]);
                    if request_bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Ok(Err(_)) => break,
            }
        }

        if request_bytes.is_empty() {
            continue;
        }

        let request = String::from_utf8_lossy(&request_bytes);
        let request_line = request.lines().next().unwrap_or_default();
        let path = request_line.split_whitespace().nth(1).unwrap_or("/");
        let Ok(full_url) = base_url.join(path) else {
            continue;
        };

        // Ignore browser requests for /favicon.ico or unrelated paths and keep listening.
        if full_url.path() != "/login" {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            let _ = stream.shutdown().await;
            continue;
        }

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

        let html_body = PAGE_TEXTS.iter().fold(html_body.to_string(), |page, text| page.replace(text, tr(text)));
        let response = format!(
            "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html_body}",
            html_body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;

        return result;
    }
}

fn keyring_entry_for(user: &str) -> Result<keyring::Entry, AuthError> {
    keyring::Entry::new(KEYRING_SERVICE, user).map_err(|e| AuthError::Keyring(e.to_string()))
}

fn save_tokens_to_keyring(tokens: &StoredTokens) -> Result<(), AuthError> {
    save_tokens_to_keyring_user(KEYRING_USER, tokens)
}

fn save_tokens_to_keyring_user(user: &str, tokens: &StoredTokens) -> Result<(), AuthError> {
    let serialized =
        serde_json::to_string(tokens).map_err(|e| AuthError::InvalidResponse(e.to_string()))?;
    keyring_entry_for(user)?
        .set_password(&serialized)
        .map_err(|e| AuthError::Keyring(e.to_string()))
}

fn load_tokens_from_keyring_user(user: &str) -> Result<Option<StoredTokens>, AuthError> {
    let entry = keyring_entry_for(user)?;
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
    delete_tokens_from_keyring_user(KEYRING_USER)
}

fn delete_tokens_from_keyring_user(user: &str) -> Result<(), AuthError> {
    let entry = keyring_entry_for(user)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AuthError::Keyring(e.to_string())),
    }
}
