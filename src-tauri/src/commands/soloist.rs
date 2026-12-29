//! Spotify's own player as a program beside Spox.

use super::AppState;
use super::devices::get_audio_output_device;
use crate::soloist::SoloistStatus;
use crate::soloist::settings::SoloistSettings;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_soloist_status(state: State<'_, AppState>) -> Result<SoloistStatus, String> {
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn install_soloist(state: State<'_, AppState>) -> Result<SoloistStatus, String> {
    state.soloist.install_from_downloads().await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn download_soloist(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SoloistStatus, String> {
    state.soloist.download(&app).await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn save_soloist_key(
    state: State<'_, AppState>,
    key: String,
) -> Result<SoloistStatus, String> {
    state.soloist.save_key(&key).await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn start_soloist(
    app: AppHandle,
    state: State<'_, AppState>,
    volume: u8,
) -> Result<SoloistStatus, String> {
    let settings = get_soloist_settings(state.clone());
    // Known to Spotify before Soloist asks for it. The song plays without it as well.
    if let Err(e) = send_soloist_quality(&state, &settings).await {
        log::warn!("soloist quality: {e}");
    }
    let output = get_audio_output_device(state.clone());
    state.soloist.start(&app, volume, &settings, output.as_deref()).await?;
    Ok(state.soloist.status().await)
}

pub(super) async fn send_soloist_quality(state: &AppState, settings: &SoloistSettings) -> Result<(), String> {
    let data = state.soloist.data_dir();
    let sending = settings.send_quality(&data, &state.http, &state.audio);
    tokio::time::timeout(std::time::Duration::from_secs(5), sending)
        .await
        .unwrap_or_else(|_| Err("Spotify yanıt vermedi".to_string()))
}

#[tauri::command]
pub fn get_soloist_settings(state: State<'_, AppState>) -> SoloistSettings {
    let saved = state.cache.get_setting(crate::cache::SETTING_SOLOIST).ok().flatten();
    saved.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
}

/// They count from Soloist's next start. Returns why Spotify did not take the quality, if so.
#[tauri::command]
pub async fn set_soloist_settings(
    state: State<'_, AppState>,
    settings: SoloistSettings,
) -> Result<Option<String>, String> {
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    state.cache.set_setting(crate::cache::SETTING_SOLOIST, &json).map_err(|e| e.to_string())?;
    Ok(send_soloist_quality(&state, &settings).await.err())
}

#[tauri::command]
pub async fn stop_soloist(state: State<'_, AppState>) -> Result<(), String> {
    state.soloist.stop().await;
    Ok(())
}

#[tauri::command]
pub async fn soloist_command(
    state: State<'_, AppState>,
    command: String,
    fields: serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    if let Some(told) = state.audio.tell_jam_instead(&command, &fields).await {
        return told;
    }
    if command == "skip_prev" {
        state.audio.blocked.went_back();
    }
    state.soloist.send(&command, fields).await
}

#[tauri::command]
pub async fn remove_soloist(state: State<'_, AppState>) -> Result<SoloistStatus, String> {
    state.soloist.remove().await?;
    Ok(state.soloist.status().await)
}
