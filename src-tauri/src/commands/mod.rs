use crate::auth::{AuthManager, AuthStatus};
use crate::cache::{CacheStats, CacheStore, SETTING_SPOTIFY_CLIENT_ID};
use crate::spotify::{
    PlaybackState, PlaylistSummary, SearchResults, SpotifyClient, SpotifyDevice, SpotifyUser,
    TrackItem,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

pub struct AppState {
    pub auth: Arc<AuthManager>,
    pub cache: Arc<CacheStore>,
    pub spotify: Arc<SpotifyClient>,
}

impl AppState {
    pub fn initialize() -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("Spox/", env!("CARGO_PKG_VERSION")))
            .pool_max_idle_per_host(4)
            .build()
            .map_err(|e| e.to_string())?;

        let cache = Arc::new(CacheStore::open_default().map_err(|e| e.to_string())?);
        let auth = Arc::new(AuthManager::new(http.clone()));
        let spotify = Arc::new(SpotifyClient::new(http, Arc::clone(&auth), Arc::clone(&cache)));

        Ok(Self {
            auth,
            cache,
            spotify,
        })
    }
}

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
pub fn get_system_health() -> SystemHealth {
    SystemHealth {
        app_name: "Spox".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        audio_engine: "Spotify Connect + librespot (Faz 1.2)".to_string(),
        eco_tray_enabled: true,
        on_battery: crate::system::is_on_battery(),
    }
}

#[tauri::command]
pub async fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    let client_id = state
        .cache
        .get_setting(SETTING_SPOTIFY_CLIENT_ID)
        .map_err(|e| e.to_string())?;
    Ok(state.auth.status(client_id).await)
}

#[tauri::command]
pub fn save_spotify_client_id(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<(), String> {
    let trimmed = client_id.trim();
    if trimmed.is_empty() {
        return Err("Client ID boş olamaz".to_string());
    }
    state
        .cache
        .set_setting(SETTING_SPOTIFY_CLIENT_ID, trimmed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_spotify(
    state: State<'_, AppState>,
    client_id: Option<String>,
) -> Result<SpotifyUser, String> {
    let resolved_id = match client_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(id) => {
            state
                .cache
                .set_setting(SETTING_SPOTIFY_CLIENT_ID, &id)
                .map_err(|e| e.to_string())?;
            id
        }
        None => state
            .cache
            .get_setting(SETTING_SPOTIFY_CLIENT_ID)
            .map_err(|e| e.to_string())?
            .or_else(|| option_env!("SPOX_SPOTIFY_CLIENT_ID").map(ToString::to_string))
            .ok_or_else(|| "Lütfen önce Spotify Developer Client ID'nizi girin".to_string())?,
    };

    state
        .auth
        .start_pkce_login(&resolved_id)
        .await
        .map_err(|e| e.to_string())?;

    state
        .spotify
        .get_current_user(true)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn logout_spotify(state: State<'_, AppState>) -> Result<(), String> {
    state.auth.logout().await.map_err(|e| e.to_string())?;
    state.cache.clear_responses().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_current_user(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<SpotifyUser, String> {
    state
        .spotify
        .get_current_user(force_refresh.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_user_playlists(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PlaylistSummary>, String> {
    state
        .spotify
        .get_user_playlists(
            limit.unwrap_or(30),
            offset.unwrap_or(0),
            force_refresh.unwrap_or(false),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_liked_tracks(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<TrackItem>, String> {
    state
        .spotify
        .get_liked_tracks(
            limit.unwrap_or(50),
            offset.unwrap_or(0),
            force_refresh.unwrap_or(false),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<TrackItem>, String> {
    state
        .spotify
        .get_playlist_tracks(
            &playlist_id,
            limit.unwrap_or(50),
            offset.unwrap_or(0),
            force_refresh.unwrap_or(false),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_spotify(
    state: State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> Result<SearchResults, String> {
    state
        .spotify
        .search(&query, limit.unwrap_or(20))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_devices(state: State<'_, AppState>) -> Result<Vec<SpotifyDevice>, String> {
    state.spotify.get_devices().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_playback_state(
    state: State<'_, AppState>,
) -> Result<Option<PlaybackState>, String> {
    state
        .spotify
        .get_playback_state()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn play_spotify(
    state: State<'_, AppState>,
    context_uri: Option<String>,
    track_uri: Option<String>,
    device_id: Option<String>,
) -> Result<(), String> {
    state
        .spotify
        .play(
            context_uri.as_deref(),
            track_uri.as_deref(),
            device_id.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pause_spotify(
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    state
        .spotify
        .pause(device_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn next_track(
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    state
        .spotify
        .next_track(device_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn previous_track(
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    state
        .spotify
        .previous_track(device_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_volume(
    state: State<'_, AppState>,
    volume_percent: u8,
    device_id: Option<String>,
) -> Result<(), String> {
    state
        .spotify
        .set_volume(volume_percent, device_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn transfer_playback(
    state: State<'_, AppState>,
    device_id: String,
    play: bool,
) -> Result<(), String> {
    state
        .spotify
        .transfer_playback(&device_id, play)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_cache_stats(state: State<'_, AppState>) -> Result<CacheStats, String> {
    state.cache.stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    state.cache.clear_responses().map_err(|e| e.to_string())
}
