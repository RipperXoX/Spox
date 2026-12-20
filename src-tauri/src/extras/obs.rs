//! Ultra-lightweight local HTTP server for OBS Studio Browser Source integration.
//!
//! Serves a transparent, zero-dependency, live-updating Now Playing widget at
//! `http://127.0.0.1:<port>/obs` and a JSON API at `http://127.0.0.1:<port>/api/now-playing`.
//! Uses `tokio::net::TcpListener` directly (zero extra crates, < 0.2 MB RAM).

use crate::audio::LocalAudioEngine;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

pub const SETTING_OBS_ENABLED: &str = "obs_overlay_enabled_v1";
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsOverlayStatus {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub base_url: String,
}

struct ServerHandle {
    shutdown_tx: watch::Sender<bool>,
}

pub struct ObsOverlayManager {
    port: u16,
    now_playing: Arc<Mutex<ObsNowPlaying>>,
    server: Mutex<Option<ServerHandle>>,
    enabled: Mutex<bool>,
}

impl ObsOverlayManager {
    pub fn new(initial_enabled: bool) -> Self {
        Self {
            port: DEFAULT_OBS_PORT,
            now_playing: Arc::new(Mutex::new(ObsNowPlaying::default())),
            server: Mutex::new(None),
            enabled: Mutex::new(initial_enabled),
        }
    }

    pub fn update_now_playing(&self, snapshot: ObsNowPlaying) {
        if let Ok(mut guard) = self.now_playing.lock() {
            *guard = snapshot;
        }
    }

    pub fn status(&self) -> ObsOverlayStatus {
        let enabled = self.enabled.lock().map(|g| *g).unwrap_or(false);
        let running = self.server.lock().map(|g| g.is_some()).unwrap_or(false);
        ObsOverlayStatus {
            enabled,
            running,
            port: self.port,
            base_url: format!("http://127.0.0.1:{}", self.port),
        }
    }

    pub fn set_enabled(&self, enable: bool, audio: Arc<LocalAudioEngine>) -> Result<ObsOverlayStatus, String> {
        if let Ok(mut g) = self.enabled.lock() {
            *g = enable;
        }
        if enable {
            self.start(audio)?;
        } else {
            self.stop();
        }
        Ok(self.status())
    }

    pub fn start(&self, audio: Arc<LocalAudioEngine>) -> Result<(), String> {
        let mut srv_guard = self.server.lock().map_err(|e| e.to_string())?;
        if srv_guard.is_some() {
            return Ok(());
        }

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let port = self.port;
        let now_playing = Arc::clone(&self.now_playing);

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
                        let aud = Arc::clone(&audio);
                        tauri::async_runtime::spawn(async move {
                            handle_connection(&mut socket, np, aud).await;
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

async fn handle_connection(
    socket: &mut tokio::net::TcpStream,
    now_playing: Arc<Mutex<ObsNowPlaying>>,
    audio: Arc<LocalAudioEngine>,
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
            let mut snap = now_playing
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();

            // Prefer live millisecond-accurate local audio engine state when active
            let local = audio.status().await;
            if let Some(track) = local.current_track {
                snap.is_playing = local.is_playing;
                snap.title = Some(track.name);
                snap.artist = Some(track.artists.join(", "));
                snap.album = Some(track.album_name);
                snap.cover_url = track.album_image_url;
                snap.progress_ms = u64::from(local.position_ms);
                snap.duration_ms = track.duration_ms;
            }

            let body = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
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

const OBS_WIDGET_HTML: &str = r##"<!DOCTYPE html>
<html lang="tr">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>Spox OBS Widget</title>
<style>
  :root {
    --accent: #38d9e8;
    --accent-soft: #5eead4;
  }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: 100%;
    height: 100%;
    background: transparent !important;
    overflow: hidden;
    font-family: 'Segoe UI', -apple-system, BlinkMacSystemFont, Inter, sans-serif;
    -webkit-font-smoothing: antialiased;
    color: #f2f4f8;
  }
  .stage {
    padding: 10px;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
  }
  .widget {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 13px;
    width: fit-content;
    min-width: 280px;
    max-width: 360px;
    padding: 11px 18px 11px 11px;
    border-radius: 18px;
    background: rgba(18, 20, 25, 0.88);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.48), inset 0 0 0 1px rgba(255, 255, 255, 0.09);
    opacity: 0;
    transform: translateY(10px) scale(0.98);
    transition: opacity 420ms cubic-bezier(0.22, 1, 0.36, 1), transform 420ms cubic-bezier(0.22, 1, 0.36, 1);
    overflow: hidden;
  }
  .widget.visible {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
  .widget.paused {
    opacity: 0.62;
  }
  .widget.hidden-paused {
    opacity: 0;
    transform: translateY(8px) scale(0.97);
  }
  .glow {
    position: absolute;
    inset: -30px;
    background-size: cover;
    background-position: center;
    filter: blur(36px) saturate(1.4);
    opacity: 0.22;
    z-index: 0;
    pointer-events: none;
    transition: background-image 600ms ease;
  }
  .cover-wrap {
    position: relative;
    z-index: 1;
    width: 74px;
    height: 74px;
    flex-shrink: 0;
    border-radius: 13px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.06);
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.4);
  }
  .cover {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: opacity 350ms ease;
  }
  .eq-badge {
    position: absolute;
    right: 6px;
    bottom: 6px;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 16px;
    padding: 3px 5px;
    border-radius: 6px;
    background: rgba(12, 14, 18, 0.78);
    backdrop-filter: blur(6px);
  }
  .eq-badge span {
    width: 2.5px;
    border-radius: 99px;
    background: var(--accent);
    animation: eqBounce 0.9s ease-in-out infinite alternate;
  }
  .eq-badge span:nth-child(1) { height: 5px; animation-delay: 0ms; }
  .eq-badge span:nth-child(2) { height: 10px; animation-delay: 180ms; }
  .eq-badge span:nth-child(3) { height: 7px; animation-delay: 340ms; }
  .widget.paused .eq-badge span {
    animation-play-state: paused;
    height: 3px !important;
    opacity: 0.45;
  }
  @keyframes eqBounce {
    0% { height: 3px; }
    100% { height: 10px; }
  }
  .meta {
    position: relative;
    z-index: 1;
    min-width: 175px;
    max-width: 245px;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .title {
    font-size: 17.5px;
    font-weight: 700;
    letter-spacing: -0.015em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: #f6f8fc;
    text-shadow: 0 1px 8px rgba(0, 0, 0, 0.35);
  }
  .artist {
    font-size: 13.5px;
    font-weight: 500;
    color: rgba(226, 232, 240, 0.78);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bar-row {
    margin-top: 7px;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
  }
  .bar-track {
    flex: 1;
    height: 4.5px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    overflow: hidden;
  }
  .bar-fill {
    height: 100%;
    width: 0%;
    border-radius: 999px;
    background: linear-gradient(90deg, var(--accent), var(--accent-soft));
    transition: width 320ms linear;
  }
  .time {
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
    color: rgba(226, 232, 240, 0.62);
    flex-shrink: 0;
  }

  /* Compact Style */
  body.style-compact .widget {
    min-width: 230px;
    max-width: 320px;
    padding: 8px 15px 10px 8px;
    border-radius: 14px;
    gap: 11px;
  }
  body.style-compact .meta { min-width: 145px; max-width: 225px; }
  body.style-compact .cover-wrap {
    width: 48px;
    height: 48px;
    border-radius: 10px;
  }
  body.style-compact .eq-badge { display: none; }
  body.style-compact .title { font-size: 14.5px; }
  body.style-compact .artist { font-size: 12px; }
  body.style-compact .bar-row { margin-top: 5px; }
  body.style-compact .time { display: none; }

  /* Minimal Style (No background box, pure floating art + crisp text) */
  body.style-minimal .widget {
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
    padding: 4px;
    gap: 12px;
  }
  body.style-minimal .glow { display: none; }
  body.style-minimal .cover-wrap {
    width: 60px;
    height: 60px;
    border-radius: 12px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.65);
  }
  body.style-minimal .title {
    font-size: 18px;
    text-shadow: 0 2px 12px rgba(0, 0, 0, 0.9), 0 1px 3px rgba(0, 0, 0, 0.95);
  }
  body.style-minimal .artist {
    font-size: 13.5px;
    color: rgba(255, 255, 255, 0.88);
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.9);
  }
  body.style-minimal .bar-track {
    background: rgba(255, 255, 255, 0.22);
    box-shadow: 0 1px 6px rgba(0, 0, 0, 0.7);
  }
  body.style-minimal .time {
    color: rgba(255, 255, 255, 0.85);
    text-shadow: 0 1px 6px rgba(0, 0, 0, 0.9);
  }
</style>
</head>
<body>
  <div class="stage">
    <div id="widget" class="widget">
      <div id="glow" class="glow"></div>
      <div class="cover-wrap">
        <img id="cover" class="cover" alt="" />
        <div class="eq-badge"><span></span><span></span><span></span></div>
      </div>
      <div class="meta">
        <div id="title" class="title">Spox</div>
        <div id="artist" class="artist">Parça bekleniyor...</div>
        <div class="bar-row">
          <div class="bar-track"><div id="barFill" class="bar-fill"></div></div>
          <div id="time" class="time">0:00</div>
        </div>
      </div>
    </div>
  </div>
<script>
  const params = new URLSearchParams(window.location.search);
  const style = params.get("style") || "card";
  const hidePaused = params.get("hidePaused") === "1";
  const accent = params.get("accent");
  if (style === "compact") document.body.classList.add("style-compact");
  if (style === "minimal") document.body.classList.add("style-minimal");
  if (accent && /^[0-9a-fA-F]{6}$/.test(accent)) {
    document.documentElement.style.setProperty("--accent", "#" + accent);
    document.documentElement.style.setProperty("--accent-soft", "#" + accent);
  }

  const elWidget = document.getElementById("widget");
  const elGlow = document.getElementById("glow");
  const elCover = document.getElementById("cover");
  const elTitle = document.getElementById("title");
  const elArtist = document.getElementById("artist");
  const elBarFill = document.getElementById("barFill");
  const elTime = document.getElementById("time");

  let state = { isPlaying: false, progressMs: 0, durationMs: 0, coverUrl: null, title: null };
  let lastSyncAt = performance.now();

  function fmt(ms) {
    const s = Math.max(0, Math.floor(ms / 1000));
    return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
  }

  function renderProgress() {
    if (!state.durationMs) return;
    const elapsed = state.isPlaying ? (performance.now() - lastSyncAt) : 0;
    const cur = Math.min(state.durationMs, state.progressMs + elapsed);
    const pct = Math.min(100, Math.max(0, (cur / state.durationMs) * 100));
    elBarFill.style.width = pct.toFixed(2) + "%";
    elTime.textContent = fmt(cur) + " / " + fmt(state.durationMs);
  }

  async function poll() {
    try {
      const res = await fetch("/api/now-playing", { cache: "no-store" });
      if (!res.ok) return;
      const data = await res.json();
      lastSyncAt = performance.now();

      if (!data.title) {
        elWidget.classList.remove("visible");
        state = { isPlaying: false, progressMs: 0, durationMs: 0, coverUrl: null, title: null };
        return;
      }

      if (data.title !== state.title) {
        elTitle.textContent = data.title;
        elArtist.textContent = data.artist || "";
      }
      if (data.coverUrl && data.coverUrl.startsWith("https://") && data.coverUrl !== state.coverUrl) {
        const safeUrl = data.coverUrl.replace(/['"()\\\r\n]/g, "");
        elCover.src = safeUrl;
        elGlow.style.backgroundImage = "url('" + safeUrl + "')";
      }

      state = data;
      elWidget.classList.add("visible");
      elWidget.classList.toggle("paused", !data.isPlaying);
      elWidget.classList.toggle("hidden-paused", hidePaused && !data.isPlaying);
      renderProgress();
    } catch (_) {
      // Spox closed or temporarily busy
    }
  }

  poll();
  setInterval(poll, 1200);
  setInterval(renderProgress, 250);
</script>
</body>
</html>
"##;
