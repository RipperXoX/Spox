//! Jams: listening together with a shared queue. The one who started it plays the music, and a
//! guest hears the same on a device of their own: Spotify hands it the player of the Jam and passes
//! on every change. When it does not let them, they are a remote control for the player of the host.
//! What a guest changes goes to the Jam, and from there it reaches each player like the command of
//! any other device. Only a pause is theirs alone.

use super::{encode_path_segment, LocalAudioEngine, normalize_spotify_image_url};
use super::ask::Refusal;
use super::AudioError;
use super::queue::SharedQueue;
use crate::commands::AppState;
use crate::extras::discord;
use crate::spotify::{QueueState, TrackItem};
use futures_util::StreamExt;
use librespot_core::Session;
use librespot_core::dealer::protocol::PayloadValue;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const URL: &str = "https://spclient.wg.spotify.com/social-connect";
const PUSH_ADDRESS: &str = "social-connect/v2/session_update";
const CHANGED_EVENT: &str = "spox://jam";
const COMMAND_EVENT: &str = "spox://jam-command";
const LINK: &str = "https://open.spotify.com/socialsession/";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JamMember {
    id: String,
    /// What a song in the queue knows them by.
    username: String,
    name: String,
    pub(super) image_url: Option<String>,
    is_host: bool,
    is_me: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Jam {
    id: String,
    /// The user started it.
    is_host: bool,
    pub(super) members: Vec<JamMember>,
    /// Lets others in.
    link: Option<String>,
    /// Guests may add songs and nothing else.
    songs_only: bool,
    /// A guest hears the music on a device of their own. Not every message tells.
    plays_here: Option<bool>,
}

impl Jam {
    fn is_heard_by_guest(&self) -> bool {
        !self.is_host && self.plays_here == Some(true)
    }

    fn token(&self) -> Option<&str> {
        self.link.as_deref()?.strip_prefix(LINK)
    }
}

/// The player here takes the commands of a Jam. They are of use in the log.
static PLAYS: AtomicBool = AtomicBool::new(false);

pub(super) fn plays() -> bool {
    PLAYS.load(Ordering::Relaxed)
}

fn set_plays(plays: bool) {
    if PLAYS.swap(plays, Ordering::Relaxed) != plays {
        log::set_max_level(if plays { log::LevelFilter::Debug } else { log::LevelFilter::Warn });
    }
}

/// The page that is told of what guests do.
static PAGE: OnceLock<AppHandle> = OnceLock::new();

/// The command of a guest, in the words of librespot. Spotify passes it on without saying whose.
fn guest_command(line: &str) -> Option<&str> {
    let (command, sender) = line.strip_prefix("handling: 'endpoint: ")?.split_once("' from ")?;
    sender.starts_with("social-connect-").then_some(command)
}

/// librespot has no event for a command it gets, only this line in its log.
pub(super) fn heard_from_librespot(line: &str) {
    if let (Some(command), Some(page)) = (guest_command(line), PAGE.get()) {
        let _ = page.emit(COMMAND_EVENT, command);
    }
}

/// Why a Jam is not what it was, when the user has to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum JamNews {
    Ended,
    Kicked,
}

#[derive(Clone, Serialize)]
struct JamChange {
    jam: Option<Jam>,
    news: Option<JamNews>,
}

/// The song of the Jam and what follows it.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JamMusic {
    track: Option<TrackItem>,
    track_added_by: Option<String>,
    is_playing: bool,
    #[serde(flatten)]
    next: QueueState,
}

/// Answers are written `like_this`, some of their fields and all messages `likeThis`.
fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.get(name).or_else(|| {
        let mut words = name.split('_');
        let mut camel = words.next()?.to_string();
        for word in words {
            let (first, rest) = word.split_at(1);
            camel.push_str(&first.to_ascii_uppercase());
            camel.push_str(rest);
        }
        value.get(camel)
    })
}

fn text(value: &Value, name: &str) -> Option<String> {
    field(value, name)?.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

fn flag(value: &Value, name: &str) -> bool {
    field(value, name).and_then(Value::as_bool).unwrap_or(false)
}

/// `me` is the username, for messages that do not say who the user is.
fn parse_jam(root: &Value, me: &str) -> Option<Jam> {
    let root = root.get("session").filter(|session| session.is_object()).unwrap_or(root);
    let host = text(root, "session_owner_id");
    let members = field(root, "session_members").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let members: Vec<JamMember> = members
        .iter()
        .filter_map(|member| {
            let id = text(member, "id")?;
            let username = text(member, "username").unwrap_or_default();
            Some(JamMember {
                name: text(member, "display_name").unwrap_or_else(|| username.clone()),
                image_url: text(member, "image_url").as_deref().and_then(normalize_spotify_image_url),
                is_host: host.as_ref() == Some(&id),
                is_me: flag(member, "is_current_user") || username == me,
                username,
                id,
            })
        })
        .collect();
    let mine = field(root, "session_members")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|m| flag(m, "is_current_user") || text(m, "username").as_deref() == Some(me)));
    let id = text(root, "session_id")?;
    Some(Jam {
        id,
        plays_here: mine.and_then(|m| text(m, "playback_control")).map(|control| control == "LISTEN_AND_CONTROL"),
        is_host: flag(root, "is_session_owner") || members.iter().any(|m| m.is_me && m.is_host),
        members,
        link: text(root, "join_session_token").map(|token| format!("{LINK}{token}")),
        songs_only: flag(root, "queue_only_mode"),
    })
}

fn parse_change(root: &Value, me: &str) -> JamChange {
    let over = |news| JamChange { jam: None, news };
    match text(root, "reason").as_deref() {
        Some("SESSION_DELETED") => over(Some(JamNews::Ended)),
        Some("YOU_WERE_KICKED") => over(Some(JamNews::Kicked)),
        Some("YOU_LEFT") => over(None),
        _ => JamChange { jam: parse_jam(root, me), news: None },
    }
}

fn refused(refusal: Refusal) -> String {
    match refusal.status {
        0 => "Spotify'a ulaşılamadı. Bağlantını kontrol et.",
        403 => "Spotify bu Jam'e katılmana izin vermedi.",
        404 | 410 => "Bu Jam sona ermiş ya da bağlantısı geçersiz.",
        _ => "Spotify bu Jam isteğini kabul etmedi.",
    }
    .to_string()
}

fn command(action: &str, track_uri: Option<&str>) -> Option<Value> {
    Some(match action {
        "pause" => json!({ "endpoint": "pause" }),
        "resume" => json!({ "endpoint": "resume" }),
        "next" => json!({ "endpoint": "skip_next" }),
        "prev" => json!({ "endpoint": "skip_prev" }),
        "add" => json!({
            "endpoint": "add_to_queue",
            "track": { "uri": track_uri?, "metadata": { "is_queued": "true" }, "provider": "queue" },
        }),
        _ => return None,
    })
}

/// Plays a list, or else songs, from `track_uri` on.
fn pick(context_uri: Option<&str>, uris: &[String], track_uri: Option<&str>, shuffle: Option<bool>) -> Option<Value> {
    let context = match context_uri {
        Some(uri) => json!({ "uri": uri, "url": format!("context://{uri}") }),
        None if uris.is_empty() => return None,
        // librespot takes songs only from a list without an address.
        None => json!({ "pages": [{ "tracks": uris.iter().map(|uri| json!({ "uri": uri })).collect::<Vec<_>>() }] }),
    };
    let mut options = json!({});
    if let Some(uri) = track_uri {
        options["skip_to"] = json!({ "track_uri": uri });
    }
    if let Some(shuffle) = shuffle {
        options["player_options_override"] = json!({ "shuffling_context": shuffle });
    }
    Some(json!({ "endpoint": "play", "context": context, "play_origin": {}, "options": options }))
}

/// The words of Spotify Connect for what Soloist is asked to do.
fn soloist_command(command: &str, fields: &Map<String, Value>) -> Option<Value> {
    let set = |endpoint: &str, field: &str| Some(json!({ "endpoint": endpoint, "value": fields.get(field)? }));
    match command {
        "skip_next" | "skip_prev" => Some(json!({ "endpoint": command })),
        "seek" => set("seek_to", "position_ms"),
        "set_shuffle" => set("set_shuffling_context", "enabled"),
        "set_repeat_context" => set("set_repeating_context", "enabled"),
        "set_repeat_track" => set("set_repeating_track", "enabled"),
        _ => None,
    }
}

/// Friends on Discord can come in with it.
fn party_of(jam: &Jam) -> Option<discord::Party> {
    let token = jam.token()?.to_string();
    Some(discord::Party { id: jam.id.clone(), people: jam.members.len(), token })
}

pub(super) type SharedJam = Arc<Mutex<Option<Jam>>>;

fn note(known: &SharedJam, app: Option<&AppHandle>, mut change: JamChange) {
    let before = {
        let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(jam), Some(before)) = (&mut change.jam, known.as_ref()) {
            if jam.id == before.id {
                jam.plays_here = jam.plays_here.or(before.plays_here);
            }
        }
        std::mem::replace(&mut *known, change.jam.clone())
    };
    set_plays(change.jam.as_ref().is_some_and(|jam| jam.is_host || jam.is_heard_by_guest()));
    // The player here would go on alone.
    if let Some(app) = app.filter(|_| change.jam.is_none() && before.as_ref().is_some_and(Jam::is_heard_by_guest)) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let audio = &app.state::<AppState>().audio;
            if audio.is_active_playback().await {
                let _ = audio.pause().await;
            }
        });
    }
    if let Some(app) = app.filter(|_| before != change.jam) {
        discord::show_party(app, change.jam.as_ref().and_then(party_of));
        let _ = app.emit(CHANGED_EVENT, change);
    }
}

/// Hears of everyone who comes and goes, as long as the session lives.
pub(super) fn watch(session: &Session, known: SharedJam, app: Option<AppHandle>) {
    let Ok(mut changes) = session.dealer().add_listen_for(PUSH_ADDRESS) else { return };
    let me = session.username();
    let session = session.clone();
    if let Some(app) = &app {
        let _ = PAGE.set(app.clone());
    }
    tokio::spawn(async move {
        if let Some(app) = &app {
            look_again(app).await;
        }
        while let Some(message) = changes.next().await {
            // Its messages may go on for a while after the connection is lost. The next session tells
            // the same.
            if session.is_invalid() {
                break;
            }
            let PayloadValue::Json(body) = message.payload else { continue };
            let body: Value = serde_json::from_str(&body).unwrap_or_default();
            log::warn!("jam: {}", text(&body, "reason").unwrap_or_default());
            note(&known, app.as_ref(), parse_change(&body, &me));
        }
    });
}

/// The Jam may have ended, or begun on a phone, while there was no connection.
async fn look_again(app: &AppHandle) {
    let audio = &app.state::<AppState>().audio;
    if !audio.wait_until_running(std::time::Duration::from_secs(8)).await {
        return;
    }
    if let Ok(jam) = audio.current_jam().await {
        note(&audio.jam, Some(app), JamChange { jam, news: None });
    }
}

/// The user signed out. Whoever comes next is not in it.
pub fn forget(app: &AppHandle) {
    note(&app.state::<AppState>().audio.jam, Some(app), JamChange { jam: None, news: None });
}

impl LocalAudioEngine {
    pub(super) fn known_jam(&self) -> Option<Jam> {
        self.jam.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The username of the user when others are in their Jam.
    pub(super) async fn host_name(&self) -> Option<String> {
        if !self.known_jam()?.is_host {
            return None;
        }
        Some(self.me().await).filter(|name| !name.is_empty())
    }

    async fn me(&self) -> String {
        self.session().await.map(|session| session.username()).unwrap_or_default()
    }

    async fn current_jam(&self) -> Result<Option<Jam>, String> {
        let url = format!("{URL}/v2/sessions/current?local_device_id={}", self.device_id);
        match self.ask("jam now", reqwest::Method::GET, url, None).await {
            Ok(answer) => Ok(parse_jam(&answer, &self.me().await)),
            Err(Refusal { status: 404 }) => Ok(None),
            Err(refusal) => Err(refused(refusal)),
        }
    }

    /// Who is in a Jam, before joining it.
    pub(super) async fn jam_invitation(&self, token: &str) -> Result<Jam, String> {
        let url = format!("{URL}/v2/sessions/info/{}", encode_path_segment(token));
        let answer = self.ask("jam invitation", reqwest::Method::GET, url, None).await.map_err(refused)?;
        parse_jam(&answer, &self.me().await).ok_or_else(|| refused(Refusal { status: 404 }))
    }

    /// `device` is what the music shall play on besides the one of the host, if any.
    async fn join_jam(&self, token: &str, device: Option<&str>) -> Result<Jam, String> {
        if let Some(device) = device {
            match self.join_jam_as("listen_and_control", token, device).await {
                // Spotify lets not every account hear it there.
                Err(Refusal { status: 403 }) => {}
                joined => return joined.map_err(refused),
            }
        }
        self.join_jam_as("control", token, &self.device_id).await.map_err(refused)
    }

    async fn join_jam_as(&self, control: &str, token: &str, device: &str) -> Result<Jam, Refusal> {
        let url = format!(
            "{URL}/v2/sessions/join/{}?playback_control={control}&join_type=deeplinking&local_device_id={}",
            encode_path_segment(token),
            encode_path_segment(device)
        );
        // The front of this service refuses a request to write that has no body.
        let answer = self.ask("jam join", reqwest::Method::POST, url, Some(json!({}))).await?;
        let mut jam = parse_jam(&answer, &self.me().await).ok_or(Refusal { status: 500 })?;
        log::warn!("jam: joined as {control}, listens: {:?}", jam.plays_here);
        jam.plays_here.get_or_insert(control != "control");
        Ok(jam)
    }

    /// The Jam of somebody else.
    pub(super) fn jam_as_guest(&self) -> Option<Jam> {
        self.known_jam().filter(|jam| !jam.is_host)
    }

    pub fn is_guest(&self) -> bool {
        self.jam_as_guest().is_some()
    }

    /// The Jam `command` is for, when it is not for a player of the user alone.
    pub(super) fn jam_for(&self, command: &Value) -> Option<Jam> {
        let own = matches!(command["endpoint"].as_str(), Some("pause" | "resume"));
        self.jam_as_guest().filter(|jam| !(own && jam.is_heard_by_guest()))
    }

    /// A command for Soloist that a guest gives to all players of the Jam. `None` when it stays here.
    pub async fn tell_jam_instead(&self, command: &str, fields: &Map<String, Value>) -> Option<Result<(), String>> {
        let command = soloist_command(command, fields)?;
        let jam = self.jam_for(&command)?;
        Some(self.tell_jam(&jam, command).await)
    }

    /// Spotify hands the player of the Jam over once more. A song that is loaded here instead would
    /// play for the user alone. `None` when they hear no Jam here.
    pub async fn hear_jam_again(&self) -> Option<Result<(), AudioError>> {
        let jam = self.jam_as_guest().filter(Jam::is_heard_by_guest)?;
        let joined = self.join_jam(jam.token()?, Some(&self.device_id)).await;
        Some(joined.map(|_| ()).map_err(AudioError::ControlFailed))
    }

    /// Starts one on the device that plays, or gives the one that is open already.
    async fn start_jam(&self) -> Result<Jam, String> {
        let device = match self.active_player().await {
            Ok((device, _)) => device,
            Err(_) => self.device_id.clone(),
        };
        let url = format!(
            "{URL}/v2/sessions/current_or_new?activate=true&type=REMOTE&local_device_id={}",
            encode_path_segment(&device)
        );
        let answer = self.ask("jam new", reqwest::Method::GET, url, None).await.map_err(|refusal| {
            if refusal.status == 403 {
                return "Jam başlatmak için Spotify Premium gerekir.".to_string();
            }
            refused(refusal)
        })?;
        // The answer to a new one may leave out who is in it.
        match self.current_jam().await {
            Ok(Some(jam)) => Ok(jam),
            _ => parse_jam(&answer, &self.me().await).ok_or_else(|| refused(Refusal { status: 500 })),
        }
    }

    async fn let_guests_add_only(&self, only: bool) -> Result<(), String> {
        let mode = if only { "enabled" } else { "disabled" };
        let url = format!("{URL}/v2/sessions/current/queue_only_mode/{mode}");
        let set = self.ask("jam mode", reqwest::Method::PUT, url, Some(json!({}))).await;
        set.map(|_| ()).map_err(refused)
    }

    async fn remove_from_jam(&self, jam: &Jam, member_id: &str) -> Result<(), String> {
        let url = format!(
            "{URL}/v3/sessions/{}/member/{}/kick",
            encode_path_segment(&jam.id),
            encode_path_segment(member_id)
        );
        let removed = self.ask("jam remove", reqwest::Method::POST, url, Some(json!({}))).await;
        removed.map(|_| ()).map_err(refused)
    }

    /// Ends the Jam for everybody when the user started it.
    async fn leave_jam(&self, jam: &Jam) -> Result<(), String> {
        let url = format!("{URL}/v3/sessions/{}", encode_path_segment(&jam.id));
        let left = if jam.is_host {
            self.ask("jam end", reqwest::Method::DELETE, url, None).await
        } else {
            self.ask("jam leave", reqwest::Method::POST, format!("{url}/leave"), Some(json!({}))).await
        };
        match left {
            Ok(_) | Err(Refusal { status: 404 }) => Ok(()),
            Err(refusal) => Err(refused(refusal)),
        }
    }

    /// Goes to the Jam and from there to the device that plays.
    pub(super) async fn tell_jam(&self, jam: &Jam, mut command: Value) -> Result<(), String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        command["logging_params"] = json!({
            "command_id": format!("{:032x}", rand::random::<u128>()),
            "command_initiated_time": now,
            "device_identifier": self.device_id,
        });
        let url = format!(
            "{URL}/v2/sessions/{}/commands/from/{}",
            encode_path_segment(&jam.id),
            self.device_id
        );
        let body = json!({ "command": command });
        self.ask("jam command", reqwest::Method::POST, url, Some(body)).await.map(|_| ()).map_err(refused)
    }
}

/// The Jam the user is in. It may have been joined on a phone.
#[tauri::command]
pub async fn get_jam(app: AppHandle, state: State<'_, AppState>) -> Result<Option<Jam>, String> {
    if !state.audio.wait_until_running(std::time::Duration::from_secs(8)).await {
        return Ok(state.audio.known_jam());
    }
    let jam = state.audio.current_jam().await?;
    note(&state.audio.jam, Some(&app), JamChange { jam: jam.clone(), news: None });
    Ok(jam)
}

/// `device_id` is a player of Spotify's own that runs here in place of ours. Without `listens` the
/// music plays at the host only.
#[tauri::command]
pub async fn join_jam(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    device_id: Option<String>,
    listens: bool,
) -> Result<Jam, String> {
    let device = device_id.as_deref().unwrap_or(&state.audio.device_id);
    let jam = state.audio.join_jam(&token, listens.then_some(device)).await?;
    state.along.stop(&app);
    note(&state.audio.jam, Some(&app), JamChange { jam: Some(jam.clone()), news: None });
    Ok(jam)
}

#[tauri::command]
pub async fn start_jam(app: AppHandle, state: State<'_, AppState>) -> Result<Jam, String> {
    let jam = state.audio.start_jam().await?;
    note(&state.audio.jam, Some(&app), JamChange { jam: Some(jam.clone()), news: None });
    Ok(jam)
}

/// Whether guests may only add songs, for the one who started the Jam.
#[tauri::command]
pub async fn set_jam_songs_only(
    app: AppHandle,
    state: State<'_, AppState>,
    songs_only: bool,
) -> Result<Option<Jam>, String> {
    state.audio.let_guests_add_only(songs_only).await?;
    get_jam(app, state).await
}

#[tauri::command]
pub async fn remove_from_jam(
    app: AppHandle,
    state: State<'_, AppState>,
    member_id: String,
) -> Result<Option<Jam>, String> {
    let jam = state.audio.known_jam().ok_or("Şu an bir Jam'de değilsin.")?;
    state.audio.remove_from_jam(&jam, &member_id).await?;
    get_jam(app, state).await
}

/// A picture of a link for the camera of a phone, as a path in which each point is 1 by 1.
#[derive(Serialize)]
pub struct QrCode {
    size: usize,
    path: String,
}

#[tauri::command]
pub fn get_qr_code(text: String) -> Result<QrCode, String> {
    let code = qrcode::QrCode::new(text).map_err(|e| e.to_string())?;
    let size = code.width();
    let dark = code.to_colors().into_iter().enumerate().filter(|(_, c)| *c == qrcode::Color::Dark);
    let path = dark.map(|(i, _)| format!("M{} {}h1v1h-1z", i % size, i / size)).collect();
    Ok(QrCode { size, path })
}

#[tauri::command]
pub async fn leave_jam(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Some(jam) = state.audio.known_jam() {
        state.audio.leave_jam(&jam).await?;
        note(&state.audio.jam, Some(&app), JamChange { jam: None, news: None });
    }
    Ok(())
}

/// `action` is pause, resume, next, prev or add.
#[tauri::command]
pub async fn tell_jam(
    state: State<'_, AppState>,
    action: String,
    track_uris: Option<Vec<String>>,
) -> Result<(), String> {
    let jam = state.audio.known_jam().ok_or("Şu an bir Jam'de değilsin.")?;
    let songs = track_uris.unwrap_or_default();
    let commands: Option<Vec<Value>> = if action == "add" {
        songs.iter().map(|uri| command(&action, Some(uri))).collect()
    } else {
        command(&action, None).map(|command| vec![command])
    };
    for command in commands.ok_or("Bu komut bilinmiyor.")? {
        state.audio.tell_jam(&jam, command).await?;
    }
    Ok(())
}

/// A guest picked a list or songs, which then play for everybody.
#[tauri::command]
pub async fn play_in_jam(
    state: State<'_, AppState>,
    context_uri: Option<String>,
    uris: Option<Vec<String>>,
    track_uri: Option<String>,
    shuffle: Option<bool>,
) -> Result<(), String> {
    let jam = state.audio.jam_as_guest().ok_or("Şu an bir Jam'de değilsin.")?;
    if jam.songs_only {
        return Err("Bu Jam'de yalnızca sıraya şarkı ekleyebilirsin.".into());
    }
    let uris = match context_uri {
        Some(_) => Vec::new(),
        None => state.audio.followed_by_radio(uris.unwrap_or_default()).await,
    };
    let command = pick(context_uri.as_deref(), &uris, track_uri.as_deref(), shuffle);
    state.audio.tell_jam(&jam, command.ok_or("Çalınacak bir şey yok.")?).await
}

#[tauri::command]
pub async fn remove_jam_song(state: State<'_, AppState>, track_uri: String, index: usize) -> Result<(), String> {
    state.audio.remove_from_queue(index, &track_uri).await
}

#[tauri::command]
pub async fn get_jam_music(state: State<'_, AppState>) -> Result<JamMusic, String> {
    let plays_here = state.audio.known_jam().is_some_and(|jam| jam.is_host || jam.is_heard_by_guest());
    let shared = state.audio.shared_queue(plays_here).await?;
    show_song_of_host(&state, plays_here, shared.as_ref());
    Ok(match shared {
        Some(shared) => JamMusic {
            track: shared.track,
            track_added_by: shared.track_added_by,
            is_playing: shared.is_playing,
            next: shared.next,
        },
        None => JamMusic {
            track: None,
            track_added_by: None,
            is_playing: false,
            next: QueueState { queue: Vec::new(), queued: 0, added_by: Vec::new() },
        },
    })
}

/// The user shows the song of the Jam on Discord. What plays here is known anyway.
fn show_song_of_host(state: &AppState, plays_here: bool, shared: Option<&SharedQueue>) {
    let playing = shared.filter(|shared| !plays_here && shared.is_playing).and_then(|shared| shared.track.as_ref());
    state.discord.show_jam_song(playing.map(|song| {
        let (artists, cover) = (song.artists.join(", "), song.album_image_url.clone());
        discord::Song::new(song.name.clone(), artists, song.album_name.clone(), cover, 0, 0)
    }));
}

/// The page may be closed while the user is a guest, so nobody else would ask.
pub async fn follow_song_of_host(app: AppHandle) {
    let state = app.state::<AppState>();
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        let guest = state.audio.known_jam().is_some_and(|jam| !jam.is_host && !jam.is_heard_by_guest());
        let shared = match guest && state.discord.shows_jam() {
            true => state.audio.shared_queue(false).await.ok().flatten(),
            false => None,
        };
        show_song_of_host(&state, !guest, shared.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only our librespot does (its SPOX.md). Without that, what a guest picks never plays.
    #[test]
    fn librespot_takes_what_a_guest_picks() {
        use librespot_core::dealer::protocol::Command;
        let picked = json!({
            "endpoint": "transfer", "from_device_identifier": "social-connect-7b", "logging_params": null,
            "options": { "restore_paused": "restore", "retain_session": "retain_original" },
        });
        assert!(matches!(serde_json::from_value(picked), Ok(Command::Transfer(_))));
    }

    #[test]
    fn reads_an_answer_and_a_message_alike() {
        let answer = json!({
            "session_id": "s1", "join_session_token": "tok", "session_owner_id": "h", "queue_only_mode": true,
            "session_members": [
                { "id": "h", "username": "ada", "display_name": "Ada" },
                { "id": "g", "username": "me", "is_current_user": true },
                { "display_name": "nobody" },
            ],
        });
        let message = json!({
            "reason": "USER_JOINED",
            "session": {
                "sessionId": "s1", "joinSessionToken": "tok", "sessionOwnerId": "h", "queueOnlyMode": true,
                "sessionMembers": [
                    { "id": "h", "username": "ada", "displayName": "Ada" },
                    { "id": "g", "username": "me" },
                ],
            },
        });
        let jam = parse_jam(&answer, "me").unwrap();
        assert_eq!(parse_change(&message, "me").jam.as_ref(), Some(&jam));
        assert_eq!(jam.link.as_deref(), Some("https://open.spotify.com/socialsession/tok"));
        assert!(!jam.is_host && jam.songs_only);
        assert!(jam.members[0].is_host && !jam.members[0].is_me);
        assert!(jam.members[1].is_me && jam.members[1].name == "me");
        assert!(parse_jam(&answer, "ada").unwrap().is_host);
    }

    #[test]
    fn a_guest_may_hear_it_here() {
        let jam = |control: Value| {
            let me = json!({ "id": "g", "username": "me", "playbackControl": control });
            parse_jam(&json!({ "session_id": "s", "session_owner_id": "h", "session_members": [me] }), "me").unwrap()
        };
        assert!(jam("LISTEN_AND_CONTROL".into()).is_heard_by_guest());
        assert!(!jam("CONTROL".into()).is_heard_by_guest());
        // A message that leaves it out does not end it.
        let known: SharedJam = Default::default();
        for control in ["LISTEN_AND_CONTROL".into(), Value::Null] {
            note(&known, None, JamChange { jam: Some(jam(control)), news: None });
        }
        assert!(known.lock().unwrap().as_ref().unwrap().is_heard_by_guest());
        note(&known, None, JamChange { jam: None, news: None });
    }

    #[test]
    fn soloist_leaves_the_jam_what_is_for_everybody() {
        let fields = |value: Value| value.as_object().cloned().unwrap();
        let seek = soloist_command("seek", &fields(json!({ "position_ms": 9 })));
        assert_eq!(seek, Some(json!({ "endpoint": "seek_to", "value": 9 })));
        assert_eq!(soloist_command("skip_next", &Map::new()).unwrap()["endpoint"], "skip_next");
        for own in ["pause", "play", "set_volume", "get_state"] {
            assert_eq!(soloist_command(own, &fields(json!({ "volume": 5 }))), None);
        }
    }

    #[test]
    fn librespot_plays_what_a_guest_of_ours_picks() {
        use librespot_core::dealer::protocol::Command;
        let songs = ["spotify:track:a".to_string(), "spotify:track:b".to_string()];
        let read = |mut command: Value| {
            command["logging_params"] = json!({ "command_id": "1" });
            match serde_json::from_value(command) {
                Ok(Command::Play(play)) => play,
                other => panic!("{other:?}"),
            }
        };
        let play = read(pick(None, &songs, Some(&songs[1]), None).unwrap());
        assert!(play.context.uri.is_none() && play.context.pages[0].tracks.len() == 2);
        assert_eq!(play.options.skip_to.unwrap().track_uri.as_deref(), Some("spotify:track:b"));
        let play = read(pick(Some("spotify:album:x"), &[], None, Some(true)).unwrap());
        assert_eq!(play.context.uri.as_deref(), Some("spotify:album:x"));
        assert!(play.options.player_options_override.is_some());
        assert_eq!(pick(None, &[], None, None), None);
    }

    #[test]
    fn no_jam_is_no_jam() {
        assert_eq!(parse_jam(&json!({}), "me"), None);
        let change = |reason: &str| parse_change(&json!({ "reason": reason, "session": { "sessionId": "s" } }), "me");
        assert_eq!((change("YOU_LEFT").jam, change("YOU_LEFT").news), (None, None));
        assert_eq!(change("YOU_WERE_KICKED").news, Some(JamNews::Kicked));
        assert_eq!(change("SESSION_DELETED").news, Some(JamNews::Ended));
        assert!(change("USER_LEFT").jam.is_some());
    }

    #[test]
    fn hears_only_what_guests_ask_for() {
        assert_eq!(guest_command("handling: 'endpoint: skip_next' from social-connect-7b"), Some("skip_next"));
        assert_eq!(guest_command("handling: 'endpoint: pause' from 0a1b"), None);
        assert_eq!(guest_command("handling next context"), None);
    }

    #[test]
    fn a_link_becomes_a_picture() {
        let code = get_qr_code(format!("{LINK}6aUOeCRYpNipAG6Lf3wNiF")).unwrap();
        assert!(code.size >= 21);
        // The upper left corner of every such picture is dark, and the ring around its middle light.
        assert!(code.path.starts_with("M0 0h1v1h-1z"));
        assert!(!code.path.contains("M1 1h"));
    }

    #[test]
    fn a_song_is_added_with_its_address() {
        assert_eq!(command("add", Some("spotify:track:a")).unwrap()["track"]["uri"], "spotify:track:a");
        assert_eq!(command("add", None), None);
        assert_eq!(command("format_disk", None), None);
        assert_eq!(command("next", None).unwrap()["endpoint"], "skip_next");
    }
}
