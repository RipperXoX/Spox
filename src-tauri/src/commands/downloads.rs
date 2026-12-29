//! Songs kept on this computer.

use super::AppState;
use crate::audio::NOT_OFFERED;
use crate::extras::lyrics::Song;
use crate::spotify::TrackItem;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedTrackItem {
    pub track: TrackItem,
    pub file_size_bytes: u64,
    pub has_lyrics: bool,
    pub has_cover: bool,
    pub downloaded_at: i64,
    /// There is no file in the chosen quality, so the song streams until it is downloaded again.
    pub missing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadsState {
    pub items: Vec<DownloadedTrackItem>,
    pub total_bytes: u64,
    pub limit_mb: u64,
}

#[tauri::command]
pub async fn get_downloads_state(state: State<'_, AppState>) -> Result<DownloadsState, String> {
    let records = state.cache.list_downloaded_tracks();
    let checked = crate::audio::downloads_checked(&state.cache);
    let usable = crate::audio::usable_downloads(&state.cache, state.audio.get_bitrate_kbps());
    let mut items = Vec::with_capacity(records.len());
    for rec in records {
        if let Ok(track) = serde_json::from_str::<TrackItem>(&rec.track_json) {
            items.push(DownloadedTrackItem {
                missing: checked && !usable.contains(&rec.track_id),
                track,
                file_size_bytes: rec.file_size_bytes,
                has_lyrics: rec.has_lyrics,
                has_cover: rec.has_cover,
                downloaded_at: rec.downloaded_at,
            });
        }
    }
    let limit_mb = crate::audio::audio_cache_limit_mb(
        state
            .cache
            .get_setting(crate::cache::SETTING_AUDIO_CACHE_LIMIT_MB)
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok()),
    );
    let total_bytes = tokio::task::spawn_blocking(crate::audio::audio_cache_dir_size_bytes)
        .await
        .unwrap_or(0);
    Ok(DownloadsState {
        items,
        total_bytes,
        limit_mb,
    })
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub downloaded: usize,
    /// Were on disk before, in the chosen quality.
    pub already: usize,
    /// Failed because Spotify does not offer them here.
    pub not_offered: usize,
    /// Why the last song that failed did.
    pub problem: Option<String>,
    pub stopped: bool,
}

pub(super) fn emit_download_progress(
    app: &AppHandle,
    current: usize,
    total: usize,
    track_name: &str,
    finished_id: Option<&str>,
    active: bool,
) {
    let _ = app.emit(
        "spox://download-progress",
        serde_json::json!({
            "current": current,
            "total": total,
            "trackName": track_name,
            "finishedId": finished_id,
            "active": active
        }),
    );
}

#[tauri::command]
pub async fn download_tracks(
    app: AppHandle,
    state: State<'_, AppState>,
    tracks: Vec<TrackItem>,
    include_lyrics: bool,
    include_covers: bool,
) -> Result<DownloadResult, String> {
    let mut stop = state.download_stop.subscribe();
    let mut result = DownloadResult::default();
    let _turn = tokio::select! {
        biased;
        _ = stop.changed() => {
            result.stopped = true;
            return Ok(result);
        }
        turn = state.download_queue.lock() => turn,
    };

    let kbps = state.audio.get_bitrate_kbps();
    let on_disk = crate::audio::usable_downloads(&state.cache, kbps);
    let requested = tracks.len();
    let todo: Vec<TrackItem> = tracks
        .into_iter()
        .filter(|track| !on_disk.contains(&track.id))
        .collect();
    result.already = requested - todo.len();
    if todo.is_empty() {
        return Ok(result);
    }

    let total = todo.len();
    let mut finished: Option<&str> = None;
    for (idx, track) in todo.iter().enumerate() {
        emit_download_progress(&app, idx + 1, total, &track.name, finished.take(), true);
        let connected = tokio::select! {
            biased;
            _ = stop.changed() => {
                result.stopped = true;
                break;
            }
            connected = state.audio.wait_until_running(std::time::Duration::from_secs(60)) => connected,
        };
        if !connected {
            result.problem = Some("Yerel ses motoru (librespot) aktif değil".into());
            break;
        }
        let stop_reading = stop.clone();
        let done = tokio::select! {
            biased;
            _ = stop.changed() => {
                result.stopped = true;
                break;
            }
            done = download_track(&state, track, kbps, include_lyrics, include_covers, stop_reading) => done,
        };
        match done {
            Ok(()) => {
                result.downloaded += 1;
                finished = Some(&track.id);
            }
            Err(problem) => {
                log::warn!("download failed: {problem}");
                result.not_offered += usize::from(problem == NOT_OFFERED);
                result.problem = Some(problem);
            }
        }
    }
    emit_download_progress(&app, total, total, "", finished, false);

    // With the first download, Eco no longer lowers the quality.
    state.audio.apply_quality(&state.auth, &app).await;
    Ok(result)
}

pub(super) async fn download_track(
    state: &AppState,
    track: &TrackItem,
    kbps: u16,
    include_lyrics: bool,
    include_covers: bool,
    stop: tokio::sync::watch::Receiver<u64>,
) -> Result<(), String> {
    let mut audio = state.audio.precache_track_audio(&track.uri, stop.clone()).await;
    let lost = audio.as_ref().is_err_and(|problem| problem != NOT_OFFERED);
    if lost && !stop.has_changed().unwrap_or(true) {
        // Most failures are a short network problem.
        audio = state.audio.precache_track_audio(&track.uri, stop).await;
    }
    let file_size_bytes = audio?;

    let mut has_lyrics = false;
    if include_lyrics {
        has_lyrics = state.lyrics().find(&Song::from(track)).await.found;
    }

    let mut has_cover = false;
    if include_covers {
        if let Some(cover_url) = &track.album_image_url {
            has_cover = state
                .cache
                .get_or_fetch_cover(&state.http, cover_url)
                .await
                .is_ok();
        }
    }

    let track_json = serde_json::to_string(track).map_err(|e| e.to_string())?;
    state.cache.upsert_downloaded_track(&crate::cache::DownloadedTrackRecord {
        track_id: track.id.clone(),
        track_uri: track.uri.clone(),
        track_json,
        file_size_bytes,
        has_lyrics,
        has_cover,
        downloaded_at: chrono::Utc::now().timestamp(),
        bitrate_kbps: Some(kbps),
    });
    Ok(())
}

/// Stops the running batch and the ones waiting. Finished songs stay.
#[tauri::command]
pub fn stop_downloads(state: State<'_, AppState>) {
    state.download_stop.send_modify(|count| *count += 1);
}

#[tauri::command]
pub fn remove_downloaded_track(state: State<'_, AppState>, track_id: String) {
    state.cache.remove_downloaded_track(&track_id);
    crate::audio::forget_download(&track_id);
}

#[tauri::command]
pub async fn clear_all_downloads(state: State<'_, AppState>) -> Result<(), String> {
    stop_downloads(state.clone());
    let _turn = state.download_queue.lock().await;
    state.cache.clear_downloaded_tracks();
    let _ = tokio::task::spawn_blocking(crate::audio::clear_audio_cache_files).await;
    Ok(())
}

#[tauri::command]
pub async fn set_audio_cache_limit_mb(
    app: AppHandle,
    state: State<'_, AppState>,
    limit_mb: u64,
) -> Result<u64, String> {
    let clamped = crate::audio::audio_cache_limit_mb(Some(limit_mb));
    state
        .cache
        .set_setting(
            crate::cache::SETTING_AUDIO_CACHE_LIMIT_MB,
            &clamped.to_string(),
        )
        .map_err(|e| e.to_string())?;
    // Only restart librespot immediately when idle so changing the cache limit never interrupts playback.
    if state.audio.is_running().await && !state.audio.status().await.is_playing {
        state
            .audio
            .restart_keeping_playback(&state.auth, &app)
            .await;
    }
    Ok(clamped)
}
