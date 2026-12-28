//! Songs that viewers buy with channel points on Kick. Kick's own API is asked, and it wants every
//! program to have an app of its own, so the user makes one and enters its key. The key and the
//! permission stay in the system's keychain.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use super::requests::{announce_queued, find_song};
use crate::auth::{compute_s256_challenge, generate_random_url_safe, wait_for_oauth_callback, AuthError};
use crate::commands::AppState;
use crate::i18n::tr;

const API: &str = "https://api.kick.com/public/v1";
const SIGN_IN: &str = "https://id.kick.com/oauth";
/// Has to be entered in the app on Kick exactly like this.
const RETURN_TO: &str = "http://localhost:8899/login";
const RETURN_PORT: u16 = 8899;
const SCOPES: &str = "user:read channel:rewards:read channel:rewards:write";
const KEYRING_SERVICE: &str = "dev.ripperxox.spox";
const KEYRING_USER: &str = "kick";
const SETTING_KICK: &str = "kick_requests";
const LOOK_EVERY: Duration = Duration::from_secs(6);
const TIMEOUT: Duration = Duration::from_secs(20);
/// The most Kick takes in one answer.
const AT_ONCE: usize = 25;
const TRIES: u8 = 3;

#[derive(Clone, Serialize, Deserialize)]
struct Account {
    client_id: String,
    client_secret: String,
    access: String,
    refresh: String,
    expires_at: i64,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KickSettings {
    enabled: bool,
    /// Straight into the queue, without asking the user.
    auto: bool,
    /// Channel points for a song.
    cost: u32,
    reward_id: Option<String>,
}

impl Default for KickSettings {
    fn default() -> Self {
        Self { enabled: false, auto: false, cost: 500, reward_id: None }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KickView {
    /// Whose account it is.
    name: Option<String>,
    settings: KickSettings,
    error: Option<String>,
}

#[derive(Default)]
pub struct Kick {
    account: tokio::sync::Mutex<Option<Account>>,
    settings: Mutex<KickSettings>,
    error: Mutex<Option<String>>,
    /// Decided here already, while Kick may still call them open.
    answered: Mutex<HashSet<String>>,
    cancel: tokio::sync::Notify,
    changed: tokio::sync::Notify,
}

#[derive(Debug, PartialEq)]
enum KickError {
    /// No internet, or Kick is busy: later again.
    Later(String),
    SignedOut,
    Refused(String),
}

impl KickError {
    fn text(&self) -> String {
        match self {
            KickError::Later(_) => "Kick'e ulaşılamadı. İnternet bağlantını denetle.".to_string(),
            KickError::SignedOut => "Kick izni geri alınmış. Yeniden bağlan.".to_string(),
            KickError::Refused(message) => format!("Kick: {message}"),
        }
    }
}

fn later(e: reqwest::Error) -> KickError {
    KickError::Later(e.without_url().to_string())
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
}

fn save_account(account: &Account) -> Result<(), String> {
    let json = serde_json::to_string(account).map_err(|e| e.to_string())?;
    entry()?.set_password(&json).map_err(|e| format!("Bağlantı kaydedilemedi: {e}"))
}

struct Tokens {
    access: String,
    refresh: String,
    expires_at: i64,
}

fn read_tokens(answer: &Value) -> Option<Tokens> {
    // Their documents show this number as a text.
    let lasts = answer["expires_in"].as_i64().or_else(|| answer["expires_in"].as_str()?.parse().ok()).unwrap_or(3600);
    Some(Tokens {
        access: answer["access_token"].as_str().filter(|t| !t.is_empty())?.to_string(),
        refresh: answer["refresh_token"].as_str().filter(|t| !t.is_empty())?.to_string(),
        expires_at: chrono::Utc::now().timestamp() + lasts,
    })
}

async fn ask_for_tokens(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<Tokens, KickError> {
    let answer = http.post(format!("{SIGN_IN}/token")).form(form).timeout(TIMEOUT).send().await.map_err(later)?;
    let status = answer.status();
    if status.is_server_error() || status.as_u16() == 429 {
        return Err(KickError::Later(status.to_string()));
    }
    if !status.is_success() {
        return Err(KickError::SignedOut);
    }
    read_tokens(&answer.json().await.map_err(later)?).ok_or(KickError::SignedOut)
}

async fn send(
    http: &reqwest::Client,
    access: &str,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> Result<Value, KickError> {
    let mut request = http.request(method, format!("{API}{path}")).bearer_auth(access).timeout(TIMEOUT);
    if let Some(body) = body {
        request = request.json(body);
    }
    let answer = request.send().await.map_err(later)?;
    let status = answer.status();
    let text = answer.text().await.map_err(later)?;
    let content: Value = serde_json::from_str(&text).unwrap_or_default();
    match status.as_u16() {
        200..=299 => Ok(content),
        401 => Err(KickError::SignedOut),
        429 | 500..=599 => Err(KickError::Later(status.to_string())),
        _ => {
            let message = content["message"].as_str().filter(|m| !m.is_empty());
            Err(KickError::Refused(message.map_or_else(|| status.to_string(), str::to_string)))
        }
    }
}

impl Kick {
    pub fn new(cache: &crate::cache::CacheStore) -> Self {
        let saved = cache.get_setting(SETTING_KICK).ok().flatten();
        let settings = saved.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
        Self { settings: Mutex::new(settings), ..Self::default() }
    }

    fn settings(&self) -> KickSettings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn save_settings(&self, state: &AppState, settings: KickSettings) -> Result<(), String> {
        let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
        state.cache.set_setting(SETTING_KICK, &json).map_err(|e| e.to_string())?;
        *self.settings.lock().map_err(|e| e.to_string())? = settings;
        self.changed.notify_one();
        Ok(())
    }

    fn set_error(&self, error: Option<String>) {
        if let Ok(mut now) = self.error.lock() {
            *now = error;
        }
    }

    async fn view(&self) -> KickView {
        KickView {
            name: self.account.lock().await.as_ref().map(|a| a.name.clone()),
            settings: self.settings(),
            error: self.error.lock().ok().and_then(|e| e.clone()),
        }
    }

    /// The old permission is good for one renewal only, so nobody else may ask at the same time.
    async fn access(&self, http: &reqwest::Client, refused: Option<&str>) -> Result<String, KickError> {
        let mut account = self.account.lock().await;
        let account = account.as_mut().ok_or(KickError::SignedOut)?;
        let old = account.expires_at < chrono::Utc::now().timestamp() + 60;
        if old || refused == Some(account.access.as_str()) {
            let tokens = ask_for_tokens(
                http,
                &[
                    ("grant_type", "refresh_token"),
                    ("client_id", &account.client_id),
                    ("client_secret", &account.client_secret),
                    ("refresh_token", &account.refresh),
                ],
            )
            .await?;
            (account.access, account.refresh, account.expires_at) = (tokens.access, tokens.refresh, tokens.expires_at);
            if let Err(e) = save_account(account) {
                log::warn!("kick: {e}");
            }
        }
        Ok(account.access.clone())
    }

    async fn call(
        &self,
        http: &reqwest::Client,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, KickError> {
        let access = self.access(http, None).await?;
        match send(http, &access, method.clone(), path, body.as_ref()).await {
            Err(KickError::SignedOut) => {
                let access = self.access(http, Some(&access)).await?;
                send(http, &access, method, path, body.as_ref()).await
            }
            result => result,
        }
    }

    /// Makes the reward on the channel, or changes the one that is there. Returns its id.
    async fn put_reward(&self, http: &reqwest::Client, settings: &KickSettings) -> Result<Option<String>, KickError> {
        const REWARDS: &str = "/channels/rewards";
        let title = tr("Şarkı isteği");
        let mut reward = json!({
            "title": title,
            "description": tr("Şarkının adını veya Spotify bağlantısını yaz."),
            "cost": settings.cost,
            "is_enabled": settings.enabled,
            "is_user_input_required": true,
            // Otherwise it would count as done before anyone has seen it.
            "should_redemptions_skip_request_queue": false,
        });
        let mut known = settings.reward_id.clone();
        if known.is_none() && settings.enabled {
            let all = self.call(http, Method::GET, REWARDS, None).await?;
            let same = |r: &&Value| r["title"].as_str() == Some(title);
            known = all["data"].as_array().and_then(|r| r.iter().find(same)?["id"].as_str().map(str::to_string));
        }
        if let Some(id) = known {
            match self.call(http, Method::PATCH, &format!("{REWARDS}/{id}"), Some(reward.clone())).await {
                Ok(_) => return Ok(Some(id)),
                // Deleted on Kick, or made by hand there.
                Err(KickError::Refused(e)) => log::warn!("kick reward: {e}"),
                Err(e) => return Err(e),
            }
        }
        if !settings.enabled {
            return Ok(None);
        }
        reward["background_color"] = json!("#38d9e8");
        let made = self.call(http, Method::POST, REWARDS, Some(reward)).await?;
        let id = made["data"]["id"].as_str().map(str::to_string);
        id.map(Some).ok_or_else(|| KickError::Refused("no reward id".to_string()))
    }
}

#[derive(Debug, PartialEq)]
struct Redemption {
    id: String,
    user_id: u64,
    text: String,
}

/// Those that nobody has decided on. The flag tells whether these are all.
fn read_redemptions(answer: &Value, reward_id: &str) -> (Vec<Redemption>, bool) {
    let rewards = answer["data"].as_array().into_iter().flatten();
    let open = rewards
        .filter(|r| r["reward"]["id"].as_str() == Some(reward_id))
        .flat_map(|r| r["redemptions"].as_array().into_iter().flatten())
        .filter(|r| r["status"].as_str() == Some("pending"))
        .filter_map(|r| {
            Some(Redemption {
                id: r["id"].as_str()?.to_string(),
                user_id: r["redeemer"]["user_id"].as_u64()?,
                text: r["user_input"].as_str()?.trim().to_string(),
            })
        })
        .collect();
    (open, answer["pagination"]["next_cursor"].as_str().unwrap_or_default().is_empty())
}

/// What the loop remembers between two looks.
#[derive(Default)]
struct Seen {
    names: HashMap<u64, String>,
    failed: HashMap<String, u8>,
}

/// Looks for new ones for as long as Spox is open.
pub async fn keep_looking(app: AppHandle) {
    let state = app.state::<AppState>();
    let saved = tokio::task::spawn_blocking(|| entry()?.get_password().map_err(|e| e.to_string())).await;
    if let Ok(Ok(json)) = saved {
        *state.kick.account.lock().await = serde_json::from_str(&json).ok();
    }
    let mut seen = Seen::default();
    let mut wait = LOOK_EVERY;
    loop {
        let _ = tokio::time::timeout(wait, state.kick.changed.notified()).await;
        wait = LOOK_EVERY;
        let settings = state.kick.settings();
        let Some(reward_id) = settings.reward_id.as_deref().filter(|_| settings.enabled) else {
            // Setting it up wakes this up.
            wait = Duration::from_secs(3600);
            continue;
        };
        if state.kick.account.lock().await.is_none() || state.audio.session().await.is_none() {
            continue;
        }
        match look(&app, &state, reward_id, settings.auto, &mut seen).await {
            Ok(()) => state.kick.set_error(None),
            Err(KickError::Later(e)) => {
                log::warn!("kick: {e}");
                wait = Duration::from_secs(30);
            }
            Err(e) => {
                log::warn!("kick: {e:?}");
                state.kick.set_error(Some(e.text()));
                wait = Duration::from_secs(300);
            }
        }
    }
}

async fn look(
    app: &AppHandle,
    state: &AppState,
    reward_id: &str,
    auto: bool,
    seen: &mut Seen,
) -> Result<(), KickError> {
    let path = format!("/channels/rewards/redemptions?status=pending&reward_id={reward_id}");
    let answer = state.kick.call(&state.http, Method::GET, &path, None).await?;
    let (open, complete) = read_redemptions(&answer, reward_id);
    if complete {
        state.requests.keep_redemptions(app, |id| open.iter().any(|r| r.id == id));
    }
    let answered = state.kick.answered.lock().map(|a| a.clone()).unwrap_or_default();
    let new: Vec<Redemption> = open
        .into_iter()
        .filter(|r| !answered.contains(&r.id) && !state.requests.has_redemption(&r.id))
        .collect();

    let unknown: HashSet<u64> = new.iter().map(|r| r.user_id).filter(|id| !seen.names.contains_key(id)).collect();
    if !unknown.is_empty() {
        let ids: Vec<String> = unknown.iter().map(|id| format!("id={id}")).collect();
        let people = state.kick.call(&state.http, Method::GET, &format!("/users?{}", ids.join("&")), None).await?;
        for person in people["data"].as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (person["user_id"].as_u64(), person["name"].as_str()) {
                seen.names.insert(id, name.to_string());
            }
        }
    }

    for Redemption { id, user_id, text } in new {
        if !state.requests.has_room() {
            break;
        }
        let song = match find_song(app, &text).await {
            Ok(song) => song,
            Err(e) => {
                let tries = seen.failed.entry(id.clone()).or_default();
                *tries += 1;
                log::warn!("kick request: {e}");
                if *tries < TRIES {
                    continue;
                }
                None
            }
        };
        seen.failed.remove(&id);
        let Some(track) = song else {
            answer_later(app, vec![id], false);
            continue;
        };
        let user = seen.names.get(&user_id).map_or("Kick", String::as_str);
        if auto && state.audio.add_all_to_play_queue(std::slice::from_ref(&track.uri), false).await.is_ok() {
            announce_queued(app, user, &track);
            answer_later(app, vec![id], true);
            continue;
        }
        state.requests.add_redemption(app, id, user, track);
    }
    Ok(())
}

/// Tells Kick that a song got into the queue or that it did not.
pub fn answer(app: &AppHandle, redemptions: Vec<String>, accepted: bool) {
    if !redemptions.is_empty() {
        answer_later(app, redemptions, accepted);
    }
}

fn answer_later(app: &AppHandle, redemptions: Vec<String>, accepted: bool) {
    let app = app.clone();
    if let Ok(mut answered) = app.state::<AppState>().kick.answered.lock() {
        answered.extend(redemptions.iter().cloned());
    }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let path = format!("/channels/rewards/redemptions/{}", if accepted { "accept" } else { "reject" });
        for ids in redemptions.chunks(AT_ONCE) {
            for attempt in 1..=TRIES {
                match state.kick.call(&state.http, Method::POST, &path, Some(json!({ "ids": ids }))).await {
                    Err(KickError::Later(_)) if attempt < TRIES => tokio::time::sleep(LOOK_EVERY).await,
                    Err(e) => {
                        log::warn!("kick answer: {e:?}");
                        break;
                    }
                    Ok(_) => break,
                }
            }
        }
    });
}

#[tauri::command]
pub async fn get_kick(state: State<'_, AppState>) -> Result<KickView, String> {
    Ok(state.kick.view().await)
}

/// Opens Kick in the browser and waits until the user has allowed it there.
#[tauri::command]
pub async fn connect_kick(
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
) -> Result<KickView, String> {
    let (client_id, client_secret) = (client_id.trim().to_string(), client_secret.trim().to_string());
    let looks_right = |text: &str| text.len() >= 16 && !text.contains(char::is_whitespace);
    if !looks_right(&client_id) || !looks_right(&client_secret) {
        return Err("Client ID ve Client Secret'ı Kick'ten eksiksiz kopyala.".to_string());
    }
    let (verifier, expected) = (generate_random_url_safe(64), generate_random_url_safe(24));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", RETURN_PORT))
        .await
        .map_err(|e| format!("Giriş penceresi hazırlanamadı (port 8899 kullanımda olabilir): {e}"))?;
    let page = url::Url::parse_with_params(
        &format!("{SIGN_IN}/authorize"),
        [
            ("response_type", "code"),
            ("client_id", &client_id),
            ("redirect_uri", RETURN_TO),
            ("scope", SCOPES),
            ("code_challenge", &compute_s256_challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("state", &expected),
        ],
    )
    .map_err(|e| e.to_string())?;
    open::that(page.as_str()).map_err(|e| format!("Tarayıcı açılamadı: {e}"))?;
    let code = tokio::select! {
        code = wait_for_oauth_callback(listener, &expected) => code.map_err(|e| match e {
            AuthError::ProviderError(_) => "Kick sayfasında izin verilmedi. Yeniden dene.".to_string(),
            e => e.to_string(),
        })?,
        () = state.kick.cancel.notified() => return Err("Bağlanma durduruldu.".to_string()),
    };
    let tokens = ask_for_tokens(
        &state.http,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", &client_id),
            ("client_secret", &client_secret),
            ("redirect_uri", RETURN_TO),
            ("code_verifier", &verifier),
            ("code", &code),
        ],
    )
    .await
    .map_err(|e| match e {
        KickError::SignedOut => "Kick anahtarı kabul etmedi. Client Secret'ı yeniden kopyala.".to_string(),
        e => e.text(),
    })?;
    let me = send(&state.http, &tokens.access, Method::GET, "/users", None).await.map_err(|e| e.text())?;
    let name = me["data"][0]["name"].as_str().unwrap_or("Kick").to_string();
    let Tokens { access, refresh, expires_at } = tokens;
    let account = Account { client_id, client_secret, access, refresh, expires_at, name };
    save_account(&account)?;
    *state.kick.account.lock().await = Some(account);
    state.kick.set_error(None);
    Ok(state.kick.view().await)
}

#[tauri::command]
pub fn cancel_kick(state: State<'_, AppState>) {
    state.kick.cancel.notify_waiters();
}

#[tauri::command]
pub async fn set_kick(
    state: State<'_, AppState>,
    enabled: bool,
    auto: bool,
    cost: u32,
) -> Result<KickView, String> {
    let before = state.kick.settings();
    let mut settings = KickSettings { enabled, auto, cost: cost.clamp(1, 10_000_000), ..before.clone() };
    if (enabled, settings.cost) != (before.enabled, before.cost) && (enabled || before.reward_id.is_some()) {
        settings.reward_id = state.kick.put_reward(&state.http, &settings).await.map_err(|e| e.text())?;
    }
    state.kick.save_settings(&state, settings)?;
    state.kick.set_error(None);
    Ok(state.kick.view().await)
}

/// The reward stays on the channel, but nobody can buy it.
#[tauri::command]
pub async fn disconnect_kick(app: AppHandle, state: State<'_, AppState>) -> Result<KickView, String> {
    let off = KickSettings { enabled: false, ..state.kick.settings() };
    if off.reward_id.is_some() {
        if let Err(e) = state.kick.put_reward(&state.http, &off).await {
            log::warn!("kick reward: {e:?}");
        }
    }
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(e.to_string()),
    }
    if let Some(account) = state.kick.account.lock().await.take() {
        let form = [("token", account.refresh.as_str()), ("token_hint_type", "refresh_token")];
        let _ = state.http.post(format!("{SIGN_IN}/revoke")).form(&form).timeout(TIMEOUT).send().await;
    }
    state.kick.save_settings(&state, KickSettings { reward_id: None, ..off })?;
    state.kick.set_error(None);
    state.requests.keep_redemptions(&app, |_| false);
    Ok(state.kick.view().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_songs_that_were_bought() {
        let answer = json!({
            "data": [
                { "reward": { "id": "R1", "title": "Şarkı isteği" }, "redemptions": [
                    { "id": "A", "redeemed_at": "2026-12-28T10:00:00Z", "redeemer": { "user_id": 7 },
                      "status": "pending", "user_input": " Duman Senden Daha Güzel " },
                    { "id": "B", "redeemed_at": "2026-12-28T10:00:00Z", "redeemer": { "user_id": 8 },
                      "status": "accepted", "user_input": "x" },
                ] },
                { "reward": { "id": "R2", "title": "Su iç" }, "redemptions": [
                    { "id": "C", "redeemer": { "user_id": 7 }, "status": "pending", "user_input": "" },
                ] },
            ],
            "message": "OK",
            "pagination": { "next_cursor": "" },
        });
        let bought = Redemption { id: "A".into(), user_id: 7, text: "Duman Senden Daha Güzel".into() };
        assert_eq!(read_redemptions(&answer, "R1"), (vec![bought], true));
        assert_eq!(read_redemptions(&Value::Null, "R1"), (vec![], true));
        assert!(!read_redemptions(&json!({ "pagination": { "next_cursor": "x" } }), "R1").1);
    }

    #[test]
    fn reads_a_permission_with_the_time_as_text_or_number() {
        for lasts in [json!(7200), json!("7200")] {
            let answer = json!({ "access_token": "a", "refresh_token": "r", "expires_in": lasts });
            let tokens = read_tokens(&answer).unwrap();
            assert!(tokens.expires_at > chrono::Utc::now().timestamp() + 7000);
        }
        assert!(read_tokens(&json!({ "error": "Invalid request" })).is_none());
    }

    #[test]
    fn settings_of_a_first_start() {
        assert_eq!(serde_json::from_str::<KickSettings>("{}").unwrap(), KickSettings::default());
    }
}
