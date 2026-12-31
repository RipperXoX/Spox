//! Playing, pausing and skipping, wherever the music plays.

use super::{AppState, RECONNECTING_MESSAGE};
use crate::audio::AudioError;
use crate::audio::reconnect::ResumePoint;
use crate::spotify::{PlaybackState, SpotifyDevice};
use tauri::{AppHandle, State};

pub(super) const SETTING_FADE_SECONDS: &str = "fade_seconds";

/// The song plays here, and what happens to it is only the user's affair.
async fn is_own_player(state: &AppState) -> bool {
    !state.audio.is_guest() && state.audio.is_active_playback().await
}

#[tauri::command]
pub async fn set_shuffle(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    if is_own_player(&state).await && state.audio.set_shuffle(enabled).await.is_ok() {
        return Ok(());
    }
    let action = if enabled { "shuffle_on" } else { "shuffle_off" };
    if state.audio.spclient_device_command(None, action, None).await.is_ok() {
        return Ok(());
    }
    state
        .spotify
        .set_shuffle(enabled)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_repeat(state: State<'_, AppState>, mode: String) -> Result<(), String> {
    if is_own_player(&state).await && state.audio.set_repeat(&mode).await.is_ok() {
        return Ok(());
    }
    let action = match mode.as_str() {
        "track" => "repeat_track",
        "context" => "repeat_context",
        _ => "repeat_off",
    };
    if state.audio.spclient_device_command(None, action, None).await.is_ok() {
        return Ok(());
    }
    state
        .spotify
        .set_repeat(&mode)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn seek_local(state: State<'_, AppState>, position_ms: u32) -> Result<(), String> {
    if is_own_player(&state).await {
        return state.audio.seek(position_ms).await.map_err(|e| e.to_string());
    }
    if state.audio.seek_pending(position_ms) {
        return Ok(());
    }
    state
        .audio
        .spclient_device_command(None, "seek", Some(u64::from(position_ms)))
        .await
}

#[tauri::command]
pub async fn get_playback_state(
    state: State<'_, AppState>,
) -> Result<Option<PlaybackState>, String> {
    // When local librespot engine is actively the playback device, return live extrapolated state
    // directly without hitting the public Web API (prevents background 429 rate limits).
    if state.audio.is_active_playback().await {
        let local = state.audio.status().await;
        if local.current_track.is_some() {
            return Ok(Some(PlaybackState {
                is_playing: local.is_playing,
                progress_ms: u64::from(local.position_ms),
                device: Some(SpotifyDevice {
                    id: Some("local-spox".to_string()),
                    name: local.device_name,
                    device_type: "Computer".to_string(),
                    is_active: true,
                    volume_percent: Some(local.volume_percent),
                }),
                track: local.current_track,
            }));
        }
    }

    // Read active remote Connect device state (e.g. phone/speaker) via zero-429 SpClient cluster.
    // An error is passed on: "unknown" is not the same as "no device is active".
    let (playback, _) = state.audio.spclient_get_cluster_playback_and_queue().await?;
    Ok(playback.filter(|pb| {
        !pb.device
            .as_ref()
            .is_some_and(|device| state.audio.is_own_idle_device(device, pb.is_playing))
    }))
}

/// The song the page shows, sent along with a plain "play".
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnScreenSong {
    pub(super) track_uri: String,
    pub(super) context_uri: Option<String>,
    pub(super) position_ms: u32,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn play_spotify(
    app: AppHandle,
    state: State<'_, AppState>,
    context_uri: Option<String>,
    track_uri: Option<String>,
    device_id: Option<String>,
    shuffle: Option<bool>,
    position_ms: Option<u32>,
    on_screen: Option<OnScreenSong>,
    songs: Option<Vec<String>>,
    songs_from: Option<String>,
) -> Result<(), String> {
    if context_uri.is_none() && track_uri.is_none() {
        let on_screen = on_screen.map(|song| ResumePoint {
            context_uri: song.context_uri,
            uris: vec![song.track_uri.clone()],
            track_uri: Some(song.track_uri),
            position_ms: song.position_ms,
            playing: true,
        });
        return resume_playback(&app, &state, device_id.as_deref(), on_screen).await;
    }

    if let Some(target) = device_id.as_deref() {
        let pick = state.audio.new_pick();
        let uris = match track_uri.clone().filter(|_| context_uri.is_none()) {
            Some(uri) => Some(state.audio.followed_by_radio(vec![uri]).await),
            None => None,
        };
        if !state.audio.is_last_pick(pick) {
            return Ok(());
        }
        let sent = state
            .audio
            .spclient_play_on_device(
                target,
                context_uri.as_deref(),
                uris.as_deref(),
                track_uri.as_deref().filter(|_| context_uri.is_some()),
                position_ms,
                None,
            )
            .await;
        if sent.is_ok() {
            return Ok(());
        }
        if let Some(sh) = shuffle {
            let _ = state.spotify.set_shuffle(sh).await;
        }
        return state
            .spotify
            .play(
                context_uri.as_deref(),
                track_uri.as_deref(),
                Some(target),
                position_ms,
            )
            .await
            .map_err(|e| play_error(&e.to_string()));
    }

    let song = ResumePoint {
        context_uri,
        uris: songs.unwrap_or_else(|| track_uri.iter().cloned().collect()),
        track_uri,
        position_ms: position_ms.unwrap_or(0),
        playing: true,
    };
    play_list_here(&app, &state, song, shuffle, songs_from.as_deref()).await
}

/// A song on its own goes on with its radio, everything else is a list.
pub async fn play_link_here(app: &AppHandle, state: &AppState, uri: String) -> Result<(), String> {
    let single = uri.starts_with("spotify:track:") || uri.starts_with("spotify:episode:");
    let song = ResumePoint {
        context_uri: (!single).then(|| uri.clone()),
        uris: if single { vec![uri.clone()] } else { Vec::new() },
        track_uri: single.then_some(uri),
        position_ms: 0,
        playing: true,
    };
    play_here(app, state, song, None).await
}

/// Plays a song on this computer, and as soon as the connection is back when there is none.
/// Spotify's Web API is never asked: without an engine it could only answer "no active device".
pub(crate) async fn play_here(
    app: &AppHandle,
    state: &AppState,
    song: ResumePoint,
    shuffle: Option<bool>,
) -> Result<(), String> {
    play_list_here(app, state, song, shuffle, None).await
}

/// `songs_from` is the list the songs are from when they play in the order the user sorted them.
async fn play_list_here(
    app: &AppHandle,
    state: &AppState,
    song: ResumePoint,
    shuffle: Option<bool>,
    songs_from: Option<&str>,
) -> Result<(), String> {
    if !state.audio.is_running().await {
        state.audio.play_when_connected(song.clone(), shuffle).await;
        match state.audio.connect_only(&state.auth, app).await {
            Ok(()) => state.audio.forget_pending(),
            Err(e @ (AudioError::SignedOut | AudioError::NotPremium)) => {
                state.audio.forget_pending();
                return Err(e.to_string());
            }
            Err(_) => return Ok(()),
        }
    }
    let loaded = state
        .audio
        .load_and_play(
            song.context_uri.as_deref(),
            song.track_uri.as_deref(),
            shuffle,
            Some(song.position_ms),
            if song.context_uri.is_none() { &song.uris } else { &[] },
            songs_from,
        )
        .await;
    if let Err(e) = loaded {
        // The session is just ending. The next one plays the song.
        log::warn!("could not load on the current session: {e}");
        state.audio.play_when_connected(song, shuffle).await;
    }
    Ok(())
}

/// A plain "play": goes to the device that holds the song, and otherwise starts it here.
pub(crate) async fn resume_playback(
    app: &AppHandle,
    state: &AppState,
    device_id: Option<&str>,
    on_screen: Option<ResumePoint>,
) -> Result<(), String> {
    if device_id.is_none() {
        // The connection dropped: play the interrupted song as soon as it is back.
        if state.audio.control_pending(Some(true)).await {
            return Ok(());
        }
        if state.audio.is_active_playback().await && state.audio.resume_or_reload().await.is_ok() {
            return Ok(());
        }
        if let Some(heard) = state.audio.hear_jam_again().await {
            return heard.map_err(|e| e.to_string());
        }
    }
    if state
        .audio
        .spclient_device_command(device_id, "resume", None)
        .await
        .is_ok()
    {
        return Ok(());
    }
    if device_id.is_none() {
        // Spotify forgets the active device after a while without music.
        if let Some(song) = state.audio.song_to_wake(on_screen) {
            return play_here(app, state, song, None).await;
        }
    }
    state
        .spotify
        .play(None, None, device_id, None)
        .await
        .map_err(|e| play_error(&e.to_string()))
}

pub(super) fn play_error(message: &str) -> String {
    if message.contains("404") || message.contains("NO_ACTIVE_DEVICE") {
        "Çalacak bir şarkı seçili değil. Bir şarkı veya liste seçip yeniden dene.".to_string()
    } else if message.contains("403") || message.contains("PREMIUM_REQUIRED") {
        "Doğrudan çalma kontrolü için Spotify Premium hesabı gereklidir.".to_string()
    } else {
        message.to_string()
    }
}

#[tauri::command]
pub async fn pause_spotify(
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    if device_id.is_none()
        && state.audio.is_active_playback().await
        && state.audio.pause().await.is_ok()
    {
        return Ok(());
    }
    if device_id.is_none() && state.audio.control_pending(Some(false)).await {
        return Ok(());
    }
    if state
        .audio
        .spclient_device_command(device_id.as_deref(), "pause", None)
        .await
        .is_ok()
    {
        return Ok(());
    }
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
    if device_id.is_none()
        && is_own_player(&state).await
        && state.audio.next().await.is_ok()
    {
        return Ok(());
    }
    if device_id.is_none() && state.audio.has_pending_song() {
        return Err(RECONNECTING_MESSAGE.to_string());
    }
    if state
        .audio
        .spclient_device_command(device_id.as_deref(), "next", None)
        .await
        .is_ok()
        || (device_id.is_none() && state.audio.wake_and_skip(true).await)
    {
        return Ok(());
    }
    state
        .spotify
        .next_track(device_id.as_deref())
        .await
        .map_err(|e| play_error(&e.to_string()))
}

#[tauri::command]
pub async fn previous_track(
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    if device_id.is_none()
        && is_own_player(&state).await
        && state.audio.prev().await.is_ok()
    {
        return Ok(());
    }
    if device_id.is_none() && state.audio.has_pending_song() {
        return Err(RECONNECTING_MESSAGE.to_string());
    }
    if state
        .audio
        .spclient_device_command(device_id.as_deref(), "prev", None)
        .await
        .is_ok()
        || (device_id.is_none() && state.audio.wake_and_skip(false).await)
    {
        return Ok(());
    }
    state
        .spotify
        .previous_track(device_id.as_deref())
        .await
        .map_err(|e| play_error(&e.to_string()))
}

#[tauri::command]
pub async fn set_volume(
    state: State<'_, AppState>,
    volume_percent: u8,
    device_id: Option<String>,
) -> Result<(), String> {
    // Route to local SoftMixer only when targeting local playback (not when controlling a remote device).
    if device_id.is_none()
        && state.audio.is_active_playback().await
        && state.audio.set_volume(volume_percent).await.is_ok()
    {
        return Ok(());
    }
    if device_id.is_none() && state.audio.set_pending_volume(volume_percent).await {
        return Ok(());
    }
    if state
        .audio
        .spclient_device_command(device_id.as_deref(), "volume", Some(u64::from(volume_percent)))
        .await
        .is_ok()
    {
        return Ok(());
    }
    if device_id.is_none()
        && state.audio.is_running().await
        && state.audio.set_volume(volume_percent).await.is_ok()
    {
        return Ok(());
    }
    state
        .spotify
        .set_volume(volume_percent, device_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_private_session(state: State<'_, AppState>) -> bool {
    state.audio.is_private()
}

#[tauri::command]
pub async fn set_private_session(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    state.audio.set_private(on).await;
    if on {
        state.discord.show_song(None);
    }
    Ok(())
}

/// Kept here as well, because the fade also runs while the window is closed.
#[tauri::command]
pub fn set_fade_seconds(state: State<'_, AppState>, seconds: u8) -> Result<(), String> {
    state.audio.set_fade_seconds(seconds);
    state.cache.set_setting(SETTING_FADE_SECONDS, &seconds.to_string()).map_err(|e| e.to_string())
}
