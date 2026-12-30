//! Discord, the OBS card, the media keys and the sleep timer.

use super::AppState;
use super::playback::pause_spotify;
use crate::audio::SLEEP_EVENT_NAME;
use crate::extras::{self, CoverTint};
use crate::extras::discord::{Shows, Song as DiscordSong, SETTING_JAM, SETTING_SONG};
use crate::extras::lyrics::{LyricsResult, Song};
use crate::extras::obs::{ObsNowPlaying, ObsOverlayStatus, SETTING_OBS_ENABLED, SETTING_OBS_OPTIONS};
use crate::extras::obs_link::{self, LinkResult};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn sync_os_media(
    state: State<'_, AppState>,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    cover_url: Option<String>,
    position_ms: Option<u64>,
    duration_ms: Option<u64>,
    is_playing: bool,
) {
    state.system.update_os_media(
        title.as_deref(),
        artist.as_deref(),
        album.as_deref(),
        cover_url.as_deref(),
        duration_ms,
        is_playing,
    );

    state.obs.update_now_playing(ObsNowPlaying {
        is_playing,
        title: title.clone(),
        artist: artist.clone(),
        album: album.clone(),
        cover_url: cover_url.clone(),
        progress_ms: position_ms.unwrap_or(0),
        duration_ms: duration_ms.unwrap_or(0),
    });

    let song = title.filter(|_| is_playing && !state.audio.is_private()).map(|title| {
        let (artist, album) = (artist.unwrap_or_default(), album.unwrap_or_default());
        DiscordSong::new(title, artist, album, cover_url, position_ms.unwrap_or(0), duration_ms.unwrap_or(0))
    });
    state.discord.show_song(song);
}

#[tauri::command]
pub fn get_discord_shows(state: State<'_, AppState>) -> Shows {
    let on = |setting| matches!(state.cache.get_setting(setting), Ok(Some(v)) if v == "true");
    Shows { song: on(SETTING_SONG), jam: on(SETTING_JAM) }
}

#[tauri::command]
pub fn get_obs_overlay_status(state: State<'_, AppState>) -> ObsOverlayStatus {
    state.obs.status()
}

#[tauri::command]
pub fn set_obs_overlay_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ObsOverlayStatus, String> {
    let status = state.obs.set_enabled(enabled, state.lyrics())?;
    state
        .cache
        .set_setting(SETTING_OBS_ENABLED, if enabled { "true" } else { "false" })
        .map_err(|e| e.to_string())?;
    Ok(status)
}

/// Adds the card to OBS, or puts one that is already there right.
#[tauri::command]
pub async fn put_card_into_obs(state: State<'_, AppState>) -> Result<LinkResult, String> {
    let link = format!("{}/obs", state.obs.status().base_url);
    Ok(obs_link::put_card_into_obs(&link).await)
}

#[tauri::command]
pub fn set_obs_widget_options(state: State<'_, AppState>, options: String) -> Result<(), String> {
    state.obs.set_options(&options)?;
    state.cache.set_setting(SETTING_OBS_OPTIONS, &options).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_discord_shows(state: State<'_, AppState>, song: bool, jam: bool) -> Result<(), String> {
    for (setting, on) in [(SETTING_SONG, song), (SETTING_JAM, jam)] {
        state.cache.set_setting(setting, if on { "true" } else { "false" }).map_err(|e| e.to_string())?;
    }
    apply_discord_shows(&state);
    Ok(())
}

/// Eco pauses Discord without changing what the user chose.
#[tauri::command]
pub async fn set_discord_rpc_paused(
    state: State<'_, AppState>,
    paused: bool,
) -> Result<(), String> {
    if state.discord_paused.swap(paused, Ordering::AcqRel) != paused {
        apply_discord_shows(&state);
    }
    Ok(())
}

pub fn apply_discord_shows(state: &State<'_, AppState>) {
    let shows = get_discord_shows(state.clone());
    let paused = state.discord_paused.load(Ordering::Acquire);
    state.discord.set_shows(if paused { Shows::default() } else { shows });
    crate::system::discord_link::set_known(shows.jam);
}

/// The music stops after this many minutes. 0 turns the timer off. Returns when it ends.
#[tauri::command]
pub fn set_sleep_timer(app: AppHandle, state: State<'_, AppState>, minutes: u32) -> Option<i64> {
    state.audio.stop_after_song(false);
    if minutes == 0 {
        state.sleep_timer.stop();
        return None;
    }
    let ends_at = state.sleep_timer.start(
        std::time::Duration::from_secs(u64::from(minutes.min(24 * 60)) * 60),
        pause_for_sleep(app),
    );
    Some(ends_at)
}

pub(super) async fn pause_for_sleep(app: AppHandle) {
    if let Err(e) = pause_spotify(app.state::<AppState>(), None).await {
        log::warn!("sleep timer: {e}");
    }
    // The DRM player lives in the page, which pauses it.
    let _ = app.emit(SLEEP_EVENT_NAME, ());
}

/// The music stops when the song that plays is over. Spox's own engine knows when that is, also
/// after moving back or a pause. For another player the window says how long the song still takes.
#[tauri::command]
pub fn sleep_after_song(app: AppHandle, state: State<'_, AppState>, left_ms: Option<u64>) {
    state.sleep_timer.stop();
    state.audio.stop_after_song(left_ms.is_none());
    if let Some(left) = left_ms {
        state.sleep_timer.start(std::time::Duration::from_millis(left), pause_for_sleep(app));
    }
}

#[tauri::command]
pub fn get_sleep_timer(state: State<'_, AppState>) -> Option<i64> {
    state.sleep_timer.ends_at()
}

#[tauri::command]
pub async fn get_lyrics(
    state: State<'_, AppState>,
    track_id: Option<String>,
    track_name: String,
    artist_name: String,
    album_name: String,
    duration_ms: u64,
) -> Result<LyricsResult, String> {
    let song = Song {
        id: track_id,
        name: track_name,
        artist: artist_name,
        album: album_name,
        duration_ms,
    };
    Ok(state.lyrics().find(&song).await)
}

#[tauri::command]
pub async fn extract_cover_tint(
    state: State<'_, AppState>,
    image_url: String,
) -> Result<CoverTint, String> {
    extras::extract_cover_tint(&state.http, &state.cache, &image_url).await
}
