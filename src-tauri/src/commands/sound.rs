//! Equalizer, quality and the levels for the animations.

use super::AppState;
use crate::audio::eq::{AudioLevels, EqConfig};
use tauri::{AppHandle, State};

pub(super) const SETTING_EQ_CONFIG: &str = "eq_config_v1";
pub(super) const SETTING_AUDIO_BITRATE: &str = "audio_bitrate_kbps_v1";

#[tauri::command]
pub fn get_eq_config(state: State<'_, AppState>) -> EqConfig {
    state.audio.get_eq_config()
}

#[tauri::command]
pub fn set_eq_config(state: State<'_, AppState>, config: EqConfig) -> Result<EqConfig, String> {
    let saved = state.audio.set_eq_config(config);
    let raw = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    state
        .cache
        .set_setting(SETTING_EQ_CONFIG, &raw)
        .map_err(|e| e.to_string())?;
    Ok(saved)
}

#[tauri::command]
pub fn set_visualizer_active(state: State<'_, AppState>, active: bool) {
    state.audio.set_visualizer_active(active);
}

#[tauri::command]
pub fn get_audio_levels(state: State<'_, AppState>) -> AudioLevels {
    state.audio.audio_levels()
}

#[tauri::command]
pub fn get_audio_quality(state: State<'_, AppState>) -> u16 {
    state.audio.get_bitrate_kbps()
}

#[tauri::command]
pub async fn set_audio_quality(
    app: AppHandle,
    state: State<'_, AppState>,
    kbps: u16,
) -> Result<u16, String> {
    let normalized = state.audio.set_bitrate_kbps(kbps).await;
    let _ = state
        .cache
        .set_setting(SETTING_AUDIO_BITRATE, &normalized.to_string());
    state.audio.apply_quality(&state.auth, &app).await;
    Ok(normalized)
}

/// Lowers the streaming quality while Eco is on. The chosen quality stays saved.
#[tauri::command]
pub async fn set_eco_quality(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    state.audio.set_eco_quality(enabled);
    state.audio.apply_quality(&state.auth, &app).await;
    Ok(())
}
