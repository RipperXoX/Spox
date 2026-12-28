//! Song requests from a Twitch chat. Spox reads the chat as a guest, without an account, and never
//! writes into it. A request waits until the user lets it into the queue.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_tungstenite::tungstenite::Message;

use super::requests::find_song;
use crate::commands::AppState;

const CHAT: &str = "wss://irc-ws.chat.twitch.tv:443";
const SETTING_TWITCH: &str = "twitch_requests";
const TWITCH_EVENT: &str = "spox://twitch";
/// The chat asks for a sign of life about every five minutes.
const SILENCE: Duration = Duration::from_secs(6 * 60);
const JOIN_WITHIN: Duration = Duration::from_secs(12);
const RETRY: Duration = Duration::from_secs(5);
const LONGEST_RETRY: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TwitchSettings {
    enabled: bool,
    channel: String,
    command: String,
    /// How many songs one person can ask for in an hour.
    per_person: usize,
}

impl Default for TwitchSettings {
    fn default() -> Self {
        Self { enabled: false, channel: String::new(), command: "!istek".to_string(), per_person: 2 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Connection {
    Off,
    Connecting,
    Listening,
    /// Twitch answers, but there is no such channel.
    NoChannel,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TwitchView {
    settings: TwitchSettings,
    connection: Connection,
}

pub struct TwitchChat {
    settings: Mutex<TwitchSettings>,
    connection: Mutex<Connection>,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl TwitchChat {
    pub fn new(saved: Option<String>) -> Self {
        let settings = saved.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
        Self {
            settings: Mutex::new(settings),
            connection: Mutex::new(Connection::Off),
            task: Mutex::default(),
        }
    }

    fn settings(&self) -> TwitchSettings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn view(&self) -> TwitchView {
        TwitchView {
            settings: self.settings(),
            connection: self.connection.lock().map_or(Connection::Off, |c| *c),
        }
    }

    /// Listens as the settings say. An older connection ends.
    pub fn start(&self, app: &AppHandle) {
        let Ok(mut task) = self.task.lock() else { return };
        if let Some(old) = task.take() {
            old.abort();
        }
        let settings = self.settings();
        let on = settings.enabled && !settings.channel.is_empty();
        self.set_connection(app, if on { Connection::Connecting } else { Connection::Off });
        if on {
            *task = Some(tauri::async_runtime::spawn(listen(app.clone(), settings)));
        }
    }

    fn set_connection(&self, app: &AppHandle, connection: Connection) {
        if let Ok(mut now) = self.connection.lock() {
            *now = connection;
        }
        let _ = app.emit(TWITCH_EVENT, self.view());
    }
}

#[derive(Debug, PartialEq)]
struct ChatMessage {
    user_id: String,
    user: String,
    text: String,
}

/// A line of the chat: `@tags :name!name@host PRIVMSG #channel :text`.
fn read_message(line: &str) -> Option<ChatMessage> {
    let (tags, rest) = line.strip_prefix('@')?.split_once(' ')?;
    let (name, rest) = rest.strip_prefix(':')?.split_once('!')?;
    let (_, rest) = rest.split_once(' ')?;
    let (_, text) = rest.strip_prefix("PRIVMSG ")?.split_once(" :")?;
    let tag = |key: &str| {
        let value = tags.split(';').find_map(|tag| tag.strip_prefix(key)?.strip_prefix('='));
        value.filter(|value| !value.is_empty())
    };
    Some(ChatMessage {
        user_id: tag("user-id").unwrap_or(name).to_string(),
        user: tag("display-name").unwrap_or(name).to_string(),
        text: text.to_string(),
    })
}

/// Turkish keyboards write the i of the command in four ways.
fn plain(word: &str) -> String {
    word.to_lowercase().chars().filter(|&c| c != '\u{307}').map(|c| if c == 'ı' { 'i' } else { c }).collect()
}

/// What was asked for, when the text begins with the command.
fn wanted<'a>(text: &'a str, command: &str) -> Option<&'a str> {
    let (first, rest) = text.trim().split_once(char::is_whitespace)?;
    // Chat programs add an invisible mark to a text that is sent twice.
    let rest = rest.trim_matches(|c: char| c.is_whitespace() || c == '\u{e0000}');
    (plain(first) == plain(command) && !rest.is_empty()).then_some(rest)
}

/// "https://www.twitch.tv/Name" and "@Name" are the channel "name".
fn channel_name(text: &str) -> String {
    let text = text.trim().trim_end_matches('/');
    let name = text.rsplit(['/', '#', '@']).next().unwrap_or(text);
    name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>().to_ascii_lowercase()
}

async fn take_request(app: AppHandle, message: ChatMessage, song: String, limit: usize) {
    let requests = &app.state::<AppState>().requests;
    // Before the search, so that nobody can make Spox search without end.
    if !requests.may_ask(&message.user_id, limit) {
        return;
    }
    if let Ok(Some(track)) = find_song(&app, &song).await {
        requests.add_from_chat(&app, &message.user_id, &message.user, track, limit);
    }
}

async fn listen(app: AppHandle, settings: TwitchSettings) {
    let mut wait = RETRY;
    loop {
        let since = Instant::now();
        let result = read_chat(&settings.channel, |event| match event {
            ChatEvent::Joined => app.state::<AppState>().twitch.set_connection(&app, Connection::Listening),
            ChatEvent::Message(message) => {
                if let Some(song) = wanted(&message.text, &settings.command).map(str::to_owned) {
                    let task = take_request(app.clone(), message, song, settings.per_person);
                    tauri::async_runtime::spawn(task);
                }
            }
        })
        .await;
        let connection = match result {
            Err(ChatError::NoChannel) => Connection::NoChannel,
            Err(ChatError::Lost(e)) => {
                log::warn!("twitch chat: {e}");
                Connection::Connecting
            }
            Ok(()) => Connection::Connecting,
        };
        app.state::<AppState>().twitch.set_connection(&app, connection);
        wait = if since.elapsed() > SILENCE { RETRY } else { (wait * 2).min(LONGEST_RETRY) };
        tokio::time::sleep(wait).await;
    }
}

enum ChatEvent {
    Joined,
    Message(ChatMessage),
}

#[derive(Debug)]
enum ChatError {
    NoChannel,
    Lost(String),
}

/// Reads until the connection ends.
async fn read_chat(channel: &str, mut on_event: impl FnMut(ChatEvent)) -> Result<(), ChatError> {
    let lost = |e: String| ChatError::Lost(e);
    let (mut socket, _) = tokio::time::timeout(JOIN_WITHIN, tokio_tungstenite::connect_async(CHAT))
        .await
        .map_err(|_| lost("no answer".to_string()))?
        .map_err(|e| lost(e.to_string()))?;
    // Names like this one are for reading as a guest.
    let hello = [
        "CAP REQ :twitch.tv/tags twitch.tv/commands".to_string(),
        format!("NICK justinfan{}", 10_000 + rand::random::<u32>() % 80_000),
        format!("JOIN #{channel}"),
    ];
    for line in hello {
        socket.send(Message::text(line)).await.map_err(|e| lost(e.to_string()))?;
    }
    let mut joined = false;
    loop {
        let limit = if joined { SILENCE } else { JOIN_WITHIN };
        let next = match tokio::time::timeout(limit, socket.next()).await {
            Err(_) if !joined => return Err(ChatError::NoChannel),
            Err(_) => return Err(lost("silent".to_string())),
            Ok(None) => return Ok(()),
            Ok(Some(message)) => message.map_err(|e| lost(e.to_string()))?,
        };
        let Message::Text(text) = next else { continue };
        for line in text.lines() {
            if let Some(token) = line.strip_prefix("PING") {
                socket.send(Message::text(format!("PONG{token}"))).await.map_err(|e| lost(e.to_string()))?;
            } else if line.contains(" ROOMSTATE #") && !joined {
                joined = true;
                on_event(ChatEvent::Joined);
            } else if line.ends_with(" RECONNECT") {
                return Ok(());
            } else if let Some(message) = read_message(line) {
                on_event(ChatEvent::Message(message));
            }
        }
    }
}

#[tauri::command]
pub fn get_twitch(state: State<'_, AppState>) -> TwitchView {
    state.twitch.view()
}

#[tauri::command]
pub fn set_twitch(app: AppHandle, state: State<'_, AppState>, settings: TwitchSettings) -> Result<TwitchView, String> {
    let command = settings.command.split_whitespace().next().unwrap_or("!istek");
    let settings = TwitchSettings {
        enabled: settings.enabled,
        channel: channel_name(&settings.channel),
        command: command.chars().take(30).collect(),
        per_person: settings.per_person.clamp(1, 20),
    };
    if settings.enabled && settings.channel.is_empty() {
        return Err("Önce Twitch kanalının adını yaz.".to_string());
    }
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    state.cache.set_setting(SETTING_TWITCH, &json).map_err(|e| e.to_string())?;
    *state.twitch.settings.lock().map_err(|e| e.to_string())? = settings;
    state.twitch.start(&app);
    Ok(state.twitch.view())
}

pub fn saved_settings(cache: &crate::cache::CacheStore) -> Option<String> {
    cache.get_setting(SETTING_TWITCH).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_who_wrote_what() {
        let line = "@badge-info=;color=#FF0000;display-name=Ada;mod=0;user-id=42;user-type= \
                    :ada!ada@ada.tmi.twitch.tv PRIVMSG #kanal :!istek Şarkı : adı";
        let read = read_message(line).unwrap();
        assert_eq!((read.user_id.as_str(), read.user.as_str()), ("42", "Ada"));
        assert_eq!(wanted(&read.text, "!istek"), Some("Şarkı : adı"));
        assert_eq!(read_message("PING :tmi.twitch.tv"), None);
        assert_eq!(read_message(":tmi.twitch.tv 001 justinfan1 :Welcome, GLHF!"), None);
    }

    #[test]
    fn knows_the_command_however_the_i_is_written() {
        for text in ["!istek a", "!İSTEK a", "!ISTEK a", "!ıstek  a "] {
            assert_eq!(wanted(text, "!istek"), Some("a"), "{text}");
        }
        assert_eq!(wanted("!istek", "!istek"), None);
        assert_eq!(wanted("!istek \u{e0000}", "!istek"), None);
        assert_eq!(wanted("bir !istek a", "!istek"), None);
        assert_eq!(wanted("!istekler a", "!istek"), None);
    }

    #[test]
    fn takes_the_channel_from_a_link() {
        assert_eq!(channel_name("https://www.twitch.tv/Kanal_1/"), "kanal_1");
        assert_eq!(channel_name("@Kanal"), "kanal");
        assert_eq!(channel_name("kanal\r\nJOIN #x"), "x");
        assert_eq!(channel_name("  "), "");
    }
}
