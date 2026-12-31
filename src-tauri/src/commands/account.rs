//! Signing in and out, and the connection of the player on this computer.

use super::AppState;
use crate::audio::{AudioError, LocalEngineStatus};
use crate::auth::AuthStatus;
use crate::cache::SETTING_SPOTIFY_CLIENT_ID;
use crate::spotify::SpotifyUser;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_local_engine_status(
    state: State<'_, AppState>,
) -> Result<LocalEngineStatus, String> {
    Ok(state.audio.status().await)
}

#[tauri::command]
pub async fn start_local_engine(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalEngineStatus, String> {
    state
        .audio
        .ensure_running(&state.auth, &app)
        .await
        .map_err(|e| e.to_string())
}

/// Called when the internet comes back or the user asks to try again.
#[tauri::command]
pub async fn retry_connection(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.retry_now().await;
    Ok(())
}

#[tauri::command]
pub async fn stop_local_engine(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.shutdown().await;
    Ok(())
}

#[tauri::command]
pub async fn activate_local_engine(state: State<'_, AppState>) -> Result<(), String> {
    state
        .audio
        .transfer_here()
        .await
        .map_err(|e| e.to_string())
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
    state
        .cache
        .set_setting(SETTING_SPOTIFY_CLIENT_ID, client_id.trim())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_spotify(
    app: AppHandle,
    state: State<'_, AppState>,
    _client_id: Option<String>,
) -> Result<SpotifyUser, String> {
    let _ = state.cache.set_setting(SETTING_SPOTIFY_CLIENT_ID, "");

    state
        .auth
        .start_pkce_login(None)
        .await
        .map_err(|e| e.to_string())?;

    // Shut down any previous account's audio session & clear metadata cache before starting fresh.
    state.audio.shutdown().await;
    let _ = state.cache.clear_responses();

    // Without a connection it is tried again later. An account that is not Premium is signed out.
    if let Err(e @ AudioError::NotPremium) = state.audio.ensure_running(&state.auth, &app).await {
        return Err(e.to_string());
    }

    // Prefer internal SpClient profile (zero Web API rate limit), fall back to Web API.
    if let Ok(user) = state.audio.fetch_spclient_user().await {
        let _ = state.cache.set_cached_json("user:me", &user, 1800);
        return Ok(user);
    }

    let user = match state.spotify.get_current_user(true).await {
        Ok(u) => u,
        Err(_) => SpotifyUser {
            id: "me".to_string(),
            display_name: "Spotify Kullanıcısı".to_string(),
            email: None,
            product: None,
            avatar_url: None,
        },
    };
    Ok(user)
}

#[tauri::command]
pub async fn logout_spotify(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.sleep_timer.stop();
    state.along.stop(&app);
    state.audio.shutdown().await;
    state.cache.forget_song();
    crate::audio::jam::forget(&app);
    crate::audio::blocked::forget(&app);
    state.soloist.stop().await;
    state.system.update_os_media(None, None, None, None, None, false);
    state.discord.show_song(None);
    state.auth.logout().await.map_err(|e| e.to_string())?;
    state.cache.clear_responses().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_current_user(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<SpotifyUser, String> {
    let force = force_refresh.unwrap_or(false);
    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<SpotifyUser>("user:me") {
            // Older versions stored the id as the name when Spotify could not be reached.
            if cached.display_name != cached.id {
                return Ok(cached);
            }
        }
    }
    if state.audio.is_running().await {
        if let Ok(user) = state.audio.fetch_spclient_user().await {
            let _ = state.cache.set_cached_json("user:me", &user, 1800);
            return Ok(user);
        }
    }
    state
        .spotify
        .get_current_user(force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_sdk_oauth_token(state: State<'_, AppState>) -> Result<String, String> {
    state
        .auth
        .get_valid_websdk_access_token()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_websdk_client(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<AuthStatus, String> {
    state
        .auth
        .start_websdk_pkce_login(&client_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.auth.status(None).await)
}

#[tauri::command]
pub async fn clear_websdk_client(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    state
        .auth
        .clear_websdk_tokens()
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.auth.status(None).await)
}

/// The Client ID in the clipboard, if there is one. Any other content stays unread by the page.
#[tauri::command]
pub async fn read_copied_client_id() -> Option<String> {
    let text = tokio::task::spawn_blocking(|| {
        arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text())
    })
    .await
    .ok()?
    .ok()?;
    let id = text.trim();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}
