//! The buttons of the player on this computer.

use super::{
    AudioError, LOCAL_DEVICE_NAME, LocalAudioEngine, reconnect, RESUME_CHECK_EVERY, RESUME_CHECKS,
    WAKE_CHECKS,
};
use crate::audio::links::playlist_address;
use crate::audio::reconnect::ResumePoint;
use crate::spotify::SpotifyDevice;
use librespot_connect::{
    LoadContextOptions, LoadRequest, LoadRequestOptions, Options as ConnectLoadOptions,
    PlayingTrack,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

impl LocalAudioEngine {
    /// Loads and starts playing a track or playlist directly via librespot (zero Web API rate limits).
    /// When `shuffle` is `Some(true)` and `track_uri` is `None`, librespot picks a random starting track.
    /// `songs` are played around the song instead of its radio. When they are a list in the order
    /// the user sorted it, `songs_from` is the address of that list, for those who see what is playing.
    pub async fn load_and_play(
        &self,
        context_uri: Option<&str>,
        track_uri: Option<&str>,
        shuffle: Option<bool>,
        position_ms: Option<u32>,
        songs: &[String],
        songs_from: Option<&str>,
    ) -> Result<(), AudioError> {
        let (context_uri, songs_from) = (context_uri.map(playlist_address), songs_from.map(playlist_address));
        let (context_uri, songs_from) = (context_uri.as_deref(), songs_from.as_deref());
        let seek_to = position_ms.unwrap_or(0);
        let pick = self.new_pick();
        self.blocked.starts(context_uri, track_uri);
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;

        let context_options = shuffle.map(|sh| {
            LoadContextOptions::Options(ConnectLoadOptions {
                shuffle: sh,
                ..ConnectLoadOptions::default()
            })
        });

        let mut track_list = Vec::new();
        let request = match (context_uri, track_uri) {
            (Some(ctx), Some(track)) => {
                LoadRequest::from_context_uri(
                    ctx.to_string(),
                    LoadRequestOptions {
                        start_playing: true,
                        seek_to,
                        context_options,
                        playing_track: Some(PlayingTrack::Uri(track.to_string())),
                    },
                )
            }
            (Some(ctx), None) => {
                LoadRequest::from_context_uri(
                    ctx.to_string(),
                    LoadRequestOptions {
                        start_playing: true,
                        context_options,
                        ..LoadRequestOptions::default()
                    },
                )
            }
            (None, Some(track)) => {
                let uris = if songs.len() > 1 {
                    songs.to_vec()
                } else {
                    self.followed_by_radio(vec![track.to_string()]).await
                };
                if !self.is_last_pick(pick) {
                    return Ok(());
                }
                track_list = uris.clone();

                let options = LoadRequestOptions {
                    start_playing: true,
                    seek_to,
                    context_options,
                    playing_track: Some(PlayingTrack::Uri(track.to_string())),
                };
                match songs_from.filter(|_| songs.len() > 1) {
                    Some(list) => LoadRequest::from_tracks_of(list.to_string(), uris, options),
                    None => LoadRequest::from_tracks(uris, options),
                }
            }
            (None, None) => {
                return rt
                    .spirc
                    .play()
                    .map_err(|e| AudioError::ControlFailed(e.to_string()));
            }
        };

        self.recovery.keys().reset();
        *self.recovery.resume() = None;
        // Only a playing song proves that Spirc is still active: after a long pause Spotify takes the
        // role away, at times without telling, and an inactive Spirc ignores the load. A redundant
        // `Activate` costs no more than a log line.
        let already_active = self.status.read().await.is_playing;
        let asked = ResumePoint {
            context_uri: context_uri.map(str::to_string),
            uris: track_list.clone(),
            track_uri: track_uri.map(str::to_string),
            position_ms: seek_to,
            playing: true,
        };
        self.note_source(asked.context_uri.clone(), track_list);
        self.recovery.watch().ask(Some(asked), Instant::now());
        if !already_active {
            let _ = rt.spirc.activate();
        }
        if let Some(sh) = shuffle {
            let _ = rt.spirc.shuffle(sh);
            self.status.write().await.shuffle = sh;
        }
        rt.spirc
            .load(request)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn play(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .play()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    /// Plays the paused song. Loads it again when librespot does not react, because it ignores
    /// "play" once Spotify made another device (or none) the active one.
    pub async fn resume_or_reload(&self) -> Result<(), AudioError> {
        let held = self.capture_resume_point().await;
        let pauses = self.pauses.load(Ordering::Acquire);
        self.play().await?;
        let Some(mut song) = held else {
            return Ok(());
        };
        for _ in 0..RESUME_CHECKS {
            tokio::time::sleep(RESUME_CHECK_EVERY).await;
            if self.status.read().await.is_playing
                || self.pauses.load(Ordering::Acquire) != pauses
                || self.recovery.watch().pending().is_some()
                || self.has_pending_song()
                || !self.is_running().await
            {
                return Ok(());
            }
        }
        log::warn!("play had no effect; loading the song again");
        song.playing = true;
        self.load_resume_point(&song).await
    }

    /// The song to start when no device is active.
    pub fn song_to_wake(&self, on_screen: Option<ResumePoint>) -> Option<ResumePoint> {
        reconnect::song_to_wake(on_screen, self.recovery.parked().clone())
    }

    /// Loads the parked song and then skips from it. False when there is none.
    pub async fn wake_and_skip(&self, forward: bool) -> bool {
        let Some(mut song) = self.recovery.parked().clone() else {
            return false;
        };
        song.playing = true;
        if self.load_resume_point(&song).await.is_err() {
            return false;
        }
        for _ in 0..WAKE_CHECKS {
            tokio::time::sleep(RESUME_CHECK_EVERY).await;
            if self.status.read().await.is_playing {
                let skipped = if forward { self.next().await } else { self.prev().await };
                return skipped.is_ok();
            }
        }
        true
    }

    /// True for a device entry that stands for this app without it playing: this session, or one
    /// that an earlier run left behind.
    pub fn is_own_idle_device(&self, device: &SpotifyDevice, is_playing: bool) -> bool {
        device.id.as_deref() == Some(self.device_id.as_str())
            || (!is_playing && device.name.eq_ignore_ascii_case(LOCAL_DEVICE_NAME))
    }

    pub fn stop_after_song(&self, stop: bool) {
        self.stop_after.store(stop, Ordering::Release);
        self.fade.hush(false);
    }

    pub async fn pause(&self) -> Result<(), AudioError> {
        self.pauses.fetch_add(1, Ordering::AcqRel);
        self.recovery.watch().pause_asked();
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .pause()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn next(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        *self.next_asked.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        // Someone who skips a song wants another one.
        self.play_alone(None);
        rt.spirc
            .next()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn prev(&self) -> Result<(), AudioError> {
        self.blocked.went_back();
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .prev()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn seek(&self, position_ms: u32) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .set_position_ms(position_ms)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))?;
        let is_playing = {
            let mut st = self.status.write().await;
            st.position_ms = position_ms;
            st.is_playing
        };
        let mut tr = self.tracking.write().await;
        if is_playing {
            tr.position_anchor = Some(Instant::now());
        }
        Ok(())
    }

    pub async fn set_volume(&self, percent: u8) -> Result<(), AudioError> {
        let clamped = percent.min(100);
        let raw_vol = percent_to_u16(clamped);
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.mixer.set_volume(raw_vol);
        let is_active = {
            let mut st = self.status.write().await;
            st.volume_percent = clamped;
            st.is_playing || st.current_track_uri.is_some()
        };
        // Only send Spirc volume update when active so idle `Not Active` warnings don't fire. Each
        // one costs two requests, and too many of them make Spotify refuse the song changes as well.
        // Spirc also sets the volume here once more when it gets to it, and while the bar is still
        // moving that would be an old one.
        let pick = self.volume_picks.fetch_add(1, Ordering::AcqRel) + 1;
        if is_active {
            let picks = Arc::clone(&self.volume_picks);
            let (runtime, tracking) = (Arc::clone(&self.runtime), Arc::clone(&self.tracking));
            tokio::spawn(async move {
                tokio::time::sleep(ANNOUNCE_VOLUME_AFTER).await;
                if picks.load(Ordering::Acquire) != pick {
                    return;
                }
                let guard = runtime.read().await;
                let Some(rt) = guard.as_ref() else { return };
                let known = tracking.write().await.announced_volume.replace(raw_vol);
                if known != Some(raw_vol) {
                    let _ = rt.spirc.set_volume(raw_vol);
                }
            });
        }
        Ok(())
    }

    /// How long a song fades out before the next one. 0 turns it off.
    pub fn set_fade_seconds(&self, seconds: u8) {
        self.fade.set_seconds(seconds);
    }

    pub fn is_private(&self) -> bool {
        self.private_session.load(Ordering::SeqCst)
    }

    /// An engine that starts later begins with it, so one that is gone does not matter.
    pub async fn set_private(&self, on: bool) {
        self.private_session.store(on, Ordering::SeqCst);
        if let Some(rt) = self.runtime.read().await.as_ref() {
            let _ = rt.spirc.set_private_session(on);
        }
    }

    pub async fn set_shuffle(&self, enabled: bool) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .shuffle(enabled)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))?;
        self.status.write().await.shuffle = enabled;
        Ok(())
    }

    pub async fn set_repeat(&self, mode: &str) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        match mode {
            "track" => {
                let _ = rt.spirc.repeat(false);
                rt.spirc
                    .repeat_track(true)
                    .map_err(|e| AudioError::ControlFailed(e.to_string()))?;
            }
            "context" => {
                let _ = rt.spirc.repeat_track(false);
                rt.spirc
                    .repeat(true)
                    .map_err(|e| AudioError::ControlFailed(e.to_string()))?;
            }
            _ => {
                let _ = rt.spirc.repeat(false);
                rt.spirc
                    .repeat_track(false)
                    .map_err(|e| AudioError::ControlFailed(e.to_string()))?;
            }
        }
        self.status.write().await.repeat_mode = match mode {
            "track" | "context" => mode.to_string(),
            _ => "off".to_string(),
        };
        Ok(())
    }
}

/// How long the volume bar has to rest before Spotify is told. With less than this, playing with
/// the bar for a while made Spotify refuse everything for some time, song changes included.
pub(super) const ANNOUNCE_VOLUME_AFTER: Duration = Duration::from_millis(1_500);

pub(super) fn percent_to_u16(percent: u8) -> u16 {
    ((u32::from(percent.min(100)) * u32::from(u16::MAX)) / 100) as u16
}

pub(super) fn u16_to_percent(volume: u16) -> u8 {
    ((u32::from(volume) * 100 + u32::from(u16::MAX) / 2) / u32::from(u16::MAX)) as u8
}
