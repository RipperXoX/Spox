//! The app itself: its windows, updates, start with the computer, shortcuts and memory.

use super::AppState;
use crate::cache::CacheStats;
use crate::system::{self, ResourceUsage, SETTING_ECO_TRAY};
use crate::system::shortcuts::{
    self, apply_global_shortcuts, GlobalShortcutsConfig, GlobalShortcutsState,
    SETTING_GLOBAL_SHORTCUTS,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemHealth {
    pub app_name: String,
    pub version: String,
    pub audio_engine: String,
    pub eco_tray_enabled: bool,
    pub on_battery: bool,
}

#[tauri::command]
pub async fn get_system_health(state: State<'_, AppState>) -> Result<SystemHealth, String> {
    let local_running = state.audio.is_running().await;
    Ok(SystemHealth {
        app_name: "Spox".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        audio_engine: if local_running {
            "librespot 0.8 (Yerel Aktif)".to_string()
        } else {
            "librespot 0.8 + Spotify Connect".to_string()
        },
        eco_tray_enabled: state.system.is_eco_tray_enabled(),
        on_battery: system::is_on_battery(),
    })
}

#[tauri::command]
pub fn set_eco_tray_enabled(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.system.set_eco_tray_enabled(enabled);
    state
        .cache
        .set_setting(SETTING_ECO_TRAY, if enabled { "true" } else { "false" })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn toggle_mini_player(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        system::toggle_mini_player(&app).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_main_window(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        system::open_or_focus_main_window(&app).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Güncelleyici başlatılamadı: {e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("Güncelleme kontrolü başarısız: {e}"))?;

    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        notes: u.body.clone(),
    }))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Güncelleyici başlatılamadı: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Güncelleme kontrolü başarısız: {e}"))?
    else {
        return Ok(false);
    };

    let downloaded = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let dl_for_cb = std::sync::Arc::clone(&downloaded);
    let app_for_dl = app.clone();
    let app_for_fin = app.clone();

    let _ = app.emit(
        "spox://update-progress",
        serde_json::json!({ "downloaded": 0u64, "total": Option::<u64>::None, "stage": "downloading" }),
    );

    update
        .download_and_install(
            move |chunk_len, content_len| {
                let acc = dl_for_cb
                    .fetch_add(chunk_len as u64, std::sync::atomic::Ordering::Relaxed)
                    + chunk_len as u64;
                let _ = app_for_dl.emit(
                    "spox://update-progress",
                    serde_json::json!({
                        "downloaded": acc,
                        "total": content_len,
                        "stage": "downloading"
                    }),
                );
            },
            move || {
                let _ = app_for_fin.emit(
                    "spox://update-progress",
                    serde_json::json!({
                        "downloaded": 100u64,
                        "total": Some(100u64),
                        "stage": "installing"
                    }),
                );
            },
        )
        .await
        .map_err(|e| format!("Güncelleme kurulamadı: {e}"))?;

    // Cleanly stop audio before restarting into the new version.
    state.system.mark_quitting();
    state.audio.shutdown().await;

    app.restart();
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    let allowed = trimmed.starts_with("https://")
        || trimmed.starts_with("http://127.0.0.1:17492/");
    if !allowed {
        return Err("Yalnızca güvenli HTTPS veya yerel OBS önizleme bağlantıları açılabilir.".to_string());
    }
    open::that(trimmed).map_err(|e| format!("Tarayıcı açılamadı: {e}"))
}

/// Opens the settings of the Spotify app, the only place where the account's privacy switches
/// can be changed: Spotify's website does not have them.
#[tauri::command]
pub fn open_spotify_settings() -> Result<(), String> {
    open::that("spotify:app:preferences")
        .map_err(|_| "Spotify uygulaması bu bilgisayarda bulunamadı.".to_string())
}

#[tauri::command]
pub fn get_diagnostic_logs() -> Vec<String> {
    crate::audio::get_diagnostic_logs()
}

#[tauri::command]
pub fn clear_diagnostic_logs() {
    crate::audio::clear_diagnostic_logs();
}

#[tauri::command]
pub fn get_global_shortcuts(app: AppHandle, state: State<'_, AppState>) -> GlobalShortcutsState {
    let config = state
        .cache
        .get_setting(SETTING_GLOBAL_SHORTCUTS)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<GlobalShortcutsConfig>(&raw).ok())
        .unwrap_or_default();
    GlobalShortcutsState::of(&app, config)
}

#[tauri::command]
pub fn set_global_shortcuts(
    app: AppHandle,
    state: State<'_, AppState>,
    config: GlobalShortcutsConfig,
) -> Result<GlobalShortcutsState, String> {
    shortcuts::check(&config)?;
    let json = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    state
        .cache
        .set_setting(SETTING_GLOBAL_SHORTCUTS, &json)
        .map_err(|e| e.to_string())?;
    apply_global_shortcuts(&app, &config);
    Ok(GlobalShortcutsState::of(&app, config))
}

#[tauri::command]
pub fn get_cache_stats(state: State<'_, AppState>) -> Result<CacheStats, String> {
    state.cache.stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    state.cache.clear_responses().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_ui_zoom(app: AppHandle, scale: f64) -> Result<(), String> {
    let clamped = if scale.is_finite() {
        scale.clamp(0.85, 1.45)
    } else {
        1.10
    };
    if let Some(win) = app.get_webview_window("main") {
        win.set_zoom(clamped).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_resource_usage() -> ResourceUsage {
    system::get_resource_usage()
}

#[tauri::command]
pub async fn get_wallpaper(
    known: Option<String>,
    screen: Option<crate::system::wallpaper::Screen>,
) -> Result<Option<crate::system::wallpaper::Wallpaper>, String> {
    tauri::async_runtime::spawn_blocking(move || crate::system::wallpaper::wallpaper(known.as_deref(), screen))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn trim_memory(state: State<'_, AppState>) -> u32 {
    state.cache.shrink_memory();
    crate::system::trim_process_memory()
}

#[tauri::command]
pub fn set_low_memory(window: tauri::WebviewWindow, low: bool) {
    crate::system::set_low_memory(&window, low);
}

#[tauri::command]
pub fn get_autostart_enabled() -> bool {
    crate::system::get_autostart_enabled()
}

#[tauri::command]
pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    crate::system::set_autostart_enabled(enabled)
}

#[tauri::command]
pub fn set_web_sdk_state(app: AppHandle, state: State<'_, AppState>, loaded: bool, playing: bool) {
    state.system.set_web_sdk_state(&app, loaded, playing);
}
