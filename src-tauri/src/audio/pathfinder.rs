//! The search and feed service behind Spotify's own apps. A query is sent as the hash of a text
//! Spotify already knows, so a hash it has forgotten is answered with an error.

use super::LocalAudioEngine;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

const URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";

/// This service answers 403 to every program name it does not know, but accepts a request without
/// one. So the client that calls itself Spox cannot be used here.
static NAMELESS: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_default()
});

pub(super) struct Query {
    pub operation: &'static str,
    /// Newest first. The next one is tried when Spotify does not know a hash any more.
    pub hashes: &'static [&'static str],
}

/// Tells an answer without data from an empty one.
fn read_answer(answer: Value) -> Result<Value, String> {
    if answer.get("data").is_some_and(|data| !data.is_null()) {
        return Ok(answer);
    }
    let reason = answer
        .pointer("/errors/0/message")
        .and_then(Value::as_str)
        .unwrap_or("boş yanıt");
    Err(reason.to_string())
}

impl LocalAudioEngine {
    pub(super) async fn pathfinder(&self, query: &Query, variables: Value) -> Result<Value, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let token = session.login5().auth_token().await.map_err(|e| e.to_string())?;
        let client_token = session.spclient().client_token().await.map_err(|e| e.to_string())?;

        let mut failure = String::new();
        for hash in query.hashes {
            let response = NAMELESS
                .post(URL)
                .bearer_auth(&token.access_token)
                .header("client-token", &client_token)
                .header("Accept", "application/json")
                .json(&json!({
                    "operationName": query.operation,
                    "variables": variables,
                    "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } },
                }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = response.status();
            let answer = response.json::<Value>().await.unwrap_or(Value::Null);
            match read_answer(answer) {
                Ok(answer) if status.is_success() => return Ok(answer),
                Ok(_) => failure = status.to_string(),
                Err(reason) => failure = format!("{status}, {reason}"),
            }
        }
        Err(format!("{}: {failure}", query.operation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_without_data_is_a_failure() {
        let unknown = json!({ "errors": [{ "message": "PersistedQueryNotFound" }] });
        assert_eq!(read_answer(unknown).unwrap_err(), "PersistedQueryNotFound");
        assert!(read_answer(json!({ "data": null })).is_err());
        assert!(read_answer(Value::Null).is_err());
        assert!(read_answer(json!({ "data": { "x": [] } })).is_ok());
    }
}
