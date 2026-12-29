//! What plays next.

use super::AppState;
use crate::spotify::QueueState;
use tauri::State;

/// `playing` is the song on screen.
#[tauri::command]
pub async fn get_queue(
    state: State<'_, AppState>,
    playing: Option<String>,
) -> Result<QueueState, String> {
    state.audio.fetch_queue(playing.as_deref()).await
}

#[tauri::command]
pub async fn add_to_queue(
    state: State<'_, AppState>,
    track_uris: Vec<String>,
    first: bool,
) -> Result<(), String> {
    let added = match track_uris.as_slice() {
        [] => return Ok(()),
        [song] if !first => state.audio.add_to_play_queue(song).await,
        songs => state.audio.add_all_to_play_queue(songs, first).await,
    };
    let Err(direct) = added else { return Ok(()) };
    log::warn!("queue: {direct}");
    if first {
        return Err(direct);
    }
    for song in &track_uris {
        state.spotify.add_to_queue(song).await.map_err(|_| direct.clone())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn move_queue_track(
    state: State<'_, AppState>,
    track_uri: String,
    from_index: usize,
    to_index: usize,
) -> Result<(), String> {
    state.audio.move_in_queue(from_index, to_index, &track_uri).await
}

#[tauri::command]
pub async fn jump_in_queue(
    state: State<'_, AppState>,
    track_uri: String,
    index: usize,
) -> Result<(), String> {
    state.audio.jump_in_queue(index, &track_uri).await
}

#[tauri::command]
pub async fn remove_queue_track(
    state: State<'_, AppState>,
    track_uri: String,
    index: usize,
) -> Result<(), String> {
    state.audio.remove_from_queue(index, &track_uri).await
}

#[tauri::command]
pub async fn clear_queue(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.clear_play_queue().await
}
