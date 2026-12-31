//! Ultra-lightweight local HTTP server for OBS Studio Browser Source integration.
//!
//! Serves a transparent, zero-dependency, live-updating Now Playing widget at
//! `http://127.0.0.1:<port>/obs` and a JSON API at `http://127.0.0.1:<port>/api/now-playing` and
//! `/api/lyrics`.
//! Uses `tokio::net::TcpListener` directly (zero extra crates, < 0.2 MB RAM).

use super::lyrics::{LyricsFinder, Song};
use crate::audio::LocalAudioEngine;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

pub const SETTING_OBS_ENABLED: &str = "obs_overlay_enabled_v1";
pub const SETTING_OBS_OPTIONS: &str = "obs_widget_options_v1";
pub const DEFAULT_OBS_PORT: u16 = 17492;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsNowPlaying {
    pub is_playing: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub progress_ms: u64,
    pub duration_ms: u64,
}

#[derive(Serialize)]
struct NowPlayingAnswer {
    #[serde(flatten)]
    song: ObsNowPlaying,
    options: String,
    /// OBS keeps a page open for days. When this changes, the page loads itself again.
    version: &'static str,
}

/// The card as OBS shows it now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsBox {
    pub width: u32,
    pub height: u32,
    /// How much of the wanted size the box leaves the card, in percent.
    pub fit: u32,
    /// A page from before the update, which tells nothing about its box.
    pub outdated: bool,
}

/// The card asks about once a second, so after this time it is gone.
const BOX_GONE_AFTER: Duration = Duration::from_secs(5);

type SeenBox = Mutex<Option<(ObsBox, Instant)>>;

/// The title tells the card whether the lines still are those of the song it shows.
#[derive(Serialize)]
struct LyricsAnswer {
    title: String,
    lines: Vec<super::lyrics::LyricLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsOverlayStatus {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub base_url: String,
    /// How the card looks, as a query string.
    pub options: String,
    pub shown_in: Option<ObsBox>,
}

struct ServerHandle {
    shutdown_tx: watch::Sender<bool>,
}

pub struct ObsOverlayManager {
    port: u16,
    now_playing: Arc<Mutex<ObsNowPlaying>>,
    server: Mutex<Option<ServerHandle>>,
    enabled: Mutex<bool>,
    options: Arc<Mutex<String>>,
    seen: Arc<SeenBox>,
}

impl ObsOverlayManager {
    pub fn new(initial_enabled: bool, options: String) -> Self {
        Self {
            port: DEFAULT_OBS_PORT,
            now_playing: Arc::new(Mutex::new(ObsNowPlaying::default())),
            server: Mutex::new(None),
            enabled: Mutex::new(initial_enabled),
            options: Arc::new(Mutex::new(options)),
            seen: Arc::default(),
        }
    }

    pub fn update_now_playing(&self, snapshot: ObsNowPlaying) {
        if let Ok(mut guard) = self.now_playing.lock() {
            *guard = snapshot;
        }
    }

    pub async fn current_song(&self, audio: &LocalAudioEngine) -> ObsNowPlaying {
        current_song(&self.now_playing, audio).await
    }

    pub fn status(&self) -> ObsOverlayStatus {
        let enabled = self.enabled.lock().map(|g| *g).unwrap_or(false);
        let running = self.server.lock().map(|g| g.is_some()).unwrap_or(false);
        ObsOverlayStatus {
            enabled,
            running,
            port: self.port,
            base_url: format!("http://127.0.0.1:{}", self.port),
            options: self.options.lock().map(|g| g.clone()).unwrap_or_default(),
            shown_in: self.seen.lock().ok().and_then(|seen| match &*seen {
                Some((shown, at)) if at.elapsed() < BOX_GONE_AFTER => Some(shown.clone()),
                _ => None,
            }),
        }
    }

    /// OBS shows the change with its next question, without a new link.
    pub fn set_options(&self, options: &str) -> Result<(), String> {
        if !is_query(options) {
            return Err("Geçersiz kart ayarı".to_string());
        }
        *self.options.lock().map_err(|e| e.to_string())? = options.to_string();
        Ok(())
    }

    pub fn set_enabled(&self, enable: bool, lyrics: LyricsFinder) -> Result<ObsOverlayStatus, String> {
        if let Ok(mut g) = self.enabled.lock() {
            *g = enable;
        }
        if enable {
            self.start(lyrics)?;
        } else {
            self.stop();
        }
        Ok(self.status())
    }

    pub fn start(&self, lyrics: LyricsFinder) -> Result<(), String> {
        let mut srv_guard = self.server.lock().map_err(|e| e.to_string())?;
        if srv_guard.is_some() {
            return Ok(());
        }

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let port = self.port;
        let now_playing = Arc::clone(&self.now_playing);
        let options = Arc::clone(&self.options);
        let seen = Arc::clone(&self.seen);

        tauri::async_runtime::spawn(async move {
            let addr = format!("127.0.0.1:{port}");
            let Ok(listener) = TcpListener::bind(&addr).await else {
                return;
            };

            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accept_res = listener.accept() => {
                        let Ok((mut socket, _)) = accept_res else {
                            continue;
                        };
                        let np = Arc::clone(&now_playing);
                        let lyrics = lyrics.clone();
                        let options = Arc::clone(&options);
                        let seen = Arc::clone(&seen);
                        tauri::async_runtime::spawn(async move {
                            handle_connection(&mut socket, np, lyrics, options, seen).await;
                        });
                    }
                }
            }
        });

        *srv_guard = Some(ServerHandle { shutdown_tx });
        Ok(())
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.server.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.shutdown_tx.send(true);
            }
        }
    }
}

/// Without a header that lets other pages read it, a website in the user's browser cannot find out
/// what plays. The card itself comes from this server.
async fn send_json(socket: &mut tokio::net::TcpStream, answer: &impl Serialize) {
    let body = serde_json::to_string(answer).unwrap_or_else(|_| "{}".to_string());
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = socket.write_all(resp.as_bytes()).await;
}

/// What the page last told, or what the local engine plays, which is exact to the millisecond.
async fn current_song(told: &Mutex<ObsNowPlaying>, audio: &LocalAudioEngine) -> ObsNowPlaying {
    let local = audio.status().await;
    match local.current_track {
        Some(track) => ObsNowPlaying {
            is_playing: local.is_playing,
            title: Some(track.name),
            artist: Some(track.artists.join(", ")),
            album: Some(track.album_name),
            cover_url: track.album_image_url,
            progress_ms: u64::from(local.position_ms),
            duration_ms: track.duration_ms,
        },
        None => told.lock().map(|g| g.clone()).unwrap_or_default(),
    }
}

async fn handle_connection(
    socket: &mut tokio::net::TcpStream,
    now_playing: Arc<Mutex<ObsNowPlaying>>,
    lyrics: LyricsFinder,
    options: Arc<Mutex<String>>,
    seen: Arc<SeenBox>,
) {
    let mut buf = [0u8; 2048];
    let Ok(Ok(n)) = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        socket.read(&mut buf),
    )
    .await
    else {
        return;
    };
    if n == 0 {
        return;
    }

    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
    let route = if is_for_this_computer(&req) { path.split('?').next().unwrap_or("/") } else { "" };

    match route {
        "/api/now-playing" => {
            if let Some(shown) = box_of(&req) {
                remember_box(&seen, shown, Instant::now());
            }
            let snap = current_song(&now_playing, &lyrics.audio).await;
            let options = options.lock().map(|g| g.clone()).unwrap_or_default();
            send_json(socket, &NowPlayingAnswer { song: snap, options, version: env!("CARGO_PKG_VERSION") }).await;
        }
        // Asked once for each song, and only by a card that shows lyrics.
        "/api/lyrics" => {
            let song = match lyrics.audio.status().await.current_track {
                Some(track) => Song::from(&track),
                None => {
                    let shown = now_playing.lock().map(|g| g.clone()).unwrap_or_default();
                    Song {
                        id: None,
                        name: shown.title.unwrap_or_default(),
                        artist: shown.artist.unwrap_or_default(),
                        album: shown.album.unwrap_or_default(),
                        duration_ms: shown.duration_ms,
                    }
                }
            };
            let found = lyrics.find(&song).await;
            send_json(socket, &LyricsAnswer { title: song.name, lines: found.synced }).await;
        }
        "/" | "/obs" | "/obs/" => {
            let body = OBS_WIDGET_HTML;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
        }
        _ => {
            let body = "Not Found";
            let resp = format!(
                "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
        }
    }
}

/// A website can let its own name lead to this computer, and the browser then takes the answers for
/// those of the website. The name it asked for gives that away.
fn is_for_this_computer(request: &str) -> bool {
    let host = request.lines().skip(1).take_while(|line| !line.is_empty()).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then(|| value.trim())
    });
    host.is_some_and(|host| matches!(host.split(':').next(), Some("127.0.0.1" | "localhost")))
}

/// OBS adds its name to the browser's, so a page from before the update is known too.
fn box_of(request: &str) -> Option<ObsBox> {
    let path = request.lines().next()?.split_whitespace().nth(1)?;
    let query = path.split_once('?').map_or("", |(_, query)| query);
    let value = |name: &str| {
        query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| value)
    };
    let number = |name: &str| value(name).and_then(|v| v.parse::<u32>().ok());
    let from_obs = value("obs") == Some("1")
        || request
            .lines()
            .any(|line| line.to_ascii_lowercase().starts_with("user-agent:") && line.contains(" OBS/"));
    if !from_obs {
        return None;
    }
    Some(match (number("w"), number("h"), number("fit")) {
        (Some(width), Some(height), Some(fit)) => ObsBox { width, height, fit: fit.min(100), outdated: false },
        _ => ObsBox { width: 0, height: 0, fit: 0, outdated: true },
    })
}

/// With the card in several scenes, the one that needs attention counts.
fn remember_box(seen: &SeenBox, shown: ObsBox, now: Instant) {
    let Ok(mut seen) = seen.lock() else { return };
    if let Some((last, at)) = &*seen {
        if last.fit < shown.fit && now.duration_since(*at) < Duration::from_secs(3) {
            return;
        }
    }
    *seen = Some((shown, now));
}

pub const OBS_WIDGET_HTML: &str = include_str!("obs_widget.html");

/// The options come back in every answer of the server, so only a short query string is taken.
fn is_query(options: &str) -> bool {
    options.len() <= 800
        && options.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'=' | b'&' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_plain_options() {
        let obs = ObsOverlayManager::new(false, String::new());
        assert!(obs.set_options("style=card&theme=none&hidePaused=1").is_ok());
        assert_eq!(obs.status().options, "style=card&theme=none&hidePaused=1");
        for bad in ["a=<b>", "a=%3C", "a=\"b\"", &"a".repeat(801)] {
            assert!(obs.set_options(bad).is_err(), "{bad}");
        }
        assert_eq!(obs.status().options, "style=card&theme=none&hidePaused=1");
    }

    #[test]
    fn answers_only_under_the_names_of_this_computer() {
        let asked = |host: &str| is_for_this_computer(&format!("GET /api/now-playing HTTP/1.1\r\n{host}\r\n\r\n"));
        assert!(asked("Host: 127.0.0.1:17492"));
        assert!(asked("host: localhost:17492"));
        for other in ["Host: example.com:17492", "Host: 127.0.0.1.example.com", "Accept: */*", "X: 1\r\n\r\nHost: localhost"] {
            assert!(!asked(other), "{other}");
        }
    }

    #[test]
    fn knows_the_card_in_obs() {
        let asked = |path: &str, agent: &str| {
            box_of(&format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: {agent}\r\n\r\n"))
        };
        let browser = "Mozilla/5.0 Chrome/127.0.0.0 Safari/537.36";
        let obs = "Mozilla/5.0 Chrome/127.0.0.0 OBS/31.0.0 Safari/537.36";
        let small = Some(ObsBox { width: 380, height: 128, fit: 60, outdated: false });
        assert_eq!(asked("/api/now-playing?w=380&h=128&fit=60", obs), small);
        assert_eq!(asked("/api/now-playing?w=380&h=128&fit=60&obs=1", browser), small);
        assert!(asked("/api/now-playing", obs).unwrap().outdated);
        assert_eq!(asked("/api/now-playing?w=380&h=128&fit=60", browser), None);
    }

    #[test]
    fn the_box_that_is_too_small_counts() {
        let seen = SeenBox::default();
        let start = Instant::now();
        let shown = |fit| ObsBox { width: 1, height: 1, fit, outdated: false };
        let after = |seconds, fit| {
            remember_box(&seen, shown(fit), start + Duration::from_secs(seconds));
            seen.lock().unwrap().as_ref().unwrap().0.fit
        };
        assert_eq!(after(0, 60), 60);
        assert_eq!(after(1, 100), 60);
        assert_eq!(after(4, 100), 100);
        assert_eq!(after(5, 60), 60);
    }
}
