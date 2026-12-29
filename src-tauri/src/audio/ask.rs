//! Requests to Spotify's services that librespot has no words for.

use super::LocalAudioEngine;
use librespot_core::Session;
use serde_json::Value;

/// Where Spotify's own apps ask for almost everything.
pub(super) const SPCLIENT: &str = "https://spclient.wg.spotify.com";

pub(super) async fn access_token(session: &Session) -> Result<String, String> {
    let token = session.login5().auth_token().await;
    token.map(|token| token.access_token).map_err(|e| format!("SpClient token alınamadı: {e}"))
}

/// The status is 0 when no answer came.
pub(super) struct Refusal {
    pub(super) status: u16,
}

impl LocalAudioEngine {
    pub(super) async fn open_session(&self) -> Result<Session, String> {
        self.session().await.ok_or_else(|| "Yerel oturum aktif değil".to_string())
    }

    /// The devices of the user, which of them plays, and the state of its player.
    pub(super) async fn cluster(&self) -> Result<Value, String> {
        let session = self.open_session().await?;
        let token = access_token(&session).await?;
        let response = self
            .http
            .get(format!("{SPCLIENT}/connect-state/v1/cluster"))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("connect-state cluster {}", response.status()));
        }
        response.json().await.map_err(|e| e.to_string())
    }

    /// `what` names the request in the log, since the address may hold the key of an invitation.
    /// It is sent once: a repeated "join" or "next" would count twice.
    pub(super) async fn ask(
        &self,
        what: &str,
        method: reqwest::Method,
        url: String,
        body: Option<Value>,
    ) -> Result<Value, Refusal> {
        // To a question it only means "there is none".
        let may_be_missing = method == reqwest::Method::GET;
        let failed = |status: u16, reason: String| {
            if !(status == 404 && may_be_missing) {
                log::warn!("{what}: {status} {reason}");
            }
            Refusal { status }
        };
        let session = self.session().await.ok_or_else(|| failed(0, "no session".into()))?;
        let token = session.login5().auth_token().await.map_err(|e| failed(0, e.to_string()))?;
        let mut request = self
            .http
            .request(method, url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .header("X-Spotify-Connection-Id", session.connection_id());
        if let Ok(client_token) = session.spclient().client_token().await {
            request = request.header("client-token", client_token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|e| failed(0, e.without_url().to_string()))?;
        let status = response.status();
        let answer = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(failed(status.as_u16(), answer.chars().take(160).collect()));
        }
        Ok(serde_json::from_str(&answer).unwrap_or(Value::Null))
    }
}
