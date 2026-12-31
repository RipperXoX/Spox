//! The devices of the user and the sound output of this one.

use super::AppState;
use crate::spotify::SpotifyDevice;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_devices(state: State<'_, AppState>) -> Result<Vec<SpotifyDevice>, String> {
    if let Ok(devs) = state.audio.fetch_spclient_devices().await {
        if !devs.is_empty() {
            return Ok(devs);
        }
    }
    // If a personal Web SDK token is connected, query Web API devices with zero 429
    // as a secondary discovery path for mobile/desktop Connect devices.
    if let Some(sdk_tok) = state.auth.get_personal_websdk_access_token().await {
        if let Ok(resp) = state
            .http
            .get("https://api.spotify.com/v1/me/player/devices")
            .bearer_auth(&sdk_tok)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = json.get("devices").and_then(|v| v.as_array()) {
                        let out: Vec<SpotifyDevice> = arr
                            .iter()
                            .filter_map(|d| {
                                let name = d.get("name")?.as_str()?.to_string();
                                if name.eq_ignore_ascii_case("Spox") {
                                    return None;
                                }
                                Some(SpotifyDevice {
                                    id: d.get("id").and_then(|v| v.as_str()).map(ToString::to_string),
                                    name,
                                    device_type: d
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or(crate::i18n::tr("Cihaz"))
                                        .to_string(),
                                    is_active: d
                                        .get("is_active")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false),
                                    volume_percent: d
                                        .get("volume_percent")
                                        .and_then(|v| v.as_u64())
                                        .map(|v| v.min(100) as u8),
                                })
                            })
                            .collect();
                        if !out.is_empty() {
                            return Ok(out);
                        }
                    }
                }
            }
        }
    }
    Ok(Vec::new())
}

pub(super) const PLAY_ON_NEW_DEVICE_RETRIES: u32 = 8;
pub(super) const SESSION_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn play_on_device(
    state: State<'_, AppState>,
    device_id: String,
    context_uri: Option<String>,
    uris: Option<Vec<String>>,
    offset_uri: Option<String>,
    position_ms: Option<u32>,
    songs_from: Option<String>,
) -> Result<(), String> {
    let pick = state.audio.new_pick();
    // The command goes through the local session, which a reconnect takes away for a few seconds.
    state.audio.wait_until_running(SESSION_WAIT).await;
    let uris = match uris.filter(|_| context_uri.is_none()) {
        Some(uris) => Some(state.audio.followed_by_radio(uris).await),
        None => None,
    };
    if !state.audio.is_last_pick(pick) {
        return Ok(());
    }
    let send = || {
        state.audio.spclient_play_on_device(
            &device_id,
            context_uri.as_deref(),
            uris.as_deref(),
            offset_uri.as_deref(),
            position_ms,
            songs_from.as_deref(),
        )
    };
    let mut sent = send().await;
    // A player that has only just started is unknown to Spotify's servers (404) or not ready to
    // take a song (502) for a moment.
    for _ in 0..PLAY_ON_NEW_DEVICE_RETRIES {
        if !matches!(&sent, Err(e) if e.contains(" 404 ") || e.contains(" 502 ")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        sent = send().await;
    }
    if let Err(e) = sent {
        log::warn!("direct play on another device failed: {e}");
        let fallback_track = offset_uri
            .as_deref()
            .or_else(|| uris.as_ref().and_then(|v| v.first().map(String::as_str)));
        state
            .spotify
            .play(context_uri.as_deref(), fallback_track, Some(&device_id), position_ms)
            .await
            .map_err(|e| e.to_string())?;
    }
    state.audio.mark_remote_active().await;
    Ok(())
}

#[tauri::command]
pub async fn transfer_playback(
    state: State<'_, AppState>,
    device_id: String,
    play: bool,
) -> Result<(), String> {
    let mut transferred = state
        .audio
        .spclient_transfer_playback(&device_id, play)
        .await
        .is_ok();

    // Zero-429 fallback using personal Web SDK token if connected.
    if !transferred {
        if let Some(sdk_tok) = state.auth.get_personal_websdk_access_token().await {
            if let Ok(resp) = state
                .http
                .put("https://api.spotify.com/v1/me/player")
                .bearer_auth(&sdk_tok)
                .json(&serde_json::json!({
                    "device_ids": [&device_id],
                    "play": play
                }))
                .send()
                .await
            {
                if resp.status().is_success() {
                    transferred = true;
                }
            }
        }
    }

    // If Spotify's transfer endpoint rejected migrating librespot's synthetic context (HTTP 500),
    // hand off seamlessly by playing the active track directly on the target device via SpClient.
    if !transferred {
        let local = state.audio.status().await;
        if let Some(track_uri) = local.current_track_uri.clone() {
            let pos_ms = u64::from(local.position_ms);
            let uris = state.audio.followed_by_radio(vec![track_uri]).await;
            if state
                .audio
                .spclient_play_on_device(&device_id, None, Some(&uris), None, None, None)
                .await
                .is_ok()
            {
                let _ = state.audio.pause().await;
                if pos_ms > 2000 {
                    let _ = state
                        .audio
                        .spclient_device_command(Some(&device_id), "seek", Some(pos_ms))
                        .await;
                }
                transferred = true;
            }
        }
    }

    if !transferred {
        state
            .spotify
            .transfer_playback(&device_id, play)
            .await
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("500") || msg.contains("404") {
                    "Cihaza aktarılamadı — hedef cihazda Spotify'ın açık ve aktif olduğundan emin olun.".to_string()
                } else {
                    msg
                }
            })?;
    }
    if device_id != "local-spox" {
        state.audio.mark_remote_active().await;
    }
    Ok(())
}

#[tauri::command]
pub fn list_audio_output_devices() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut names: Vec<String> = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            let trimmed = name.trim().to_string();
            if !trimmed.is_empty() && !names.contains(&trimmed) {
                names.push(trimmed);
            }
        }
    }
    names
}

#[tauri::command]
pub fn get_audio_output_device(state: State<'_, AppState>) -> Option<String> {
    state
        .cache
        .get_setting(crate::cache::SETTING_AUDIO_OUTPUT_DEVICE)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[tauri::command]
pub async fn set_audio_output_device(
    app: AppHandle,
    state: State<'_, AppState>,
    device: Option<String>,
) -> Result<Option<String>, String> {
    let normalized = device
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    state
        .cache
        .set_setting(
            crate::cache::SETTING_AUDIO_OUTPUT_DEVICE,
            normalized.as_deref().unwrap_or(""),
        )
        .map_err(|e| e.to_string())?;

    if state.audio.is_running().await {
        state
            .audio
            .restart_keeping_playback(&state.auth, &app)
            .await;
    }
    Ok(normalized)
}
