//! Discord, optional: the song on the profile of the user, and an open Jam that friends join from
//! there. The user turns on each for itself. Spox talks to the Discord on this computer through its
//! pipe and does nothing while there is none. The library for it only writes, and joining needs the
//! answers too.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use crate::commands::AppState;
use crate::i18n::tr;

/// Public Discord Application ID for Spox (can be overridden via SPOX_DISCORD_APP_ID at build time).
pub const APP_ID: &str = match option_env!("SPOX_DISCORD_APP_ID") {
    Some(id) => id,
    None => "1583620956705001607",
};
pub const SETTING_SONG: &str = "discord_rpc_enabled";
pub const SETTING_JAM: &str = "discord_jam_enabled";

/// Where the pictures of people on Discord are.
pub const PICTURE_HOST: &str = "cdn.discordapp.com";
const JOIN_EVENT: &str = "spox://discord-join";
const REQUESTS_EVENT: &str = "spox://discord-requests";
const LOOK_FOR_DISCORD_EVERY: Duration = Duration::from_secs(60);
const ANSWER_WAIT: Duration = Duration::from_secs(10);
const LISTENING: u8 = 2;
/// The way to join and how many are there stay hidden for somebody who listens.
const PLAYING: u8 = 0;
/// The list of members has room for one line. This makes it the one with the song.
const LINE_IN_LIST: u8 = 2;
const NAME_IN_LIST: u8 = 0;
/// Discord refuses longer texts.
const LONGEST_TEXT: usize = 128;
const LARGEST_FRAME: usize = 1 << 20;
/// The most people Spotify lets into a Jam.
const JAM_SEATS: usize = 32;

/// The first number of a frame.
mod op {
    pub const HANDSHAKE: u32 = 0;
    pub const MESSAGE: u32 = 1;
    pub const CLOSE: u32 = 2;
    pub const PING: u32 = 3;
    pub const PONG: u32 = 4;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    /// When it started and when it ends, in seconds since 1970.
    span: Option<(i64, i64)>,
}

impl Song {
    pub fn new(title: String, artist: String, album: String, cover_url: Option<String>, at_ms: u64, length_ms: u64) -> Self {
        let start = chrono::Utc::now().timestamp() - (at_ms / 1000) as i64;
        let span = (length_ms > 0).then(|| (start, start + (length_ms / 1000) as i64));
        Self { title, artist, album, cover_url, span }
    }
}

/// An open Jam that others can be let into.
#[derive(Debug, Clone, PartialEq)]
pub struct Party {
    pub id: String,
    pub people: usize,
    /// The key in the link of the Jam.
    pub token: String,
}

/// What the user lets others see.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Shows {
    pub song: bool,
    pub jam: bool,
}

impl Shows {
    fn any(self) -> bool {
        self.song || self.jam
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Wanted {
    shows: Shows,
    song: Option<Song>,
    party: Option<Party>,
    /// What the host plays, while the user is a guest.
    jam_song: Option<Song>,
}

/// Somebody on Discord who asks to join the Jam.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinRequest {
    id: String,
    name: String,
    image_url: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Heard {
    /// The user pressed join on Discord. This is the key of the Jam.
    Join(String),
    Asked(JoinRequest),
}

pub struct DiscordRpcManager {
    wanted: watch::Sender<Wanted>,
    /// The person and whether they may join.
    answers: mpsc::UnboundedSender<(String, bool)>,
    to_send: Mutex<Option<mpsc::UnboundedReceiver<(String, bool)>>>,
    join: Mutex<Option<String>>,
    requests: Mutex<Vec<JoinRequest>>,
    /// How many came in since the first of them asked.
    came: AtomicUsize,
}

fn open<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

impl Default for DiscordRpcManager {
    fn default() -> Self {
        let (answers, to_send) = mpsc::unbounded_channel();
        Self {
            wanted: watch::Sender::default(),
            answers,
            to_send: Mutex::new(Some(to_send)),
            join: Mutex::default(),
            requests: Mutex::default(),
            came: AtomicUsize::default(),
        }
    }
}

impl DiscordRpcManager {
    pub fn set_shows(&self, shows: Shows) {
        self.change(|wanted| wanted.shows = shows);
    }

    pub fn show_song(&self, song: Option<Song>) {
        self.change(|wanted| wanted.song = song);
    }

    pub fn show_jam_song(&self, song: Option<Song>) {
        self.change(|wanted| wanted.jam_song = song);
    }

    pub fn shows_jam(&self) -> bool {
        self.wanted.borrow().shows.jam
    }

    /// True when those who asked to join do not wait for it any more: the Jam is another one or over,
    /// or they are in. Discord has its own button to invite them and does not tell when it is used,
    /// so a second invitation would go out from here.
    fn show_party(&self, party: Option<Party>) -> bool {
        let of = |party: &Option<Party>| party.as_ref().map(|party| (party.id.clone(), party.people));
        let (before, now) = (of(&self.wanted.borrow().party), of(&party));
        self.change(|wanted| wanted.party = party);
        let mut requests = open(&self.requests);
        let answered = match (before, now) {
            (Some((before, were)), Some((now, are))) if before == now => {
                let new = are.saturating_sub(were);
                self.came.fetch_add(new, Ordering::Relaxed) + new >= requests.len()
            }
            _ => true,
        };
        answered && !std::mem::take(&mut *requests).is_empty()
    }

    fn note_request(&self, request: JoinRequest) -> Vec<JoinRequest> {
        let mut requests = open(&self.requests);
        requests.retain(|known| known.id != request.id);
        if requests.is_empty() {
            self.came.store(0, Ordering::Relaxed);
        }
        requests.push(request);
        requests.clone()
    }

    fn change(&self, how: impl FnOnce(&mut Wanted)) {
        self.wanted.send_if_modified(|wanted| {
            let before = wanted.clone();
            how(wanted);
            *wanted != before
        });
    }
}

/// Tells Discord about the Jam the user is in, or that there is none.
pub fn show_party(app: &AppHandle, party: Option<Party>) {
    if let Some(state) = app.try_state::<AppState>() {
        if state.discord.show_party(party) {
            let _ = app.emit(REQUESTS_EVENT, Vec::<JoinRequest>::new());
        }
    }
}

/// Discord takes texts of 2 to 128 letters.
fn fitting(text: &str) -> String {
    let text = text.trim();
    match text.chars().count() {
        0 => "Spox".to_string(),
        1 => format!("{text} "),
        length if length <= LONGEST_TEXT => text.to_string(),
        _ => format!("{}...", text.chars().take(LONGEST_TEXT - 3).collect::<String>()),
    }
}

/// What the profile shows, or null for nothing.
fn activity(wanted: &Wanted) -> Value {
    let party = wanted.party.as_ref().filter(|party| wanted.shows.jam && is_key(&party.token));
    let song = match party {
        // A guest hears the song on the device of the host. Letting others in shows what they come to.
        Some(_) => wanted.jam_song.as_ref().or(wanted.song.as_ref()),
        None => wanted.song.as_ref().filter(|_| wanted.shows.song),
    };
    let mut activity = match (party, song) {
        (Some(party), song) => {
            let title = song.map_or("Spox Jam".to_string(), |song| match song.artist.trim() {
                "" => song.title.clone(),
                artist => format!("{} • {artist}", song.title),
            });
            json!({
                // For a game the list of members shows the name, whatever line is asked for.
                "name": fitting(&title),
                "status_display_type": NAME_IN_LIST,
                "type": PLAYING,
                "details": "Spox Jam",
                "state": tr("Katılmaya açık"),
                "party": { "id": fitting(&party.id), "size": [party.people.clamp(1, JAM_SEATS), JAM_SEATS] },
                "secrets": { "join": party.token },
            })
        }
        (None, Some(song)) => {
            let names: Vec<&str> = [song.artist.trim(), song.album.trim()].into_iter().filter(|n| !n.is_empty()).collect();
            let below = if names.is_empty() { tr("Spox ile dinliyor").to_string() } else { names.join(" • ") };
            json!({
                "type": LISTENING,
                "status_display_type": LINE_IN_LIST,
                "details": fitting(&song.title),
                "state": fitting(&below),
            })
        }
        (None, None) => return Value::Null,
    };
    if let Some(song) = song {
        if let Some((start, end)) = song.span {
            activity["timestamps"] = json!({ "start": start, "end": end });
        }
        if let Some(cover) = song.cover_url.as_ref().filter(|url| url.starts_with("https://")) {
            activity["assets"] = json!({ "large_image": cover });
            if !song.album.trim().is_empty() {
                activity["assets"]["large_text"] = json!(fitting(&song.album));
            }
        }
    }
    activity
}

/// The key of a Jam goes into a link, and it may come from a stranger.
fn is_key(token: &str) -> bool {
    (2..=LONGEST_TEXT).contains(&token.len())
        && token.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
}

fn is_user_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

fn hear(message: &Value) -> Option<Heard> {
    let data = &message["data"];
    match message["evt"].as_str()? {
        "ACTIVITY_JOIN" => data["secret"].as_str().filter(|token| is_key(token)).map(|token| Heard::Join(token.to_string())),
        "ACTIVITY_JOIN_REQUEST" => {
            let user = &data["user"];
            let text = |name: &str| user[name].as_str().map(str::trim).filter(|text| !text.is_empty());
            let id = text("id").filter(|id| is_user_id(id))?;
            let picture = text("avatar").filter(|hash| hash.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            Some(Heard::Asked(JoinRequest {
                id: id.to_string(),
                name: text("global_name").or_else(|| text("username"))?.chars().take(64).collect(),
                image_url: Some(match picture {
                    Some(hash) => format!("https://{PICTURE_HOST}/avatars/{id}/{hash}.png?size=64"),
                    // One of the six that Discord itself gives to those without a picture.
                    None => format!("https://{PICTURE_HOST}/embed/avatars/{}.png", (id.parse::<u64>().unwrap_or(0) >> 22) % 6),
                }),
            }))
        }
        "ERROR" => {
            log::warn!("discord: {} refused: {}", message["cmd"].as_str().unwrap_or("?"), data["message"].as_str().unwrap_or("?"));
            None
        }
        _ => None,
    }
}

/// A frame is a kind, a length and JSON. `None` until all of it is there.
fn take_frame(read: &mut Vec<u8>) -> io::Result<Option<(u32, Value)>> {
    let number = |at: usize| read.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(kind), Some(length)) = (number(0), number(4)) else { return Ok(None) };
    let end = 8 + length as usize;
    if end > LARGEST_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if read.len() < end {
        return Ok(None);
    }
    let body = serde_json::from_slice(&read[8..end]).unwrap_or_default();
    read.drain(..end);
    Ok(Some((kind, body)))
}

async fn send(pipe: &mut (impl AsyncWrite + Unpin), kind: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(kind.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    pipe.write_all(&frame).await?;
    pipe.flush().await
}

async fn ask(pipe: &mut (impl AsyncWrite + Unpin), mut message: Value) -> io::Result<()> {
    message["nonce"] = json!(format!("{:032x}", rand::random::<u128>()));
    send(pipe, op::MESSAGE, &message).await
}

/// Talks to Discord until it closes or the user does not want it any more.
async fn talk(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    wanted: &mut watch::Receiver<Wanted>,
    answers: &mut mpsc::UnboundedReceiver<(String, bool)>,
    heard: impl Fn(Heard),
) -> io::Result<()> {
    let mut read = Vec::new();
    send(pipe, op::HANDSHAKE, &json!({ "v": 1, "client_id": APP_ID })).await?;
    let greeting = async {
        loop {
            if let Some(frame) = take_frame(&mut read)? {
                return Ok::<_, io::Error>(frame);
            }
            if pipe.read_buf(&mut read).await? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    };
    let (kind, _) = tokio::time::timeout(ANSWER_WAIT, greeting).await??;
    if kind == op::CLOSE {
        return Err(io::ErrorKind::ConnectionRefused.into());
    }
    for event in ["ACTIVITY_JOIN", "ACTIVITY_JOIN_REQUEST"] {
        ask(pipe, json!({ "cmd": "SUBSCRIBE", "evt": event })).await?;
    }

    let mut shown = Value::Null;
    loop {
        let now = wanted.borrow_and_update().clone();
        if !now.shows.any() {
            return send(pipe, op::CLOSE, &json!({})).await;
        }
        let next = activity(&now);
        if next != shown {
            let args = json!({ "pid": std::process::id(), "activity": next });
            ask(pipe, json!({ "cmd": "SET_ACTIVITY", "args": args })).await?;
            shown = next;
        }
        tokio::select! {
            changed = wanted.changed() => changed.map_err(io::Error::other)?,
            Some((user, may)) = answers.recv() => {
                let cmd = if may { "SEND_ACTIVITY_JOIN_INVITE" } else { "CLOSE_ACTIVITY_REQUEST" };
                ask(pipe, json!({ "cmd": cmd, "args": { "user_id": user } })).await?;
            }
            count = pipe.read_buf(&mut read) => {
                if count? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                while let Some((kind, body)) = take_frame(&mut read)? {
                    match kind {
                        op::PING => send(pipe, op::PONG, &body).await?,
                        op::CLOSE => return Err(io::ErrorKind::ConnectionAborted.into()),
                        _ => {
                            if let Some(news) = hear(&body) {
                                heard(news);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
async fn connect() -> Option<tokio::net::windows::named_pipe::NamedPipeClient> {
    (0..10).find_map(|n| {
        tokio::net::windows::named_pipe::ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()
    })
}

#[cfg(unix)]
async fn connect() -> Option<tokio::net::UnixStream> {
    let folders = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].into_iter().filter_map(std::env::var_os);
    for folder in folders.chain(["/tmp".into()]) {
        for n in 0..10 {
            let path = std::path::Path::new(&folder).join(format!("discord-ipc-{n}"));
            if let Ok(stream) = tokio::net::UnixStream::connect(path).await {
                return Some(stream);
            }
        }
    }
    None
}

/// Runs as long as Spox does.
pub async fn keep_connected(app: AppHandle) {
    let manager = app.state::<AppState>().discord.clone();
    let Some(mut answers) = open(&manager.to_send).take() else { return };
    let mut wanted = manager.wanted.subscribe();
    loop {
        if wanted.wait_for(|wanted| wanted.shows.any()).await.is_err() {
            return;
        }
        if let Some(mut pipe) = connect().await {
            // An answer to a request that an earlier connection got means nothing to this one.
            while answers.try_recv().is_ok() {}
            if let Err(e) = talk(&mut pipe, &mut wanted, &mut answers, |news| tell(&app, news)).await {
                log::debug!("discord went away: {e}");
            }
        }
        // It may start later. The next song looks for it as well.
        let _ = tokio::time::timeout(LOOK_FOR_DISCORD_EVERY, wanted.changed()).await;
    }
}

fn tell(app: &AppHandle, news: Heard) {
    let manager = &app.state::<AppState>().discord;
    match news {
        Heard::Join(token) => {
            *open(&manager.join) = Some(token);
            let app = app.clone();
            // A window that has to open first asks for it on its own.
            std::thread::spawn(move || {
                let _ = crate::system::open_or_focus_main_window(&app);
                let _ = app.emit(JOIN_EVENT, ());
            });
        }
        Heard::Asked(request) => {
            let _ = app.emit(REQUESTS_EVENT, manager.note_request(request));
        }
    }
}

/// The key of the Jam the user pressed join for on Discord, once Spox can join it.
#[tauri::command]
pub async fn take_discord_join(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let Some(token) = open(&state.discord.join).take() else { return Ok(None) };
    // Discord may have opened Spox just now.
    state.audio.wait_until_running(Duration::from_secs(60)).await;
    Ok(Some(token))
}

#[tauri::command]
pub fn get_discord_requests(state: State<'_, AppState>) -> Vec<JoinRequest> {
    open(&state.discord.requests).clone()
}

#[tauri::command]
pub fn answer_discord_request(app: AppHandle, state: State<'_, AppState>, user_id: String, may_join: bool) {
    let mut requests = open(&state.discord.requests);
    let before = requests.len();
    requests.retain(|request| request.id != user_id);
    if requests.len() < before {
        let _ = state.discord.answers.send((user_id, may_join));
        let _ = app.emit(REQUESTS_EVENT, requests.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Shows = Shows { song: true, jam: true };

    fn song() -> Song {
        Song::new("Bul Beni".into(), "Işıl".into(), "Gece".into(), Some("https://i.scdn.co/image/a".into()), 61_000, 200_000)
    }

    fn party() -> Party {
        Party { id: "jam1".into(), people: 2, token: "key-1".into() }
    }

    #[test]
    fn shows_the_song() {
        let shown = activity(&Wanted { shows: BOTH, song: Some(song()), ..Default::default() });
        assert_eq!(shown["details"], "Bul Beni");
        assert_eq!(shown["state"], "Işıl • Gece");
        assert_eq!(shown["type"], 2);
        assert_eq!(shown["timestamps"]["end"].as_i64().unwrap() - shown["timestamps"]["start"].as_i64().unwrap(), 200);
        assert_eq!(shown["assets"]["large_text"], "Gece");
        assert!(shown.get("party").is_none() && shown.get("secrets").is_none());
        assert_eq!(activity(&Wanted { shows: BOTH, ..Default::default() }), Value::Null);
    }

    #[test]
    fn a_jam_can_be_joined_also_while_nothing_plays() {
        for song in [Some(song()), None] {
            let shown = activity(&Wanted { shows: BOTH, song, party: Some(party()), jam_song: None });
            assert_eq!(shown["party"], json!({ "id": "jam1", "size": [2, 32] }));
            assert_eq!(shown["secrets"], json!({ "join": "key-1" }));
            assert_eq!(shown["type"], 0);
        }
    }

    #[test]
    fn a_jam_shows_what_plays_in_it() {
        let jam_only = Shows { song: false, jam: true };
        let host = Wanted { shows: jam_only, song: Some(song()), party: Some(party()), jam_song: None };
        let shown = activity(&host);
        assert_eq!((&shown["name"], &shown["status_display_type"]), (&json!("Bul Beni • Işıl"), &json!(0)));
        assert_eq!(shown["details"], "Spox Jam");
        assert_eq!(shown["state"], "Katılmaya açık");
        assert_eq!(shown["assets"]["large_image"], "https://i.scdn.co/image/a");
        let theirs = Song { title: "Closer".into(), ..song() };
        assert_eq!(activity(&Wanted { jam_song: Some(theirs), ..host.clone() })["name"], "Closer • Işıl");
        assert_eq!(activity(&Wanted { song: None, ..host.clone() })["name"], "Spox Jam");
        // Without a Jam the song stays private, and with only the song nobody is let in.
        assert_eq!(activity(&Wanted { party: None, ..host.clone() }), Value::Null);
        let song = activity(&Wanted { shows: Shows { song: true, jam: false }, ..host });
        assert_eq!((&song["details"], &song["type"]), (&json!("Bul Beni"), &json!(2)));
        assert!(!song.to_string().contains("key-1") && song.get("party").is_none());
    }

    #[test]
    fn nobody_is_asked_about_twice() {
        let discord = DiscordRpcManager::default();
        let asks = |id: &str| JoinRequest { id: id.into(), name: id.into(), image_url: None };
        let with = |people: usize| Some(Party { people, ..party() });
        discord.show_party(with(1));
        discord.note_request(asks("1"));
        assert!(!discord.show_party(with(1)), "still waits");
        assert!(discord.show_party(with(2)), "came in with the button of Discord");
        assert_eq!(discord.note_request(asks("2")).len(), 1);
        discord.note_request(asks("3"));
        assert!(!discord.show_party(with(3)), "one of the two");
        assert!(discord.show_party(with(4)));
        discord.note_request(asks("4"));
        assert!(discord.show_party(None), "the Jam is over");
        assert!(open(&discord.requests).is_empty());
    }

    #[test]
    fn texts_fit() {
        assert_eq!(fitting(" "), "Spox");
        assert_eq!(fitting("I"), "I ");
        assert_eq!(fitting(&"ş".repeat(128)).chars().count(), 128);
        assert_eq!(fitting(&"ş".repeat(300)).chars().count(), 128);
    }

    #[test]
    fn hears_who_joins_and_who_asks() {
        let join = |secret: &str| hear(&json!({ "cmd": "DISPATCH", "evt": "ACTIVITY_JOIN", "data": { "secret": secret } }));
        assert_eq!(join("aB3-_x"), Some(Heard::Join("aB3-_x".into())));
        assert_eq!(join("../../me?x=1"), None);
        let asked = hear(&json!({ "evt": "ACTIVITY_JOIN_REQUEST", "data": { "user": {
            "id": "53908232506183680", "username": "mason", "global_name": "Mason", "avatar": "a_bab1" } } }));
        assert_eq!(asked, Some(Heard::Asked(JoinRequest {
            id: "53908232506183680".into(),
            name: "Mason".into(),
            image_url: Some("https://cdn.discordapp.com/avatars/53908232506183680/a_bab1.png?size=64".into()),
        })));
        let plain = hear(&json!({ "evt": "ACTIVITY_JOIN_REQUEST", "data": { "user": {
            "id": "53908232506183680", "username": "mason", "avatar": null } } }));
        let Some(Heard::Asked(plain)) = plain else { panic!("not heard") };
        assert_eq!(plain.image_url.as_deref(), Some("https://cdn.discordapp.com/embed/avatars/2.png"));
        assert_eq!(hear(&json!({ "cmd": "SET_ACTIVITY", "evt": null, "data": {} })), None);
    }

    /// The next message Spox wrote.
    async fn next(discord: &mut tokio::io::DuplexStream, read: &mut Vec<u8>) -> (u32, Value) {
        loop {
            if let Some(frame) = take_frame(read).unwrap() {
                return frame;
            }
            assert_ne!(discord.read_buf(read).await.unwrap(), 0);
        }
    }

    #[tokio::test]
    async fn talks_with_discord() {
        let (mut spox, mut discord) = tokio::io::duplex(4096);
        let manager = DiscordRpcManager::default();
        manager.set_shows(BOTH);
        manager.show_song(Some(song()));
        let mut wanted = manager.wanted.subscribe();
        let mut answers = open(&manager.to_send).take().unwrap();
        let (tell, mut told) = mpsc::unbounded_channel();
        let talking = tokio::spawn(async move {
            talk(&mut spox, &mut wanted, &mut answers, |news| tell.send(news).unwrap()).await
        });

        let mut read = Vec::new();
        assert_eq!(next(&mut discord, &mut read).await, (op::HANDSHAKE, json!({ "v": 1, "client_id": APP_ID })));
        send(&mut discord, op::MESSAGE, &json!({ "cmd": "DISPATCH", "evt": "READY" })).await.unwrap();
        for event in ["ACTIVITY_JOIN", "ACTIVITY_JOIN_REQUEST"] {
            let (_, message) = next(&mut discord, &mut read).await;
            assert_eq!((&message["cmd"], &message["evt"]), (&json!("SUBSCRIBE"), &json!(event)));
        }
        let (_, message) = next(&mut discord, &mut read).await;
        assert_eq!(message["args"]["activity"]["details"], "Bul Beni");

        manager.show_party(Some(party()));
        let (_, message) = next(&mut discord, &mut read).await;
        assert_eq!(message["args"]["activity"]["secrets"]["join"], "key-1");

        // One frame in two parts, and a ping behind it.
        let join = json!({ "evt": "ACTIVITY_JOIN", "data": { "secret": "other" } }).to_string();
        let mut frame = [op::MESSAGE.to_le_bytes(), (join.len() as u32).to_le_bytes()].concat();
        frame.extend(join.as_bytes());
        discord.write_all(&frame[..11]).await.unwrap();
        tokio::task::yield_now().await;
        discord.write_all(&frame[11..]).await.unwrap();
        send(&mut discord, op::PING, &json!({ "a": 1 })).await.unwrap();
        assert_eq!(told.recv().await, Some(Heard::Join("other".into())));
        assert_eq!(next(&mut discord, &mut read).await, (op::PONG, json!({ "a": 1 })));

        manager.answers.send(("7".into(), true)).unwrap();
        let (_, message) = next(&mut discord, &mut read).await;
        assert_eq!((&message["cmd"], &message["args"]["user_id"]), (&json!("SEND_ACTIVITY_JOIN_INVITE"), &json!("7")));

        manager.set_shows(Shows::default());
        assert_eq!(next(&mut discord, &mut read).await.0, op::CLOSE);
        assert!(talking.await.unwrap().is_ok());
    }
}
