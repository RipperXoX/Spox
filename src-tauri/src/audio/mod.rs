//! Local native Rust audio playback engine powered by librespot 0.8 (Rodio + Spotify Connect).
//! Plays audio directly inside Spox with minimal RAM/CPU even when the official Spotify app is closed.

use librespot_connect::{ConnectConfig, Spirc};
use librespot_core::authentication::Credentials;
use librespot_core::cache::Cache;
use librespot_core::config::DeviceType;
use librespot_core::{Session, SessionConfig};
use librespot_playback::audio_backend;
use librespot_playback::config::{AudioFormat, Bitrate, PlayerConfig};
use librespot_playback::mixer::{self, MixerConfig};
use librespot_playback::player::{Player, PlayerEvent};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use thiserror::Error;
use tokio::sync::RwLock;

pub const LOCAL_DEVICE_NAME: &str = "Spox";
pub const LOCAL_PLAYER_EVENT_NAME: &str = "spox://local-player";
const AUDIO_CACHE_LIMIT_BYTES: u64 = 256 * 1024 * 1024; // 256 MB bounded disk cache

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Yerel ses çıkış motoru (rodio) bulunamadı")]
    BackendUnavailable,
    #[error("Ses mikseri başlatılamadı: {0}")]
    MixerInit(String),
    #[error("Spotify Connect yerel oturumu başlatılamadı: {0}")]
    ConnectInit(String),
    #[error("Yerel ses motoru şu anda çalışmıyor")]
    NotRunning,
    #[error("Oynatma komutu başarısız: {0}")]
    ControlFailed(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEngineStatus {
    pub running: bool,
    pub device_name: String,
    pub is_playing: bool,
    pub volume_percent: u8,
    pub position_ms: u32,
    pub current_track_uri: Option<String>,
    pub last_error: Option<String>,
}

impl Default for LocalEngineStatus {
    fn default() -> Self {
        Self {
            running: false,
            device_name: LOCAL_DEVICE_NAME.to_string(),
            is_playing: false,
            volume_percent: 70,
            position_ms: 0,
            current_track_uri: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlayerPayload {
    pub event_type: String,
    pub status: LocalEngineStatus,
}

struct ActiveRuntime {
    spirc: Spirc,
    session: Session,
}

pub struct LocalAudioEngine {
    runtime: RwLock<Option<ActiveRuntime>>,
    status: Arc<RwLock<LocalEngineStatus>>,
}

impl Default for LocalAudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalAudioEngine {
    pub fn new() -> Self {
        Self {
            runtime: RwLock::new(None),
            status: Arc::new(RwLock::new(LocalEngineStatus::default())),
        }
    }

    pub async fn status(&self) -> LocalEngineStatus {
        self.status.read().await.clone()
    }

    pub async fn is_running(&self) -> bool {
        self.runtime.read().await.is_some()
    }

    pub async fn start(
        &self,
        access_token: &str,
        app_handle: Option<AppHandle>,
    ) -> Result<LocalEngineStatus, AudioError> {
        if self.runtime.read().await.is_some() {
            return Ok(self.status().await);
        }

        let cache = build_audio_cache();
        let session = Session::new(SessionConfig::default(), cache);

        let sink_builder = audio_backend::find(None).ok_or(AudioError::BackendUnavailable)?;
        let mixer_builder = mixer::find(None).ok_or_else(|| {
            AudioError::MixerInit("Varsayılan SoftMixer bulunamadı".to_string())
        })?;
        let mixer = mixer_builder(MixerConfig::default())
            .map_err(|e| AudioError::MixerInit(e.to_string()))?;

        let player_config = PlayerConfig {
            bitrate: Bitrate::Bitrate320,
            normalisation: true,
            ..PlayerConfig::default()
        };
        let audio_format = AudioFormat::default();

        let player = Player::new(
            player_config,
            session.clone(),
            mixer.get_soft_volume(),
            move || sink_builder(None, audio_format),
        );

        let mut event_channel = player.get_player_event_channel();

        let initial_volume_pct = self.status.read().await.volume_percent;
        let connect_config = ConnectConfig {
            name: LOCAL_DEVICE_NAME.to_string(),
            device_type: DeviceType::Computer,
            initial_volume: percent_to_u16(initial_volume_pct),
            ..ConnectConfig::default()
        };

        let credentials = Credentials::with_access_token(access_token);
        let (spirc, spirc_task) = Spirc::new(
            connect_config,
            session.clone(),
            credentials,
            player,
            mixer,
        )
        .await
        .map_err(|e| AudioError::ConnectInit(e.to_string()))?;

        {
            let mut st = self.status.write().await;
            st.running = true;
            st.last_error = None;
        }

        let status_for_events = Arc::clone(&self.status);
        let app_for_events = app_handle.clone();
        tokio::spawn(async move {
            while let Some(event) = event_channel.recv().await {
                let event_type = apply_player_event(&status_for_events, event).await;
                if let (Some(kind), Some(handle)) = (event_type, app_for_events.as_ref()) {
                    let snapshot = status_for_events.read().await.clone();
                    let _ = handle.emit(
                        LOCAL_PLAYER_EVENT_NAME,
                        LocalPlayerPayload {
                            event_type: kind.to_string(),
                            status: snapshot,
                        },
                    );
                }
            }
        });

        let status_for_spirc = Arc::clone(&self.status);
        let app_for_spirc = app_handle.clone();
        tokio::spawn(async move {
            spirc_task.await;
            let mut st = status_for_spirc.write().await;
            st.running = false;
            st.is_playing = false;
            let snapshot = st.clone();
            drop(st);
            if let Some(handle) = app_for_spirc {
                let _ = handle.emit(
                    LOCAL_PLAYER_EVENT_NAME,
                    LocalPlayerPayload {
                        event_type: "stopped".to_string(),
                        status: snapshot,
                    },
                );
            }
        });

        *self.runtime.write().await = Some(ActiveRuntime { spirc, session });

        let snapshot = self.status().await;
        if let Some(handle) = app_handle {
            let _ = handle.emit(
                LOCAL_PLAYER_EVENT_NAME,
                LocalPlayerPayload {
                    event_type: "started".to_string(),
                    status: snapshot.clone(),
                },
            );
        }

        Ok(snapshot)
    }

    pub async fn activate(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .activate()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn play(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .play()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn pause(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .pause()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn play_pause(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .play_pause()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn next(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .next()
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn prev(&self) -> Result<(), AudioError> {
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
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    pub async fn set_volume(&self, percent: u8) -> Result<(), AudioError> {
        let clamped = percent.min(100);
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .set_volume(percent_to_u16(clamped))
            .map_err(|e| AudioError::ControlFailed(e.to_string()))?;
        self.status.write().await.volume_percent = clamped;
        Ok(())
    }

    pub async fn shutdown(&self) {
        let taken = self.runtime.write().await.take();
        if let Some(rt) = taken {
            let _ = rt.spirc.shutdown();
            rt.session.shutdown();
        }
        let mut st = self.status.write().await;
        st.running = false;
        st.is_playing = false;
    }
}

async fn apply_player_event(
    status: &Arc<RwLock<LocalEngineStatus>>,
    event: PlayerEvent,
) -> Option<&'static str> {
    match event {
        PlayerEvent::Playing {
            track_id,
            position_ms,
            ..
        } => {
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
            let mut st = status.write().await;
            st.is_playing = false;
            st.position_ms = position_ms;
            st.current_track_uri = track_id.to_uri().ok();
            Some("paused")
        }
        PlayerEvent::Stopped { .. } => {
            let mut st = status.write().await;
            st.is_playing = false;
            Some("stopped")
        }
        PlayerEvent::PositionCorrection {
            track_id,
            position_ms,
            ..
        } => {
            let mut st = status.write().await;
            st.position_ms = position_ms;
            st.current_track_uri = track_id.to_uri().ok();
            Some("position_changed")
        }
        PlayerEvent::VolumeChanged { volume } => {
            let mut st = status.write().await;
            st.volume_percent = u16_to_percent(volume);
            Some("volume_changed")
        }
        PlayerEvent::TrackChanged { .. } => Some("track_changed"),
        _ => None,
    }
}

fn build_audio_cache() -> Option<Cache> {
    let base = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Spox")
        .join("audio");
    let volume_dir = base.join("volume");
    let files_dir = base.join("files");
    Cache::new(
        None,
        Some(volume_dir),
        Some(files_dir),
        Some(AUDIO_CACHE_LIMIT_BYTES),
    )
    .ok()
}

fn percent_to_u16(percent: u8) -> u16 {
    ((u32::from(percent.min(100)) * u32::from(u16::MAX)) / 100) as u16
}

fn u16_to_percent(volume: u16) -> u8 {
    ((u32::from(volume) * 100 + u32::from(u16::MAX) / 2) / u32::from(u16::MAX)) as u8
}
