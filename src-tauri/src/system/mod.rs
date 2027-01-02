//! Desktop & power integration:
//! - Eco Tray Mode (destroys WebView on close so librespot keeps playing at ~15-25 MB RAM)
//! - Native system tray menu with transport controls
//! - Windows battery/AC power detection via kernel32 GetSystemPowerStatus
//! - OS Media Controls (Windows SMTC / macOS Now Playing / Linux MPRIS) via souvlaki
//! - Playback buttons below the window preview on the Windows taskbar
//! - Frameless always-on-top Mini Player window
//! - Customizable global shortcuts

pub mod alarm;
pub mod cli;
pub mod discord_link;
pub mod game;
#[cfg(target_os = "macos")]
mod macos;
pub mod shortcuts;
#[cfg(any(windows, test))]
pub mod sight;
pub mod sleep_timer;
#[cfg(target_os = "windows")]
mod taskbar;
pub mod wallpaper;

use serde::Serialize;
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use cli::VolumeChange;

pub const SETTING_ECO_TRAY: &str = "eco_tray_enabled";
pub const POWER_CHANGED_EVENT: &str = "spox://power-changed";
pub const MEDIA_KEY_EVENT: &str = "spox://media-key";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerStatusPayload {
    pub on_battery: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaKeyPayload {
    pub action: String,
}

pub struct SystemManager {
    eco_tray_enabled: AtomicBool,
    web_sdk_playing: AtomicBool,
    /// The main window was closed to the tray but lives on, because it plays the DRM audio.
    hidden_for_web_sdk: AtomicBool,
    quitting: AtomicBool,
    media_controls: Mutex<Option<MediaControls>>,
}

impl SystemManager {
    pub fn new(eco_tray_initial: bool) -> Self {
        Self {
            eco_tray_enabled: AtomicBool::new(eco_tray_initial),
            web_sdk_playing: AtomicBool::new(false),
            hidden_for_web_sdk: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
            media_controls: Mutex::new(None),
        }
    }

    pub fn is_eco_tray_enabled(&self) -> bool {
        self.eco_tray_enabled.load(Ordering::Relaxed)
    }

    pub fn set_eco_tray_enabled(&self, enabled: bool) {
        self.eco_tray_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_web_sdk_playing(&self) -> bool {
        self.web_sdk_playing.load(Ordering::Relaxed)
    }

    pub fn set_hidden_for_web_sdk(&self, hidden: bool) {
        self.hidden_for_web_sdk.store(hidden, Ordering::Relaxed);
    }

    pub fn set_web_sdk_state(&self, app: &AppHandle, loaded: bool, playing: bool) {
        self.web_sdk_playing.store(playing, Ordering::Relaxed);
        // The player closed itself after a long pause, so nothing needs the hidden window.
        if !loaded && self.hidden_for_web_sdk.swap(false, Ordering::Relaxed) {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.destroy();
            }
        }
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::Relaxed)
    }

    pub fn mark_quitting(&self) {
        self.quitting.store(true, Ordering::Relaxed);
    }

    pub fn attach_media_controls(
        &self,
        app: AppHandle,
        window: &WebviewWindow,
    ) {
        #[cfg(target_os = "windows")]
        taskbar::attach(&app, window);

        #[cfg(target_os = "windows")]
        let hwnd = window
            .hwnd()
            .ok()
            .map(|h| h.0);

        #[cfg(not(target_os = "windows"))]
        let hwnd = {
            let _ = window;
            None
        };

        // The controls belong to the app here, not to a window. Attaching them again would add a
        // second handler, and every media key would act twice.
        #[cfg(target_os = "macos")]
        if self.media_controls.lock().is_ok_and(|guard| guard.is_some()) {
            return;
        }

        let config = PlatformConfig {
            dbus_name: "dev.ripperxox.spox",
            display_name: "Spox",
            hwnd,
        };

        let Ok(mut controls) = MediaControls::new(config) else {
            return;
        };

        let app_clone = app.clone();
        let attach_result = controls.attach(move |event: MediaControlEvent| {
            let action = match event {
                MediaControlEvent::Play => "play",
                MediaControlEvent::Pause => "pause",
                MediaControlEvent::Toggle => "toggle",
                MediaControlEvent::Next => "next",
                MediaControlEvent::Previous => "previous",
                MediaControlEvent::Stop => "pause",
                _ => return,
            };

            let app_for_task = app_clone.clone();
            tauri::async_runtime::spawn(async move {
                dispatch_playback_action(&app_for_task, action).await;
            });
        });

        if attach_result.is_ok() {
            if let Ok(mut guard) = self.media_controls.lock() {
                *guard = Some(controls);
            }
        }
    }

    pub fn update_os_media(
        &self,
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        cover_url: Option<&str>,
        duration_ms: Option<u64>,
        is_playing: bool,
    ) {
        #[cfg(target_os = "windows")]
        {
            taskbar::show_playback(title.is_some(), is_playing);
            taskbar::show_song(title, artist);
        }

        let Ok(mut guard) = self.media_controls.lock() else {
            return;
        };
        let Some(controls) = guard.as_mut() else {
            return;
        };

        if title.is_none() {
            let _ = controls.set_metadata(MediaMetadata::default());
            let _ = controls.set_playback(MediaPlayback::Stopped);
            return;
        }

        let _ = controls.set_metadata(MediaMetadata {
            title,
            artist,
            album,
            cover_url,
            duration: duration_ms.map(Duration::from_millis),
        });

        let playback = if is_playing {
            MediaPlayback::Playing { progress: None }
        } else {
            MediaPlayback::Paused { progress: None }
        };
        let _ = controls.set_playback(playback);
    }
}

/// Detects whether the machine is currently running on battery power (AC disconnected).
#[cfg(target_os = "windows")]
pub fn is_on_battery() -> bool {
    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    }

    let mut status = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 0,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: u32::MAX,
        battery_full_life_time: u32::MAX,
    };

    // SAFETY: `status` is a valid, stack-allocated SystemPowerStatus matching Win32 layout.
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    ok != 0 && status.ac_line_status == 0
}

#[cfg(target_os = "macos")]
pub use macos::{get_autostart_enabled, is_on_battery, set_autostart_enabled};

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn is_on_battery() -> bool {
    false
}

#[derive(Debug, Clone, PartialEq)]
struct NowPlaying {
    title: String,
    artist: String,
    album: String,
    cover_url: Option<String>,
    duration_ms: Option<u64>,
    is_playing: bool,
}

impl NowPlaying {
    /// Reads the events of the local engine and of Soloist.
    fn from_event(event: &serde_json::Value) -> Option<Self> {
        let status = &event["status"];
        let track = &status["currentTrack"];
        if track.is_object() {
            let artists = track["artists"].as_array().into_iter().flatten();
            return Some(Self {
                title: track["name"].as_str()?.to_string(),
                artist: join(artists.map(|a| a.as_str())),
                album: track["albumName"].as_str().unwrap_or_default().to_string(),
                cover_url: track["albumImageUrl"].as_str().map(String::from),
                duration_ms: track["durationMs"].as_u64(),
                is_playing: status["isPlaying"].as_bool()?,
            });
        }
        if event["type"] != "playback_state" || event["is_active"] != true {
            return None;
        }
        let song = &event["item"]["decorations"];
        let album = &song["parent"]["entity"]["decorations"]["identity"]["name"];
        let creators = song["creators"].as_array().into_iter().flatten();
        let covers = song["visual_identity"]["cover"].as_array().into_iter().flatten();
        Some(Self {
            title: song["identity"]["name"].as_str()?.to_string(),
            artist: join(creators.map(|c| c["entity"]["decorations"]["identity"]["name"].as_str())),
            album: album.as_str().unwrap_or_default().to_string(),
            cover_url: covers.last().and_then(|c| c["url"].as_str()).map(String::from),
            duration_ms: song["playback"]["duration_ms"].as_u64(),
            is_playing: matches!(status.as_str(), Some("playing" | "buffering")),
        })
    }
}

fn join<'a>(names: impl Iterator<Item = Option<&'a str>>) -> String {
    names.flatten().collect::<Vec<_>>().join(", ")
}

/// Keeps the media display and keys of the system right while the window is closed. While it is
/// open, the page does that. Without this, a second press of the play key pauses again.
pub fn follow_playback_in_tray(app: &AppHandle) {
    for event in ["spox://local-player", crate::soloist::EVENT] {
        let handle = app.clone();
        let shown = Mutex::new(None);
        app.listen_any(event, move |event| {
            let Ok(mut shown) = shown.lock() else {
                return;
            };
            if handle.get_webview_window("main").is_some() {
                *shown = None;
                return;
            }
            let playing = serde_json::from_str(event.payload())
                .ok()
                .and_then(|event| NowPlaying::from_event(&event));
            let Some(playing) = playing.filter(|playing| shown.as_ref() != Some(playing)) else {
                return;
            };
            handle.state::<crate::commands::AppState>().system.update_os_media(
                Some(&playing.title),
                Some(&playing.artist),
                Some(&playing.album),
                playing.cover_url.as_deref(),
                playing.duration_ms,
                playing.is_playing,
            );
            *shown = Some(playing);
        });
    }
}

/// Periodically checks power source every 30s and emits `spox://power-changed` only on change.
pub fn spawn_power_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last = is_on_battery();
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.tick().await; // skip immediate tick
        loop {
            interval.tick().await;
            let current = is_on_battery();
            if current != last {
                last = current;
                let _ = app.emit(
                    POWER_CHANGED_EVENT,
                    PowerStatusPayload {
                        on_battery: current,
                    },
                );
            }
        }
    });
}

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let item = |id: &str, text: &'static str| {
        MenuItem::with_id(app, id, crate::i18n::tr(text), true, None::<&str>)
    };
    Menu::with_items(
        app,
        &[
            &item("tray_show", "Spox'u Aç")?,
            &item("tray_mini", "Mini Oynatıcı")?,
            &PredefinedMenuItem::separator(app)?,
            &item("tray_play_pause", "Oynat / Duraklat")?,
            &item("tray_next", "Sonraki Parça")?,
            &item("tray_prev", "Önceki Parça")?,
            &PredefinedMenuItem::separator(app)?,
            &item("tray_quit", "Çıkış")?,
        ],
    )
}

/// After another language was chosen.
pub fn translate_tray(app: &AppHandle) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("spox-tray") {
        tray.set_menu(Some(tray_menu(app)?))?;
    }
    Ok(())
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut builder = TrayIconBuilder::with_id("spox-tray")
        .menu(&menu)
        .tooltip("Spox")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.state::<crate::commands::AppState>();
            match event.id().as_ref() {
                "tray_show" => {
                    let app_handle = app.clone();
                    std::thread::spawn(move || {
                        let _ = open_or_focus_main_window(&app_handle);
                    });
                }
                "tray_mini" => {
                    let app_handle = app.clone();
                    std::thread::spawn(move || {
                        let _ = toggle_mini_player(&app_handle);
                    });
                }
                "tray_play_pause" => {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        dispatch_playback_action(&app_handle, "toggle").await;
                    });
                }
                "tray_next" => {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        dispatch_playback_action(&app_handle, "next").await;
                    });
                }
                "tray_prev" => {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        dispatch_playback_action(&app_handle, "previous").await;
                    });
                }
                "tray_quit" => {
                    state.system.mark_quitting();
                    let audio = Arc::clone(&state.audio);
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        audio.shutdown().await;
                        app_handle.exit(0);
                    });
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle().clone();
                std::thread::spawn(move || {
                    let _ = open_or_focus_main_window(&app_handle);
                });
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

static WINDOW_OP_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Executes a playback action cleanly in ONE place (local engine when active, remote Web API otherwise).
pub async fn dispatch_playback_action(app: &AppHandle, action: &str) {
    let state = app.state::<crate::commands::AppState>();
    let skips = match action {
        "next" => "skip_next",
        "previous" => "skip_prev",
        _ => "",
    };
    if state.audio.tell_jam_instead(skips, &serde_json::Map::new()).await.is_some() {
        return;
    }
    if state.soloist.is_active() {
        state.soloist.media_key(action).await;
        return;
    }
    if state.audio.is_active_playback().await {
        match action {
            "play" => {
                let _ = state.audio.resume_or_reload().await;
            }
            "pause" => {
                let _ = state.audio.pause().await;
            }
            "toggle" => {
                if state.audio.status().await.is_playing {
                    let _ = state.audio.pause().await;
                } else {
                    let _ = state.audio.resume_or_reload().await;
                }
            }
            "next" => {
                let _ = state.audio.next().await;
            }
            "previous" => {
                let _ = state.audio.prev().await;
            }
            _ => {}
        }
        return;
    }

    // Applies to the song waiting for the connection to come back.
    let handled = match action {
        "play" => state.audio.control_pending(Some(true)).await,
        "pause" => state.audio.control_pending(Some(false)).await,
        "toggle" => state.audio.control_pending(None).await,
        _ => state.audio.has_pending_song(),
    };
    if handled {
        return;
    }

    if app.get_webview_window("main").is_some() {
        let _ = app.emit(
            MEDIA_KEY_EVENT,
            MediaKeyPayload {
                action: action.to_string(),
            },
        );
    } else {
        dispatch_remote_media_action(app, action).await;
    }
}

/// What the volume goes back to after muting without a page.
static VOLUME_BEFORE_MUTE: AtomicU8 = AtomicU8::new(50);

/// Sets the volume. The page knows how for every engine. Without a page the engines in Rust are left.
pub async fn change_volume(app: &AppHandle, change: VolumeChange) {
    if app.get_webview_window("main").is_some() {
        let action = match change {
            VolumeChange::To(volume) => format!("volume:{volume}"),
            VolumeChange::By(by) => format!("volume_by:{by}"),
        };
        let _ = app.emit(MEDIA_KEY_EVENT, MediaKeyPayload { action });
        return;
    }
    let state = app.state::<crate::commands::AppState>();
    let result = if state.soloist.is_active() {
        state.soloist.set_volume(change.from(state.soloist.volume())).await
    } else {
        let now = state.audio.status().await.volume_percent;
        state.audio.set_volume(change.from(now)).await.map_err(|e| e.to_string())
    };
    if let Err(e) = result {
        log::warn!("volume from a shortcut: {e}");
    }
}

async fn volume_after_mute(state: &crate::commands::AppState) -> VolumeChange {
    let now = if state.soloist.is_active() {
        state.soloist.volume()
    } else {
        state.audio.status().await.volume_percent
    };
    if now == 0 {
        return VolumeChange::To(VOLUME_BEFORE_MUTE.load(Ordering::Relaxed));
    }
    VOLUME_BEFORE_MUTE.store(now, Ordering::Relaxed);
    VolumeChange::To(0)
}

/// Changes the volume or likes the song. The page knows how for every engine. Without a page only
/// the engines in Rust are left.
pub async fn change_from_anywhere(app: &AppHandle, action: &str) {
    if app.get_webview_window("main").is_some() {
        let _ = app.emit(MEDIA_KEY_EVENT, MediaKeyPayload { action: action.to_string() });
        return;
    }
    let state = app.state::<crate::commands::AppState>();
    match action {
        "volume_up" => change_volume(app, VolumeChange::By(5)).await,
        "volume_down" => change_volume(app, VolumeChange::By(-5)).await,
        "mute" => {
            let change = volume_after_mute(&state).await;
            change_volume(app, change).await;
        }
        _ => {
            let status = state.audio.status().await;
            let Some(id) = status
                .current_track_uri
                .as_deref()
                .and_then(|uri| uri.strip_prefix("spotify:track:"))
                .map(str::to_owned)
            else {
                return;
            };
            if let Err(e) = crate::commands::library::set_tracks_liked(state, vec![id], true).await {
                log::warn!("like from a shortcut: {e}");
            }
        }
    }
}

async fn dispatch_remote_media_action(app: &AppHandle, action: &str) {
    let state = app.state::<crate::commands::AppState>();
    match action {
        "play" => {
            let _ = crate::commands::playback::resume_playback(app, &state, None, None).await;
        }
        "pause" => {
            if state.audio.spclient_device_command(None, "pause", None).await.is_err() {
                let _ = state.spotify.pause(None).await;
            }
        }
        "toggle" => {
            let playing = match state.audio.spclient_get_cluster_playback_and_queue().await {
                Ok((playback, _)) => playback.is_some_and(|pb| pb.is_playing),
                Err(_) => matches!(
                    state.spotify.get_playback_state().await,
                    Ok(Some(pb)) if pb.is_playing
                ),
            };
            if !playing {
                let _ = crate::commands::playback::resume_playback(app, &state, None, None).await;
            } else if state.audio.spclient_device_command(None, "pause", None).await.is_err() {
                let _ = state.spotify.pause(None).await;
            }
        }
        "next" => {
            if state.audio.spclient_device_command(None, "next", None).await.is_err()
                && !state.audio.wake_and_skip(true).await
            {
                let _ = state.spotify.next_track(None).await;
            }
        }
        "previous"
            if state
                .audio
                .spclient_device_command(None, "prev", None)
                .await
                .is_err()
                && !state.audio.wake_and_skip(false).await =>
        {
            let _ = state.spotify.previous_track(None).await;
        }
        _ => {}
    }
}

#[cfg(target_os = "windows")]
const WEBVIEW2_LEAN_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints,MediaRouter --disable-sync --autoplay-policy=no-user-gesture-required --js-flags=--max-old-space-size=128,--expose-gc";

/// Restores the main window if open, or recreates it fresh after Eco Tray Mode destroyed the WebView.
/// Must be called off the main Win32 UI thread on Windows to avoid WebView2 creation deadlock.
pub fn open_or_focus_main_window(app: &AppHandle) -> tauri::Result<()> {
    let _guard = WINDOW_OP_LOCK.lock().ok();
    app.state::<crate::commands::AppState>()
        .system
        .set_hidden_for_web_sdk(false);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Spox")
        .inner_size(1180.0, 760.0)
        .min_inner_size(720.0, 500.0)
        .decorations(false)
        .background_color(tauri::window::Color(21, 22, 25, 255))
        .center()
        .resizable(true);

    #[cfg(target_os = "windows")]
    {
        // Without its own handler for dropped files the page can use drag and drop.
        builder = builder
            .additional_browser_args(WEBVIEW2_LEAN_ARGS)
            .disable_drag_drop_handler();
    }

    // Same window as in `tauri.macos.conf.json`.
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .decorations(true)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(tauri::LogicalPosition::new(16.0, 24.0));
    }

    let win = builder.build()?;

    let state = app.state::<crate::commands::AppState>();
    state
        .system
        .attach_media_controls(app.clone(), &win);

    Ok(())
}

/// Toggles the frameless, resizable, always-on-top Mini Player window.
/// Must be called off the main Win32 UI thread on Windows to avoid WebView2 creation deadlock.
pub fn toggle_mini_player(app: &AppHandle) -> tauri::Result<bool> {
    let _guard = WINDOW_OP_LOCK.lock().ok();
    if let Some(win) = app.get_webview_window("mini") {
        let _ = win.close();
        return Ok(false);
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        "mini",
        WebviewUrl::App("index.html?view=mini".into()),
    )
    .title("Spox Mini")
    .inner_size(360.0, 104.0)
    .min_inner_size(270.0, 84.0)
    .max_inner_size(680.0, 560.0)
    .resizable(true)
    .decorations(false)
    .background_color(tauri::window::Color(21, 22, 25, 255))
    .always_on_top(true)
    .skip_taskbar(true);

    #[cfg(target_os = "windows")]
    {
        builder = builder.additional_browser_args(WEBVIEW2_LEAN_ARGS);
    }

    // Lets a click work right away while another app is in front.
    #[cfg(target_os = "macos")]
    {
        builder = builder.accept_first_mouse(true);
    }

    let _win = builder.build()?;

    Ok(true)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsage {
    pub core_ram_mb: f64,
    pub ui_ram_mb: f64,
    pub total_ram_mb: f64,
    pub process_count: u32,
    pub on_battery: bool,
    pub power_label: String,
}

/// Measures live RAM usage of Spox's Rust core (`spox.exe`) plus all its WebView2 child processes
/// in < 1 ms using Win32 Toolhelp + PSAPI (zero external crates, zero subprocess overhead).
pub fn get_resource_usage() -> ResourceUsage {
    let on_battery = is_on_battery();
    let (core_bytes, ui_bytes, count) = measure_process_tree_bytes();
    let core_mb = (core_bytes as f64) / (1024.0 * 1024.0);
    let ui_mb = (ui_bytes as f64) / (1024.0 * 1024.0);
    let total_mb = core_mb + ui_mb;
    let power_label = if on_battery {
        crate::i18n::tr("Pil Modu • Çok Düşük Güç").to_string()
    } else if total_mb < 180.0 {
        crate::i18n::tr("Çok Düşük Tüketim").to_string()
    } else if total_mb < 280.0 {
        crate::i18n::tr("Düşük Tüketim").to_string()
    } else {
        crate::i18n::tr("Orta Tüketim (Uzun Liste)").to_string()
    };

    ResourceUsage {
        core_ram_mb: (core_mb * 10.0).round() / 10.0,
        ui_ram_mb: (ui_mb * 10.0).round() / 10.0,
        total_ram_mb: (total_mb * 10.0).round() / 10.0,
        process_count: count,
        on_battery,
        power_label,
    }
}

#[cfg(target_os = "windows")]
fn measure_process_tree_bytes() -> (u64, u64, u32) {
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    struct ProcessMemoryCountersEx2 {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
        private_working_set_size: usize,
        shared_commit_usage: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> *mut c_void;
        fn Process32FirstW(hSnapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(hSnapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> *mut c_void;
        fn CloseHandle(hObject: *mut c_void) -> i32;
        fn K32GetProcessMemoryInfo(
            Process: *mut c_void,
            ppsmemCounters: *mut ProcessMemoryCountersEx2,
            cb: u32,
        ) -> i32;
    }

    let self_pid = std::process::id();
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return (0, 0, 1);
        }

        let mut entry = ProcessEntry32W {
            dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0; 260],
        };

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                children_by_parent
                    .entry(entry.th32_parent_process_id)
                    .or_default()
                    .push(entry.th32_process_id);
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);

        // BFS from self_pid to collect all Spox-owned descendant processes (WebView2 tree).
        let mut visited = HashSet::new();
        let mut stack = vec![self_pid];
        visited.insert(self_pid);
        let mut ui_pids = Vec::new();
        while let Some(pid) = stack.pop() {
            if let Some(kids) = children_by_parent.get(&pid) {
                for &kid in kids {
                    if visited.insert(kid) {
                        ui_pids.push(kid);
                        stack.push(kid);
                    }
                }
            }
        }

        let query_private = |pid: u32| -> u64 {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return 0;
            }
            let mut counters = ProcessMemoryCountersEx2 {
                cb: std::mem::size_of::<ProcessMemoryCountersEx2>() as u32,
                page_fault_count: 0,
                peak_working_set_size: 0,
                working_set_size: 0,
                quota_peak_paged_pool_usage: 0,
                quota_paged_pool_usage: 0,
                quota_peak_non_paged_pool_usage: 0,
                quota_non_paged_pool_usage: 0,
                pagefile_usage: 0,
                peak_pagefile_usage: 0,
                private_usage: 0,
                private_working_set_size: 0,
                shared_commit_usage: 0,
            };
            let ok = K32GetProcessMemoryInfo(handle, &mut counters, counters.cb);
            CloseHandle(handle);
            if ok != 0 {
                // Exact Private Working Set — matches Windows Task Manager's "Bellek" column 1:1.
                if counters.private_working_set_size > 0 {
                    counters.private_working_set_size as u64
                } else {
                    (counters.working_set_size as u64).min(counters.private_usage as u64)
                }
            } else {
                0
            }
        };

        let core_bytes = query_private(self_pid);
        let mut ui_bytes = 0u64;
        for pid in &ui_pids {
            ui_bytes = ui_bytes.saturating_add(query_private(*pid));
        }

        (core_bytes, ui_bytes, 1 + ui_pids.len() as u32)
    }
}

#[cfg(target_os = "macos")]
fn measure_process_tree_bytes() -> (u64, u64, u32) {
    (macos::core_memory_bytes(), 0, 1)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn measure_process_tree_bytes() -> (u64, u64, u32) {
    (0, 0, 1)
}

/// `low` makes the browser behind the page give back what it can. This also ends the DRM process
/// of a player that was closed, which otherwise stays for up to a minute.
#[cfg(target_os = "windows")]
pub fn set_low_memory(window: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = window.with_webview(move |webview| {
        // SAFETY: `with_webview` runs this on the thread that owns the WebView2 objects.
        let result = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| core.SetMemoryUsageTargetLevel(level))
        };
        if let Err(e) = result {
            log::warn!("could not change the browser's memory level: {e}");
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn set_low_memory(_window: &WebviewWindow, _low: bool) {}

/// Ask Windows to trim unused working-set pages from Spox and its WebView2 child processes.
/// Returns the number of processes successfully trimmed.
#[cfg(target_os = "windows")]
pub fn trim_process_memory() -> u32 {
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: *mut c_void = (-1isize) as *mut c_void;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> *mut c_void;
        fn Process32FirstW(hSnapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(hSnapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> *mut c_void;
        fn CloseHandle(hObject: *mut c_void) -> i32;
        fn K32EmptyWorkingSet(hProcess: *mut c_void) -> i32;
    }

    let self_pid = std::process::id();
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return 0;
        }

        let mut entry = ProcessEntry32W {
            dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0; 260],
        };

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                children_by_parent
                    .entry(entry.th32_parent_process_id)
                    .or_default()
                    .push(entry.th32_process_id);
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);

        let mut visited = HashSet::new();
        let mut stack = vec![self_pid];
        visited.insert(self_pid);
        let mut pids = vec![self_pid];
        while let Some(pid) = stack.pop() {
            if let Some(kids) = children_by_parent.get(&pid) {
                for &kid in kids {
                    if visited.insert(kid) {
                        pids.push(kid);
                        stack.push(kid);
                    }
                }
            }
        }

        let mut trimmed = 0u32;
        for pid in pids {
            let handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !handle.is_null() {
                if K32EmptyWorkingSet(handle) != 0 {
                    trimmed += 1;
                }
                CloseHandle(handle);
            }
        }
        trimmed
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_process_memory() -> u32 {
    0
}

#[cfg(target_os = "windows")]
pub fn get_autostart_enabled() -> bool {
    use std::ffi::c_void;

    const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001usize as *mut c_void;
    const KEY_READ: u32 = 0x0002_0019;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hKey: *mut c_void,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut *mut c_void,
        ) -> i32;
        fn RegQueryValueExW(
            hKey: *mut c_void,
            lpValueName: *const u16,
            lpReserved: *mut u32,
            lpType: *mut u32,
            lpData: *mut u8,
            lpcbData: *mut u32,
        ) -> i32;
        fn RegCloseKey(hKey: *mut c_void) -> i32;
    }

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "Spox\0".encode_utf16().collect();

    unsafe {
        let mut hkey: *mut c_void = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut data_len: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut data_len,
        );
        RegCloseKey(hkey);
        status == 0 && data_len > 2
    }
}

#[cfg(target_os = "windows")]
pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    use std::ffi::c_void;

    const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001usize as *mut c_void;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hKey: *mut c_void,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut *mut c_void,
        ) -> i32;
        fn RegSetValueExW(
            hKey: *mut c_void,
            lpValueName: *const u16,
            Reserved: u32,
            dwType: u32,
            lpData: *const u8,
            cbData: u32,
        ) -> i32;
        fn RegDeleteValueW(hKey: *mut c_void, lpValueName: *const u16) -> i32;
        fn RegCloseKey(hKey: *mut c_void) -> i32;
    }

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "Spox\0".encode_utf16().collect();

    unsafe {
        let mut hkey: *mut c_void = std::ptr::null_mut();
        let open_rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if open_rc != 0 {
            return Err(format!("Başlangıç kayıt anahtarı açılamadı (kod: {open_rc})"));
        }

        let res = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Uygulama yolu okunamadı: {e}"))?;
            let cmd = format!("\"{}\"", exe.display());
            let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let byte_len = (wide.len() * 2) as u32;
            let rc = RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                byte_len,
            );
            if rc == 0 {
                Ok(true)
            } else {
                Err(format!("Başlangıç kaydı yazılamadı (kod: {rc})"))
            }
        } else {
            let rc = RegDeleteValueW(hkey, value_name.as_ptr());
            if rc == 0 || rc == ERROR_FILE_NOT_FOUND {
                Ok(false)
            } else {
                Err(format!("Başlangıç kaydı silinemedi (kod: {rc})"))
            }
        };

        RegCloseKey(hkey);
        res
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn get_autostart_enabled() -> bool {
    false
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn set_autostart_enabled(_enabled: bool) -> Result<bool, String> {
    Ok(false)
}

/// Has to be the id the installer writes into the shortcuts. Only then does Windows put the window
/// on the pinned taskbar icon and find the name "Spox" for its media controls.
#[cfg(target_os = "windows")]
pub fn set_windows_app_id(id: &str) {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(AppID: *const u16) -> i32;
    }
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::NowPlaying;
    use serde_json::json;

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_knows_the_app_by_the_id_of_its_shortcuts() {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn GetCurrentProcessExplicitAppUserModelID(app_id: *mut *mut u16) -> i32;
        }
        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoTaskMemFree(memory: *mut std::ffi::c_void);
        }
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        // The installer takes it from there as well.
        let id = config["identifier"].as_str().unwrap();
        super::set_windows_app_id(id);
        let mut raw: *mut u16 = std::ptr::null_mut();
        let known = unsafe {
            assert_eq!(GetCurrentProcessExplicitAppUserModelID(&mut raw), 0);
            let len = (0..).take_while(|&at| *raw.add(at) != 0).count();
            let known = String::from_utf16_lossy(std::slice::from_raw_parts(raw, len));
            CoTaskMemFree(raw.cast());
            known
        };
        assert_eq!(known, id);
    }

    #[test]
    fn reads_the_song_of_the_local_engine() {
        let event = json!({ "eventType": "playing", "status": { "isPlaying": true, "currentTrack": {
            "name": "Song", "artists": ["A", "B"], "albumName": "Album", "albumImageUrl": null,
            "durationMs": 1000 } } });
        let playing = NowPlaying::from_event(&event).unwrap();
        assert_eq!((playing.title.as_str(), playing.artist.as_str()), ("Song", "A, B"));
        assert!(playing.is_playing);
        let stopped = json!({ "status": { "isPlaying": false, "currentTrack": null } });
        assert_eq!(NowPlaying::from_event(&stopped), None);
    }

    #[test]
    fn reads_the_song_of_soloist_only_while_it_plays_here() {
        let mut event = json!({ "type": "playback_state", "status": "paused", "is_active": true,
            "item": { "decorations": { "identity": { "name": "Song" },
                "visual_identity": { "cover": [{ "url": "small" }, { "url": "large" }] },
                "parent": { "entity": { "decorations": { "identity": { "name": "Album" } } } },
                "creators": [{ "entity": { "decorations": { "identity": { "name": "A" } } } }],
                "playback": { "duration_ms": 1000 } } } });
        let playing = NowPlaying::from_event(&event).unwrap();
        assert_eq!((playing.title.as_str(), playing.album.as_str()), ("Song", "Album"));
        assert_eq!(playing.cover_url.as_deref(), Some("large"));
        assert!(!playing.is_playing);
        event["is_active"] = false.into();
        assert_eq!(NowPlaying::from_event(&event), None);
        assert_eq!(NowPlaying::from_event(&json!({ "type": "position_sync" })), None);
    }
}
