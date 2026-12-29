//! What the player of librespot reports, and what follows from it.

use super::{
    ActiveRuntime, audio_item_to_track_item, clear_load_failure, last_librespot_error,
    last_load_failure, LocalAudioEngine, LocalEngineStatus, output, PlaybackTracking,
    u16_to_percent,
};
use crate::audio::key_retry::LoadFailure;
use crate::audio::reconnect::{PendingTrack, Recovery, resume_point, ResumePoint};
use crate::cache::CacheStore;
use crate::cache::history::PlayedBy;
use librespot_core::{Session, SpotifyUri};
use librespot_metadata::{Metadata, Track as MetaTrack};
use librespot_playback::player::PlayerEvent;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

impl LocalAudioEngine {
    pub(super) async fn capture_resume_point(&self) -> Option<ResumePoint> {
        capture_resume_point(&self.status, &self.tracking, &self.recovery).await
    }
}

/// librespot describes a playing song without its album's address. The page gets it with the next
/// position report, at most a second later.
pub(super) async fn add_album_uri(session: Session, status: Arc<RwLock<LocalEngineStatus>>) {
    let Some(track_uri) = status.read().await.current_track_uri.clone() else {
        return;
    };
    let Ok(parsed @ SpotifyUri::Track { .. }) = SpotifyUri::from_uri(&track_uri) else {
        return;
    };
    let Ok(meta) = MetaTrack::get(&session, &parsed).await else {
        return;
    };
    let mut st = status.write().await;
    if let Some(track) = st.current_track.as_mut().filter(|t| t.uri == track_uri) {
        track.album_uri = meta.album.id.to_uri().ok();
    }
}

pub(super) async fn capture_resume_point(
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
    recovery: &Recovery,
) -> Option<ResumePoint> {
    // Still on its way, so the song from before does not matter any more.
    if let Some(song) = recovery.watch().asked_song() {
        return Some(song.clone());
    }
    let anchor = tracking.read().await.position_anchor;
    let current = {
        let st = status.read().await;
        st.current_track_uri.clone().map(|uri| {
            // Positions arrive every second. More than that means the audio had stopped, or the
            // computer was asleep.
            let since = anchor
                .filter(|_| st.is_playing)
                .map_or(0, |at| at.elapsed().as_millis().min(1500) as u32);
            PendingTrack {
                uri,
                position_ms: st.position_ms.saturating_add(since),
                playing: st.is_playing,
            }
        })
    };
    let source = recovery.source();
    let watch = recovery.watch();
    resume_point(source.as_ref(), watch.pending(), current, Instant::now())
}

/// The song and reason when the current song (not a preloaded one) got no decryption key.
pub(super) fn key_failure(recovery: &Recovery, event: &PlayerEvent) -> Option<(ResumePoint, LoadFailure)> {
    let PlayerEvent::Unavailable { track_id, .. } = event else {
        return None;
    };
    let failure = last_load_failure().filter(|failure| failure.is_key_problem())?;
    let uri = track_id.to_uri().ok()?;
    let source = recovery.source();
    let watch = recovery.watch();
    let pending = watch.pending().filter(|track| track.uri == uri)?;
    let song = resume_point(source.as_ref(), Some(pending), None, Instant::now())?;
    Some((song, failure))
}

/// Keeps librespot from trying every following song while Spotify gives out no keys.
pub(super) async fn stop_skipping(runtime: &RwLock<Option<ActiveRuntime>>) {
    if let Some(rt) = runtime.read().await.as_ref() {
        let _ = rt.spirc.disconnect(true);
    }
}

/// Feeds the stall detection and notices other devices taking playback over.
pub(super) fn watch_player_event(recovery: &Recovery, event: &PlayerEvent) {
    let now = Instant::now();
    match event {
        PlayerEvent::Loading {
            track_id,
            position_ms,
            ..
        } => {
            if let Ok(uri) = track_id.to_uri() {
                recovery.watch().loading(uri, *position_ms, now);
            }
        }
        PlayerEvent::Playing { .. } => {
            {
                let mut watch = recovery.watch();
                watch.answered();
                watch.settled(true, now);
            }
            recovery.keys().reset();
            *recovery.resume() = None;
            *recovery.parked() = None;
            clear_load_failure();
        }
        PlayerEvent::EndOfTrack { .. } => {
            let mut watch = recovery.watch();
            watch.settled(false, now);
            // Either the next song or a stop follows right away.
            if !watch.is_unanswered() {
                watch.ask(None, now);
            }
        }
        PlayerEvent::Paused { .. }
        | PlayerEvent::Stopped { .. }
        | PlayerEvent::Unavailable { .. } => {
            let mut watch = recovery.watch();
            watch.answered();
            watch.settled(false, now);
        }
        PlayerEvent::SessionConnected { .. } => {
            // Another device handed playback back, with a list this engine did not load itself.
            let mut source = recovery.source();
            if source.as_ref().is_some_and(|s| s.inactive_since.is_some()) {
                *source = None;
            }
        }
        PlayerEvent::SessionDisconnected { .. } => {
            recovery.watch().answered();
            if let Some(source) = recovery.source().as_mut() {
                source.inactive_since = Some(now);
            }
        }
        _ => recovery.watch().heard(now),
    }
}

/// Where the song is for the ear. What is decoded waits in the output for about half a second, and
/// only the fade, which works on it before that, wants to know the engine's own position.
pub(super) async fn heard_status(
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
    unheard: &output::Unheard,
) -> LocalEngineStatus {
    let anchor = tracking.read().await.position_anchor;
    let mut st = status.read().await.clone();
    if let Some(anchor) = anchor.filter(|_| st.is_playing) {
        let elapsed = anchor.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
        let length = st.current_track.as_ref().map_or(u32::MAX, |t| t.duration_ms.min(u64::from(u32::MAX)) as u32);
        st.position_ms = st.position_ms.saturating_add(elapsed).min(length).saturating_sub(unheard.ms());
    }
    st
}

pub(super) async fn apply_player_event(
    status: &Arc<RwLock<LocalEngineStatus>>,
    tracking: &Arc<RwLock<PlaybackTracking>>,
    cache: Option<&CacheStore>,
    event: PlayerEvent,
) -> Option<&'static str> {
    // Ignore stale track-scoped events belonging to a superseded play request.
    if let Some(req_id) = event.get_play_request_id() {
        let tr = tracking.read().await;
        if let Some(active_id) = tr.active_play_request_id {
            if req_id != active_id {
                return None;
            }
        }
    }

    if let Some(store) = cache {
        match &event {
            PlayerEvent::Playing { .. } => store.song_plays(PlayedBy::Engine, true),
            PlayerEvent::Paused { .. } | PlayerEvent::Stopped { .. } => {
                store.song_plays(PlayedBy::Engine, false);
            }
            PlayerEvent::PositionChanged { .. } => {
                store.song_plays(PlayedBy::Engine, status.read().await.is_playing);
            }
            PlayerEvent::EndOfTrack { .. } => store.song_ended(PlayedBy::Engine),
            _ => {}
        }
    }

    match event {
        PlayerEvent::PlayRequestIdChanged { play_request_id } => {
            let mut tr = tracking.write().await;
            tr.active_play_request_id = Some(play_request_id);
            None
        }
        PlayerEvent::Playing {
            track_id,
            position_ms,
            ..
        } => {
            {
                let mut tr = tracking.write().await;
                tr.is_active = true;
                tr.position_anchor = Some(Instant::now());
            }
            let mut st = status.write().await;
            st.is_playing = true;
            st.position_ms = position_ms;
            st.current_track_uri = track_id.to_uri().ok();
            Some("playing")
        }
        PlayerEvent::Paused {
            track_id,
            position_ms,
            ..
        } => {
            {
                let mut tr = tracking.write().await;
                tr.is_active = true;
                tr.position_anchor = None;
            }
            let mut st = status.write().await;
            st.is_playing = false;
            st.position_ms = position_ms;
            st.current_track_uri = track_id.to_uri().ok();
            Some("paused")
        }
        PlayerEvent::Stopped { .. } => {
            {
                let mut tr = tracking.write().await;
                tr.is_active = false;
                tr.position_anchor = None;
            }
            let mut st = status.write().await;
            st.is_playing = false;
            st.current_track = None;
            st.current_track_uri = None;
            st.position_ms = 0;
            Some("playback_stopped")
        }
        PlayerEvent::PositionCorrection {
            track_id,
            position_ms,
            ..
        }
        | PlayerEvent::Seeked {
            track_id,
            position_ms,
            ..
        }
        | PlayerEvent::PositionChanged {
            track_id,
            position_ms,
            ..
        } => {
            let is_playing = {
                let mut st = status.write().await;
                st.position_ms = position_ms;
                st.current_track_uri = track_id.to_uri().ok();
                st.is_playing
            };
            {
                let mut tr = tracking.write().await;
                tr.position_anchor = if is_playing { Some(Instant::now()) } else { None };
            }
            Some("position_changed")
        }
        PlayerEvent::VolumeChanged { volume } => {
            tracking.write().await.announced_volume = Some(volume);
            let mut st = status.write().await;
            st.volume_percent = u16_to_percent(volume);
            Some("volume_changed")
        }
        PlayerEvent::ShuffleChanged { shuffle } => {
            let mut st = status.write().await;
            st.shuffle = shuffle;
            Some("shuffle_changed")
        }
        PlayerEvent::RepeatChanged { context, track } => {
            let mut st = status.write().await;
            st.repeat_mode = if track {
                "track".to_string()
            } else if context {
                "context".to_string()
            } else {
                "off".to_string()
            };
            Some("repeat_changed")
        }
        PlayerEvent::TrackChanged { audio_item } => {
            let track = audio_item_to_track_item(&audio_item);
            if let Some(store) = cache {
                store.song_started(PlayedBy::Engine, &track);
            }
            {
                let mut tr = tracking.write().await;
                tr.is_active = true;
            }
            let mut st = status.write().await;
            st.current_track_uri = Some(track.uri.clone());
            st.current_track = Some(track);
            st.position_ms = 0;
            st.last_error = None;
            Some("track_changed")
        }
        PlayerEvent::Unavailable { .. } => {
            let message = match last_load_failure() {
                Some(failure) => failure.message().to_string(),
                None => last_librespot_error().map_or_else(
                    || LoadFailure::NotAvailable.message().to_string(),
                    |e| format!("Çalma hatası: {e}"),
                ),
            };
            status.write().await.last_error = Some(message);
            Some("unavailable")
        }
        _ => None,
    }
}
