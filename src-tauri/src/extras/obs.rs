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
}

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
}

impl ObsOverlayManager {
    pub fn new(initial_enabled: bool, options: String) -> Self {
        Self {
            port: DEFAULT_OBS_PORT,
            now_playing: Arc::new(Mutex::new(ObsNowPlaying::default())),
            server: Mutex::new(None),
            enabled: Mutex::new(initial_enabled),
            options: Arc::new(Mutex::new(options)),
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
                        tauri::async_runtime::spawn(async move {
                            handle_connection(&mut socket, np, lyrics, options).await;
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

async fn send_json(socket: &mut tokio::net::TcpStream, answer: &impl Serialize) {
    let body = serde_json::to_string(answer).unwrap_or_else(|_| "{}".to_string());
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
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
    let route = path.split('?').next().unwrap_or("/");

    match route {
        "/api/now-playing" => {
            let snap = current_song(&now_playing, &lyrics.audio).await;
            let options = options.lock().map(|g| g.clone()).unwrap_or_default();
            send_json(socket, &NowPlayingAnswer { song: snap, options }).await;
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

const OBS_WIDGET_HTML: &str = include_str!("obs_widget.html");

/// The options come back in every answer of the server, so only a short query string is taken.
fn is_query(options: &str) -> bool {
    options.len() <= 400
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
        for bad in ["a=<b>", "a=%3C", "a=\"b\"", &"a".repeat(401)] {
            assert!(obs.set_options(bad).is_err(), "{bad}");
        }
        assert_eq!(obs.status().options, "style=card&theme=none&hidePaused=1");
    }
}
