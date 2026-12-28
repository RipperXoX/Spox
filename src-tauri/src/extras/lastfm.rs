//! Sends what was listened to to the user's Last.fm account. Last.fm wants every program to sign
//! with a key of its own, so the user gets one and enters it. It stays in the system's keychain.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};

use crate::cache::scrobbles::Scrobble;
use crate::commands::AppState;
use crate::spotify::TrackItem;

const API: &str = "https://ws.audioscrobbler.com/2.0/";
const KEYRING_SERVICE: &str = "dev.ripperxox.spox";
const KEYRING_USER: &str = "lastfm";
/// The most Last.fm takes at once.
const AT_ONCE: usize = 50;
const LOOK_EVERY: Duration = Duration::from_secs(12);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);
const APPROVE_WITHIN: Duration = Duration::from_secs(4 * 60);
const ASK_EVERY: Duration = Duration::from_secs(3);

const NOT_APPROVED_YET: i64 = 14;
/// The user has taken the permission back, or the key is gone.
const SIGNED_OUT: [i64; 4] = [4, 9, 10, 26];

#[derive(Clone, Serialize, Deserialize)]
struct Account {
    key: String,
    secret: String,
    session: String,
    name: String,
    /// Plays from before are left alone.
    since: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastfmView {
    /// Whose account it is.
    name: Option<String>,
    waiting: usize,
    error: Option<String>,
}

#[derive(Default)]
pub struct Lastfm {
    account: RwLock<Option<Account>>,
    error: RwLock<Option<String>>,
    /// A new attempt to sign in ends the one before.
    attempt: AtomicU64,
    /// Ends a long wait when the account has changed.
    changed: tokio::sync::Notify,
}

#[derive(Debug, PartialEq)]
enum ApiError {
    /// No internet, or Last.fm is busy: later again.
    Later(String),
    Refused(i64, String),
}

impl ApiError {
    fn text(&self) -> String {
        match self {
            ApiError::Later(_) => "Last.fm'e ulaşılamadı. İnternet bağlantını denetle.".to_string(),
            ApiError::Refused(10 | 26, _) => "Last.fm bu API anahtarını tanımıyor.".to_string(),
            ApiError::Refused(13, _) => "Shared secret yanlış görünüyor. Yeniden kopyala.".to_string(),
            ApiError::Refused(4 | 9, _) => "Last.fm izni geri alınmış. Yeniden bağlan.".to_string(),
            ApiError::Refused(_, message) => format!("Last.fm: {message}"),
        }
    }
}

type Params = BTreeMap<String, String>;

/// Every name and value in alphabetical order, then the secret, hashed.
fn signature(params: &Params, secret: &str) -> String {
    let mut text: String = params.iter().map(|(name, value)| format!("{name}{value}")).collect();
    text.push_str(secret);
    Md5::digest(text.as_bytes()).iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

fn read_answer(body: &str) -> Result<Value, ApiError> {
    let answer: Value = serde_json::from_str(body).map_err(|e| ApiError::Later(e.to_string()))?;
    let Some(code) = answer.get("error").and_then(Value::as_i64) else { return Ok(answer) };
    let message = answer.get("message").and_then(Value::as_str).unwrap_or_default().to_string();
    // A failure of theirs, or too many calls.
    if matches!(code, 8 | 11 | 16 | 29) {
        return Err(ApiError::Later(message));
    }
    Err(ApiError::Refused(code, message))
}

async fn call(http: &reqwest::Client, method: &str, key: &str, secret: &str, mut params: Params) -> Result<Value, ApiError> {
    params.insert("method".to_string(), method.to_string());
    params.insert("api_key".to_string(), key.to_string());
    let signed = signature(&params, secret);
    params.insert("api_sig".to_string(), signed);
    params.insert("format".to_string(), "json".to_string());
    let later = |e: reqwest::Error| ApiError::Later(e.without_url().to_string());
    let answer = http.post(API).form(&params).timeout(Duration::from_secs(20)).send().await.map_err(later)?;
    read_answer(&answer.text().await.map_err(later)?)
}

fn describe(params: &mut Params, track: &TrackItem, place: &str) {
    let mut add = |name: &str, value: String| {
        if !value.is_empty() {
            params.insert(format!("{name}{place}"), value);
        }
    };
    add("track", track.name.clone());
    add("artist", track.artists.first().cloned().unwrap_or_default());
    add("album", track.album_name.clone());
    add("duration", (track.duration_ms / 1000).to_string());
}

impl Account {
    async fn call(&self, http: &reqwest::Client, method: &str, mut params: Params) -> Result<Value, ApiError> {
        params.insert("sk".to_string(), self.session.clone());
        call(http, method, &self.key, &self.secret, params).await
    }

    async fn send(&self, http: &reqwest::Client, plays: &[Scrobble]) -> Result<(), ApiError> {
        let mut params = Params::new();
        for (i, play) in plays.iter().enumerate() {
            let place = format!("[{i}]");
            describe(&mut params, &play.track, &place);
            params.insert(format!("timestamp{place}"), play.played_at.to_string());
        }
        self.call(http, "track.scrobble", params).await.map(|_| ())
    }
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
}

impl Lastfm {
    fn account(&self) -> Option<Account> {
        self.account.read().ok()?.clone()
    }

    fn set_account(&self, account: Option<Account>) {
        if let Ok(mut now) = self.account.write() {
            *now = account;
        }
        self.changed.notify_one();
    }

    fn set_error(&self, error: Option<String>) {
        if let Ok(mut now) = self.error.write() {
            *now = error;
        }
    }

    fn view(&self, state: &AppState) -> LastfmView {
        let account = self.account();
        let waiting = account.as_ref().and_then(|a| state.cache.scrobbles_since(a.since, usize::MAX).ok());
        LastfmView {
            name: account.map(|a| a.name),
            waiting: waiting.map_or(0, |plays| plays.len()),
            error: self.error.read().ok().and_then(|e| e.clone()),
        }
    }
}

/// Sends for as long as Spox is open. What does not go out waits in the history.
pub async fn keep_sending(app: AppHandle) {
    let state = app.state::<AppState>();
    let saved = tokio::task::spawn_blocking(|| entry()?.get_password().map_err(|e| e.to_string())).await;
    if let Ok(Ok(json)) = saved {
        state.lastfm.set_account(serde_json::from_str(&json).ok());
    }
    let mut announced: Option<String> = None;
    let mut wait = LOOK_EVERY;
    loop {
        let _ = tokio::time::timeout(wait, state.lastfm.changed.notified()).await;
        wait = LOOK_EVERY;
        let Some(account) = state.lastfm.account() else { continue };
        match send_news(&state, &account, &mut announced).await {
            Ok(()) => state.lastfm.set_error(None),
            Err(ApiError::Later(e)) => {
                log::warn!("last.fm: {e}");
                wait = Duration::from_secs(60);
            }
            Err(refused) => {
                log::warn!("last.fm: {refused:?}");
                state.lastfm.set_error(Some(refused.text()));
                wait = LONGEST_WAIT;
            }
        }
    }
}

async fn send_news(state: &AppState, account: &Account, announced: &mut Option<String>) -> Result<(), ApiError> {
    let now = state.cache.playing_now();
    let uri = now.as_ref().map(|track| track.uri.clone());
    if uri != *announced {
        if let Some(track) = &now {
            let mut params = Params::new();
            describe(&mut params, track, "");
            account.call(&state.http, "track.updateNowPlaying", params).await?;
        }
        *announced = uri;
    }
    loop {
        let plays = state.cache.scrobbles_since(account.since, AT_ONCE).unwrap_or_default();
        if plays.is_empty() {
            return Ok(());
        }
        match account.send(&state.http, &plays).await {
            // Asking again would not make them better, and those behind them would never go out.
            Err(ApiError::Refused(code, e)) if !SIGNED_OUT.contains(&code) && code != 13 => {
                log::warn!("last.fm refused {} plays: {code} {e}", plays.len());
            }
            result => result?,
        }
        state.cache.scrobbled(&plays).map_err(|e| ApiError::Later(e.to_string()))?;
    }
}

#[tauri::command]
pub fn get_lastfm(state: State<'_, AppState>) -> LastfmView {
    state.lastfm.view(&state)
}

/// Opens Last.fm's page in the browser and waits until the user has allowed it there.
#[tauri::command]
pub async fn connect_lastfm(
    state: State<'_, AppState>,
    key: String,
    secret: String,
) -> Result<LastfmView, String> {
    let (key, secret) = (key.trim().to_string(), secret.trim().to_string());
    let looks_right = |text: &str| text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
    if !looks_right(&key) || !looks_right(&secret) {
        return Err("API key ve shared secret 32 karakterdir. İkisini de Last.fm'den kopyala.".to_string());
    }
    let attempt = state.lastfm.attempt.fetch_add(1, Ordering::SeqCst) + 1;
    let answer = call(&state.http, "auth.getToken", &key, &secret, Params::new()).await.map_err(|e| e.text())?;
    let token = answer["token"].as_str().ok_or("Last.fm'den beklenmeyen bir yanıt geldi.")?.to_string();
    open::that(format!("https://www.last.fm/api/auth/?api_key={key}&token={token}"))
        .map_err(|e| format!("Tarayıcı açılamadı: {e}"))?;

    let started = tokio::time::Instant::now();
    let session = loop {
        tokio::time::sleep(ASK_EVERY).await;
        if state.lastfm.attempt.load(Ordering::SeqCst) != attempt {
            return Err("Bağlanma durduruldu.".to_string());
        }
        let params = Params::from([("token".to_string(), token.clone())]);
        match call(&state.http, "auth.getSession", &key, &secret, params).await {
            Ok(answer) => break answer["session"].clone(),
            Err(ApiError::Refused(NOT_APPROVED_YET, _) | ApiError::Later(_)) if started.elapsed() < APPROVE_WITHIN => {}
            Err(ApiError::Refused(NOT_APPROVED_YET, _)) => {
                return Err("Last.fm sayfasında izin verilmedi. Yeniden dene.".to_string());
            }
            Err(e) => return Err(e.text()),
        }
    };
    let text = |name: &str| session[name].as_str().map(str::to_string);
    let (Some(session), Some(name)) = (text("key"), text("name")) else {
        return Err("Last.fm'den beklenmeyen bir yanıt geldi.".to_string());
    };
    let account = Account { key, secret, session, name, since: chrono::Utc::now().timestamp() };
    let json = serde_json::to_string(&account).map_err(|e| e.to_string())?;
    entry()?.set_password(&json).map_err(|e| format!("Bağlantı kaydedilemedi: {e}"))?;
    state.lastfm.set_account(Some(account));
    state.lastfm.set_error(None);
    Ok(state.lastfm.view(&state))
}

#[tauri::command]
pub fn cancel_lastfm(state: State<'_, AppState>) {
    state.lastfm.attempt.fetch_add(1, Ordering::SeqCst);
}

#[tauri::command]
pub fn disconnect_lastfm(state: State<'_, AppState>) -> Result<LastfmView, String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(e.to_string()),
    }
    state.lastfm.set_account(None);
    state.lastfm.set_error(None);
    Ok(LastfmView::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_in_alphabetical_order() {
        let params = Params::from([
            ("token".to_string(), "xxxxxxx".to_string()),
            ("method".to_string(), "auth.getSession".to_string()),
            ("api_key".to_string(), "xxxxxxxxxx".to_string()),
        ]);
        let text = "api_keyxxxxxxxxxxmethodauth.getSessiontokenxxxxxxxilovecher";
        let expected: String = Md5::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(signature(&params, "ilovecher"), expected);
        assert_eq!(signature(&Params::new(), ""), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn tells_later_from_refused() {
        let error = |code: i64| read_answer(&format!(r#"{{"error":{code},"message":"m"}}"#)).unwrap_err();
        assert_eq!(error(9), ApiError::Refused(9, "m".to_string()));
        assert_eq!(error(29), ApiError::Later("m".to_string()));
        assert!(matches!(read_answer("<html>502</html>"), Err(ApiError::Later(_))));
        assert!(read_answer(r#"{"scrobbles":{}}"#).is_ok());
    }

    #[test]
    fn a_song_is_described_in_its_place() {
        let track = TrackItem {
            name: "Şarkı".into(),
            artists: vec!["Bir".into(), "İki".into()],
            duration_ms: 61_500,
            ..TrackItem::default()
        };
        let mut params = Params::new();
        describe(&mut params, &track, "[3]");
        let named: Vec<(&str, &str)> = params.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
        assert_eq!(named, [("artist[3]", "Bir"), ("duration[3]", "61"), ("track[3]", "Şarkı")]);
    }
}
