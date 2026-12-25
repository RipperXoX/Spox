//! Local native Rust audio playback engine powered by librespot 0.8 (Rodio + Spotify Connect)
//! plus zero-rate-limit Spotify SpClient metadata/playlist access and 10-band Biquad EQ.

pub mod eq;
mod key_retry;
mod downloads;
pub mod reconnect;

use crate::audio::eq::{AudioLevels, AudioMeter, EqConfig, EqSink, SharedEqState};
use crate::audio::key_retry::{KeyStep, LoadFailure};
use crate::audio::reconnect::{
    resume_point, ConnectionPhase, LoadedSource, PendingTrack, Recovery, ResumePoint,
};
use crate::auth::{AuthError, AuthManager};
use crate::cache::CacheStore;
use futures_util::StreamExt;
use std::collections::HashMap;
use crate::spotify::{
    AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, FriendActivityItem, NotificationItem,
    PagedTracks, PlaylistSummary, PodcastEpisode, PodcastShow, ProfilePerson, SearchResults,
    SpotifyDevice, SpotifyUser, TrackItem, UserProfileView,
};
use librespot_connect::{
    ConnectConfig, LoadContextOptions, LoadRequest, LoadRequestOptions,
    Options as ConnectLoadOptions, PlayingTrack, Spirc,
};
use librespot_core::authentication::Credentials;
use librespot_core::cache::Cache;
use librespot_core::config::DeviceType;
use librespot_core::dealer::protocol::PayloadValue;
use librespot_core::error::ErrorKind;
use librespot_core::spotify_id::SpotifyId;
use librespot_core::{Session, SessionConfig, SpotifyUri};
use librespot_metadata::audio::{AudioItem, UniqueFields};
use librespot_metadata::{
    Album as MetaAlbum, Artist as MetaArtist, Episode as MetaEpisode, Metadata,
    Playlist as MetaPlaylist, Show as MetaShow, Track as MetaTrack,
};
use librespot_playback::audio_backend;
use librespot_playback::config::{AudioFormat, Bitrate, PlayerConfig};
use librespot_playback::mixer::{self, Mixer, MixerConfig};
use librespot_playback::config::VolumeCtrl;
use librespot_playback::player::{Player, PlayerEvent};
use librespot_protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
use librespot_protocol::extension_kind::ExtensionKind;
use librespot_protocol::metadata::{
    Album as ProtoAlbum, Episode as ProtoEpisode, Show as ProtoShow, Track as ProtoTrack,
};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::{EnumOrUnknown, Message};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use thiserror::Error;
use tokio::sync::{mpsc, Mutex, RwLock, Semaphore};

pub const LOCAL_DEVICE_NAME: &str = "Spox";
pub const LOCAL_PLAYER_EVENT_NAME: &str = "spox://local-player";
const DEFAULT_AUDIO_CACHE_LIMIT_MB: u64 = 1024; // 1 GB default bounded encrypted audio cache

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Yerel ses çıkış motoru (rodio) bulunamadı")]
    BackendUnavailable,
    #[error("Ses mikseri başlatılamadı: {0}")]
    MixerInit(String),
    #[error("Spotify Connect yerel oturumu başlatılamadı: {0}")]
    ConnectInit(String),
    #[error("Spotify oturumu reddetti: {0}")]
    Rejected(String),
    #[error("Oturum açılmadı")]
    SignedOut,
    #[error("Yerel ses motoru şu anda çalışmıyor")]
    NotRunning,
    #[error("Oynatma komutu başarısız: {0}")]
    ControlFailed(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEngineStatus {
    pub running: bool,
    pub connection: ConnectionPhase,
    pub device_name: String,
    pub is_playing: bool,
    pub shuffle: bool,
    pub repeat_mode: String,
    pub volume_percent: u8,
    pub bitrate_kbps: u16,
    pub position_ms: u32,
    pub current_track_uri: Option<String>,
    pub current_track: Option<TrackItem>,
    pub last_error: Option<String>,
}

impl Default for LocalEngineStatus {
    fn default() -> Self {
        Self {
            running: false,
            connection: ConnectionPhase::Stopped,
            device_name: LOCAL_DEVICE_NAME.to_string(),
            is_playing: false,
            shuffle: false,
            repeat_mode: "off".to_string(),
            volume_percent: 70,
            bitrate_kbps: 320,
            position_ms: 0,
            current_track_uri: None,
            current_track: None,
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
    generation: u64,
    spirc: Spirc,
    session: Session,
    mixer: Arc<dyn Mixer>,
}

#[derive(Default)]
struct PlaybackTracking {
    /// The volume Spotify knows. A fade differs from it for a while.
    announced_volume: Option<u16>,
    is_active: bool,
    position_anchor: Option<Instant>,
    active_play_request_id: Option<u64>,
}

struct LikedCacheEntry {
    username: String,
    fetched_at: Instant,
    uris: Vec<String>,
}

const LIKED_MEMORY_TTL_SECS: u64 = 300;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(45);
/// How often a running session is checked for having died or gone silent.
const SESSION_CHECK_EVERY: Duration = Duration::from_secs(2);
/// How long a dead session gets to wind down before it is dropped.
const SESSION_END_GRACE: Duration = Duration::from_secs(3);
const ECO_KBPS: u16 = 160;
const USER_NAME_TTL: i64 = 30 * 24 * 60 * 60;

pub struct LocalAudioEngine {
    lifecycle_lock: Mutex<()>,
    generation: Arc<AtomicU64>,
    runtime: Arc<RwLock<Option<ActiveRuntime>>>,
    status: Arc<RwLock<LocalEngineStatus>>,
    tracking: Arc<RwLock<PlaybackTracking>>,
    eq_state: Arc<SharedEqState>,
    meter: Arc<AudioMeter>,
    /// The quality the user chose. Downloads are always made in it.
    bitrate: Arc<AtomicU16>,
    eco_quality: AtomicBool,
    /// The quality the running engine was started with.
    running_kbps: AtomicU16,
    http: reqwest::Client,
    cache: Option<Arc<CacheStore>>,
    liked_uris_cache: RwLock<Option<LikedCacheEntry>>,
    local_queue: Arc<RwLock<Vec<TrackItem>>>,
    friend_activity: Arc<RwLock<HashMap<String, FriendActivityItem>>>,
    recovery: Arc<Recovery>,
    key_retry: mpsc::UnboundedSender<Duration>,
    key_retry_due: Mutex<mpsc::UnboundedReceiver<Duration>>,
    /// Kept for the life of the app, so a reconnect does not leave a ghost "Spox" device behind.
    device_id: String,
}

impl Default for LocalAudioEngine {
    fn default() -> Self {
        Self::new(reqwest::Client::new(), EqConfig::default(), 320, None)
    }
}

impl LocalAudioEngine {
    pub fn new(
        http: reqwest::Client,
        initial_eq: EqConfig,
        initial_bitrate: u16,
        cache: Option<Arc<CacheStore>>,
    ) -> Self {
        let normalized_kbps = normalize_bitrate_kbps(initial_bitrate);
        let status = LocalEngineStatus {
            bitrate_kbps: normalized_kbps,
            ..LocalEngineStatus::default()
        };
        let (key_retry, key_retry_due) = mpsc::unbounded_channel();
        Self {
            lifecycle_lock: Mutex::new(()),
            generation: Arc::new(AtomicU64::new(0)),
            runtime: Arc::new(RwLock::new(None)),
            status: Arc::new(RwLock::new(status)),
            tracking: Arc::new(RwLock::new(PlaybackTracking::default())),
            eq_state: Arc::new(SharedEqState::new(initial_eq)),
            meter: Arc::new(AudioMeter::default()),
            bitrate: Arc::new(AtomicU16::new(normalized_kbps)),
            eco_quality: AtomicBool::new(false),
            running_kbps: AtomicU16::new(normalized_kbps),
            http,
            cache,
            liked_uris_cache: RwLock::new(None),
            local_queue: Arc::new(RwLock::new(Vec::new())),
            friend_activity: Arc::new(RwLock::new(HashMap::new())),
            recovery: Arc::new(Recovery::default()),
            key_retry,
            key_retry_due: Mutex::new(key_retry_due),
            device_id: SessionConfig::default().device_id,
        }
    }

    pub fn get_bitrate_kbps(&self) -> u16 {
        self.bitrate.load(Ordering::Acquire)
    }

    pub async fn set_bitrate_kbps(&self, kbps: u16) -> u16 {
        let normalized = normalize_bitrate_kbps(kbps);
        self.bitrate.store(normalized, Ordering::Release);
        normalized
    }

    pub fn set_eco_quality(&self, enabled: bool) {
        self.eco_quality.store(enabled, Ordering::Release);
    }

    fn wanted_kbps(&self) -> u16 {
        playback_kbps(
            self.get_bitrate_kbps(),
            self.eco_quality.load(Ordering::Acquire),
            !downloads::protected_tracks(&audio_files_dir()).is_empty(),
        )
    }

    /// Restarts the engine if it runs in another quality than it should.
    pub async fn apply_quality(&self, auth: &AuthManager, app: &AppHandle) {
        // A start in progress has already picked its quality, so let it finish first.
        drop(self.lifecycle_lock.lock().await);
        if self.is_running().await
            && self.running_kbps.load(Ordering::Acquire) != self.wanted_kbps()
        {
            self.restart_keeping_playback(auth, app).await;
        }
    }

    pub async fn local_queue_snapshot(&self) -> (Option<TrackItem>, Vec<TrackItem>) {
        let st = self.status.read().await;
        let current = st.current_track.clone();
        let current_uri = st.current_track_uri.clone();
        drop(st);

        let q = self.local_queue.read().await;
        if q.is_empty() {
            return (current, Vec::new());
        }
        if let Some(ref cur_uri) = current_uri {
            if let Some(pos) = q.iter().position(|t| &t.uri == cur_uri) {
                return (current, q[pos + 1..].to_vec());
            }
        }
        (current, q.clone())
    }

    /// Resolves a track URI via zero-429 SpClient metadata and appends it to the live local queue.
    pub async fn enqueue_local_track(&self, track_uri: &str) -> Result<TrackItem, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let parsed = SpotifyUri::from_uri(track_uri).map_err(|e| e.to_string())?;
        let meta = MetaTrack::get(&session, &parsed)
            .await
            .map_err(|e| e.to_string())?;
        let item = meta_track_to_item(meta);
        self.local_queue.write().await.push(item.clone());
        Ok(item)
    }

    pub async fn move_local_queue_track(&self, from_idx: usize, to_idx: usize) {
        let current_uri = self.status.read().await.current_track_uri.clone();
        let mut q = self.local_queue.write().await;
        let base = current_uri
            .as_ref()
            .and_then(|cur| q.iter().position(|t| &t.uri == cur))
            .map(|p| p + 1)
            .unwrap_or(0);
        let src = base + from_idx;
        let dst = base + to_idx;
        if src < q.len() && dst < q.len() && src != dst {
            let item = q.remove(src);
            q.insert(dst, item);
        }
    }

    pub async fn remove_local_queue_track(&self, idx: usize) {
        let current_uri = self.status.read().await.current_track_uri.clone();
        let mut q = self.local_queue.write().await;
        let base = current_uri
            .as_ref()
            .and_then(|cur| q.iter().position(|t| &t.uri == cur))
            .map(|p| p + 1)
            .unwrap_or(0);
        let target = base + idx;
        if target < q.len() {
            q.remove(target);
        }
    }

    pub async fn clear_local_queue(&self) {
        self.local_queue.write().await.clear();
    }

    pub fn set_visualizer_active(&self, active: bool) {
        self.meter.set_active(active);
    }

    pub fn audio_levels(&self) -> AudioLevels {
        self.meter.snapshot()
    }

    pub fn get_eq_config(&self) -> EqConfig {
        self.eq_state.get()
    }

    pub fn set_eq_config(&self, next: EqConfig) -> EqConfig {
        self.eq_state.update(next)
    }

    pub async fn status(&self) -> LocalEngineStatus {
        let mut st = self.status.read().await.clone();
        let tracking = self.tracking.read().await;
        if st.is_playing {
            if let Some(anchor) = tracking.position_anchor {
                let elapsed = anchor.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
                let extrapolated = st.position_ms.saturating_add(elapsed);
                if let Some(ref track) = st.current_track {
                    let dur = track.duration_ms.min(u64::from(u32::MAX)) as u32;
                    st.position_ms = extrapolated.min(dur);
                } else {
                    st.position_ms = extrapolated;
                }
            }
        }
        st
    }

    pub async fn is_running(&self) -> bool {
        self.runtime.read().await.is_some()
    }

    /// A reconnect or a quality change takes the engine away for a few seconds.
    pub async fn wait_until_running(&self, limit: Duration) -> bool {
        let running = async {
            while !self.is_running().await {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        };
        tokio::time::timeout(limit, running).await.is_ok()
    }

    /// True only when the local librespot engine is running AND is currently the active Connect device.
    pub async fn is_active_playback(&self) -> bool {
        if self.runtime.read().await.is_none() {
            return false;
        }
        let tracking = self.tracking.read().await;
        if tracking.is_active {
            return true;
        }
        let st = self.status.read().await;
        st.is_playing && st.current_track.is_some()
    }

    /// Marks local playback inactive (e.g. right after transferring playback to a remote Spotify Connect device).
    pub async fn mark_remote_active(&self) {
        self.recovery.keys().reset();
        *self.recovery.resume() = None;
        *self.recovery.source() = None;
        {
            let mut tr = self.tracking.write().await;
            tr.is_active = false;
            tr.position_anchor = None;
        }
        let mut st = self.status.write().await;
        st.is_playing = false;
        st.current_track = None;
        st.current_track_uri = None;
        st.position_ms = 0;
    }

    pub async fn session(&self) -> Option<Session> {
        self.runtime.read().await.as_ref().map(|rt| rt.session.clone())
    }

    /// Starts the engine if needed and picks up interrupted playback. When it cannot connect, the
    /// supervisor keeps trying in the background.
    pub async fn ensure_running(
        &self,
        auth: &AuthManager,
        app: &AppHandle,
    ) -> Result<LocalEngineStatus, AudioError> {
        self.connect_only(auth, app).await?;
        self.resume_pending().await;
        Ok(self.status().await)
    }

    /// Like `ensure_running`, but leaves interrupted playback alone.
    pub async fn connect_only(
        &self,
        auth: &AuthManager,
        app: &AppHandle,
    ) -> Result<(), AudioError> {
        if !self.is_running().await {
            if !self.recovery.is_pending() {
                self.set_phase(ConnectionPhase::Connecting, Some(app)).await;
            }
            if let Err(e) = self.connect(auth, app, false).await {
                if matches!(e, AudioError::SignedOut) {
                    self.set_phase(ConnectionPhase::Stopped, Some(app)).await;
                } else {
                    self.set_phase(ConnectionPhase::Reconnecting, Some(app)).await;
                    self.recovery.set_pending(true);
                    self.recovery.wake();
                }
                return Err(e);
            }
        }
        Ok(())
    }

    /// Restarts the engine (e.g. for a new audio setting) and continues where it was.
    pub async fn restart_keeping_playback(&self, auth: &AuthManager, app: &AppHandle) {
        let point = self.capture_resume_point().await;
        let (shuffle, repeat_mode) = {
            let st = self.status.read().await;
            (st.shuffle, st.repeat_mode.clone())
        };
        self.shutdown().await;
        {
            let mut st = self.status.write().await;
            st.shuffle = shuffle;
            st.repeat_mode = repeat_mode;
        }
        *self.recovery.resume() = point;
        let _ = self.ensure_running(auth, app).await;
    }

    async fn connect(
        &self,
        auth: &AuthManager,
        app: &AppHandle,
        only_if_pending: bool,
    ) -> Result<(), AudioError> {
        let token = match auth.get_valid_access_token().await {
            Ok(token) => token,
            Err(AuthError::NotAuthenticated) => return Err(AudioError::SignedOut),
            Err(e) => return Err(AudioError::ConnectInit(e.to_string())),
        };
        self.start(&token, Some(app.clone()), only_if_pending)
            .await
            .map(|_| ())
    }

    pub async fn set_phase(&self, phase: ConnectionPhase, app: Option<&AppHandle>) {
        {
            let mut st = self.status.write().await;
            if st.connection == phase {
                return;
            }
            st.connection = phase;
        }
        log::warn!("connection: {phase:?}");
        if let Some(handle) = app {
            let _ = handle.emit(
                LOCAL_PLAYER_EVENT_NAME,
                LocalPlayerPayload {
                    event_type: "connection_changed".to_string(),
                    status: self.status().await,
                },
            );
        }
    }

    /// True while a song waits for the connection to come back.
    pub fn has_pending_song(&self) -> bool {
        self.recovery.resume().is_some()
    }

    /// Remembers the volume for the next session while there is none.
    pub async fn set_pending_volume(&self, percent: u8) -> bool {
        if !self.recovery.is_pending() {
            return false;
        }
        self.status.write().await.volume_percent = percent.min(100);
        true
    }

    /// Looks for a connection right away instead of waiting for the next scheduled attempt.
    pub async fn retry_now(&self) {
        if self.status.read().await.connection == ConnectionPhase::Failed {
            self.recovery.set_pending(true);
        }
        self.recovery.wake();
    }

    /// Ends a session that is known to be dead, so its replacement starts now.
    async fn end_session(&self) {
        if let Some(session) = self.session().await {
            session.shutdown();
        }
    }

    async fn capture_resume_point(&self) -> Option<ResumePoint> {
        capture_resume_point(&self.status, &self.tracking, &self.recovery).await
    }

    pub fn forget_pending(&self) {
        *self.recovery.resume() = None;
    }

    /// Remembers what to play once the engine is back.
    pub async fn play_when_connected(&self, point: ResumePoint, shuffle: Option<bool>) {
        if let Some(shuffle) = shuffle {
            self.status.write().await.shuffle = shuffle;
        }
        *self.recovery.resume() = Some(point);
    }

    fn set_pending_playing(&self, playing: Option<bool>) -> bool {
        let mut resume = self.recovery.resume();
        let Some(point) = resume.as_mut() else {
            return false;
        };
        point.playing = playing.unwrap_or(!point.playing);
        true
    }

    /// Plays or pauses the song waiting for the connection or for its key (`None` toggles).
    /// False when there is none.
    pub async fn control_pending(self: &Arc<Self>, playing: Option<bool>) -> bool {
        if !self.set_pending_playing(playing) {
            return false;
        }
        if !self.recovery.resume().as_ref().is_some_and(|song| song.playing) {
            return true;
        }
        if self.is_running().await {
            let audio = Arc::clone(self);
            tokio::spawn(async move { audio.resume_pending().await });
        } else {
            self.retry_now().await;
        }
        true
    }

    /// Runs for the whole life of the app.
    pub async fn retry_missing_keys(self: Arc<Self>) {
        while let Some(delay) = self.key_retry_due.lock().await.recv().await {
            tokio::time::sleep(delay).await;
            self.retry_key().await;
        }
    }

    /// Tries a song again that got no decryption key.
    async fn retry_key(&self) {
        // Not waiting any more once another song plays or the user chose something else.
        let waiting = self.recovery.keys().take().is_some();
        if waiting {
            self.resume_pending().await;
        }
    }

    /// Loads the interrupted song on the new session, unless another device took over meanwhile.
    async fn resume_pending(&self) {
        if self.recovery.resume().is_none() {
            return;
        }
        let taken_over = self
            .fetch_spclient_devices()
            .await
            .is_ok_and(|devices| devices.iter().any(|d| d.is_active));
        // Taken only now, so a pause during the check still counts.
        let Some(point) = self.recovery.resume().take() else {
            return;
        };
        if taken_over {
            log::warn!("not resuming: another device is playing");
            return;
        }
        log::warn!("resuming: {point:?}");
        if self.load_resume_point(&point).await.is_err() {
            self.recovery.resume().get_or_insert(point);
            return;
        }
        let Some(expected) = point.track_uri.clone().filter(|_| point.context_uri.is_some()) else {
            return;
        };
        // A song that is no longer in its context (autoplay, edited playlist) makes librespot
        // start the context from the top. Load the song on its own then.
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if !self.is_running().await {
                return;
            }
            let loaded = self.status.read().await.current_track_uri.clone();
            let Some(loaded) = loaded else { continue };
            if loaded != expected {
                let single = ResumePoint {
                    context_uri: None,
                    uris: vec![expected],
                    ..point
                };
                let _ = self.load_resume_point(&single).await;
            }
            return;
        }
    }

    async fn load_resume_point(&self, point: &ResumePoint) -> Result<(), AudioError> {
        let options = {
            let st = self.status.read().await;
            ConnectLoadOptions {
                shuffle: st.shuffle,
                repeat: st.repeat_mode == "context",
                repeat_track: st.repeat_mode == "track",
            }
        };
        let options = LoadRequestOptions {
            start_playing: point.playing,
            seek_to: point.position_ms,
            context_options: Some(LoadContextOptions::Options(options)),
            playing_track: point.track_uri.clone().map(PlayingTrack::Uri),
        };
        let request = match &point.context_uri {
            Some(ctx) => LoadRequest::from_context_uri(ctx.clone(), options),
            None => LoadRequest::from_tracks(point.uris.clone(), options),
        };
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        self.note_source(point.context_uri.clone(), point.uris.clone());
        if let Some(uri) = point.track_uri.clone() {
            self.recovery.watch().expect(
                PendingTrack {
                    uri,
                    position_ms: point.position_ms,
                    playing: point.playing,
                },
                Instant::now(),
            );
        }
        let _ = rt.spirc.activate();
        rt.spirc
            .load(request)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    fn note_source(&self, context_uri: Option<String>, uris: Vec<String>) {
        *self.recovery.source() = Some(LoadedSource {
            context_uri,
            uris,
            inactive_since: None,
        });
    }

    async fn start(
        &self,
        access_token: &str,
        app_handle: Option<AppHandle>,
        only_if_pending: bool,
    ) -> Result<LocalEngineStatus, AudioError> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        if self.runtime.read().await.is_some() {
            return Ok(self.status().await);
        }
        // Signed out or stopped while this attempt was waiting.
        if only_if_pending && !self.recovery.is_pending() {
            return Err(AudioError::NotRunning);
        }

        let my_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;

        let limit_mb = self
            .cache
            .as_ref()
            .and_then(|c| c.get_setting(crate::cache::SETTING_AUDIO_CACHE_LIMIT_MB).ok().flatten())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(DEFAULT_AUDIO_CACHE_LIMIT_MB)
            .clamp(256, 10240);
        let cache = build_audio_cache(limit_mb);
        let session = Session::new(
            SessionConfig {
                device_id: self.device_id.clone(),
                ..SessionConfig::default()
            },
            cache,
        );

        let sink_builder = audio_backend::find(None).ok_or(AudioError::BackendUnavailable)?;
        let mixer_builder = mixer::find(None).ok_or_else(|| {
            AudioError::MixerInit("Varsayılan SoftMixer bulunamadı".to_string())
        })?;
        let mixer_config = MixerConfig {
            volume_ctrl: VolumeCtrl::Log(45.0),
            ..MixerConfig::default()
        };
        let mixer = mixer_builder(mixer_config)
            .map_err(|e| AudioError::MixerInit(e.to_string()))?;

        let selected_output_device: Option<String> = self
            .cache
            .as_ref()
            .and_then(|c| c.get_setting(crate::cache::SETTING_AUDIO_OUTPUT_DEVICE).ok().flatten())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let selected_kbps = self.wanted_kbps();
        self.running_kbps.store(selected_kbps, Ordering::Release);
        self.status.write().await.bitrate_kbps = selected_kbps;
        let player_config = PlayerConfig {
            bitrate: match selected_kbps {
                96 => Bitrate::Bitrate96,
                160 => Bitrate::Bitrate160,
                _ => Bitrate::Bitrate320,
            },
            gapless: true,
            normalisation: true,
            normalisation_pregain_db: 4.0,
            position_update_interval: Some(Duration::from_millis(1000)),
            ..PlayerConfig::default()
        };
        // Native 32-bit float matches Rodio's f32 SamplesBuffer and Windows WASAPI shared mode
        // (avoids silent output on USB/Bluetooth headsets, Sonar, Voicemeeter, etc.).
        let audio_format = AudioFormat::F32;

        let initial_volume_pct = self.status.read().await.volume_percent.max(1);
        mixer.set_volume(percent_to_u16(initial_volume_pct));
        let mixer_handle: Arc<dyn Mixer> = Arc::clone(&mixer);

        let eq_for_sink = Arc::clone(&self.eq_state);
        let meter_for_sink = Arc::clone(&self.meter);
        let device_for_sink = selected_output_device;
        let player = Player::new(
            player_config,
            session.clone(),
            mixer.get_soft_volume(),
            move || {
                Box::new(EqSink::new(
                    sink_builder(device_for_sink.clone(), audio_format),
                    Arc::clone(&eq_for_sink),
                    Arc::clone(&meter_for_sink),
                ))
            },
        );

        let mut event_channel = player.get_player_event_channel();

        let connect_config = ConnectConfig {
            name: LOCAL_DEVICE_NAME.to_string(),
            device_type: DeviceType::Computer,
            initial_volume: percent_to_u16(initial_volume_pct),
            ..ConnectConfig::default()
        };

        let credentials = Credentials::with_access_token(access_token);
        let connecting = Spirc::new(connect_config, session.clone(), credentials, player, mixer);
        let (spirc, spirc_task) = match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
            Ok(Ok(connected)) => connected,
            Ok(Err(e)) => {
                session.shutdown();
                return Err(match e.kind {
                    ErrorKind::PermissionDenied | ErrorKind::Unauthenticated => {
                        AudioError::Rejected(e.to_string())
                    }
                    _ => AudioError::ConnectInit(e.to_string()),
                });
            }
            Err(_) => {
                session.shutdown();
                return Err(AudioError::ConnectInit("zaman aşımı".to_string()));
            }
        };

        log::warn!("connection: Connected");
        *self.recovery.watch() = Default::default();
        {
            let mut st = self.status.write().await;
            st.running = true;
            st.connection = ConnectionPhase::Connected;
            st.last_error = None;
        }
        {
            let mut tr = self.tracking.write().await;
            *tr = PlaybackTracking::default();
        }

        // Subscribe to live Spotify Dealer presence pushes (`hm://presence2/user/`).
        if let Ok(mut presence_sub) = session.dealer().add_listen_for("hm://presence2/user/") {
            let gen_for_friends = Arc::clone(&self.generation);
            let friends_map = Arc::clone(&self.friend_activity);
            let app_for_friends = app_handle.clone();
            tokio::spawn(async move {
                while let Some(msg) = presence_sub.next().await {
                    if gen_for_friends.load(Ordering::Acquire) != my_gen {
                        break;
                    }
                    let parsed_json: Option<serde_json::Value> = match msg.payload {
                        PayloadValue::Json(s) => serde_json::from_str(&s).ok(),
                        PayloadValue::Raw(b) => serde_json::from_slice(&b).ok(),
                        PayloadValue::Empty => None,
                    };
                    if let Some(val) = parsed_json {
                        if let Some(item) = parse_single_friend_json(&val) {
                            let key = if item.user_uri.is_empty() {
                                item.user_name.clone()
                            } else {
                                item.user_uri.clone()
                            };
                            let mut guard = friends_map.write().await;
                            let replace = guard
                                .get(&key)
                                .is_none_or(|old| item.timestamp_ms >= old.timestamp_ms);
                            if replace {
                                guard.insert(key, item);
                            }
                            drop(guard);
                            if let Some(ref handle) = app_for_friends {
                                let _ = handle.emit("spox://friend-activity", ());
                            }
                        }
                    }
                }
            });
        }

        let session_for_events = session.clone();
        let session_for_spirc = session.clone();
        *self.runtime.write().await = Some(ActiveRuntime {
            generation: my_gen,
            spirc,
            session,
            mixer: mixer_handle,
        });
        self.recovery.set_pending(false);

        let gen_for_events = Arc::clone(&self.generation);
        let status_for_events = Arc::clone(&self.status);
        let tracking_for_events = Arc::clone(&self.tracking);
        let cache_for_events = self.cache.clone();
        let app_for_events = app_handle.clone();
        let recovery_for_events = Arc::clone(&self.recovery);
        let runtime_for_events = Arc::clone(&self.runtime);
        let key_retry = self.key_retry.clone();
        tokio::spawn(async move {
            while let Some(event) = event_channel.recv().await {
                if gen_for_events.load(Ordering::Acquire) != my_gen {
                    break;
                }
                // A song that fails because its session died is loaded again on the next one.
                if session_for_events.is_invalid()
                    && matches!(
                        event,
                        PlayerEvent::Unavailable { .. } | PlayerEvent::Stopped { .. }
                    )
                {
                    continue;
                }
                let key_failure = key_failure(&recovery_for_events, &event);
                watch_player_event(&recovery_for_events, &event);
                if let Some((song, failure)) = key_failure {
                    let step = recovery_for_events.keys().failed(song);
                    log::warn!("no key ({failure:?}): {step:?}");
                    let kind = match step {
                        KeyStep::RetryAfter(delay) => {
                            *recovery_for_events.resume() = recovery_for_events.keys().waiting();
                            let _ = key_retry.send(delay);
                            "key_retry"
                        }
                        KeyStep::StopSkipping(song) => {
                            recovery_for_events.resume().get_or_insert(song);
                            stop_skipping(&runtime_for_events).await;
                            "key_retry"
                        }
                        KeyStep::GiveUp(mut song) => {
                            song.playing = false;
                            status_for_events.write().await.current_track_uri =
                                song.track_uri.clone();
                            *recovery_for_events.resume() = Some(song);
                            stop_skipping(&runtime_for_events).await;
                            if failure == LoadFailure::KeyRefused {
                                "audio_key_blocked"
                            } else {
                                "unavailable"
                            }
                        }
                    };
                    *tracking_for_events.write().await = PlaybackTracking::default();
                    let snapshot = {
                        let mut st = status_for_events.write().await;
                        st.is_playing = false;
                        st.last_error = Some(failure.message().to_string());
                        st.clone()
                    };
                    if let Some(handle) = app_for_events.as_ref() {
                        let _ = handle.emit(
                            LOCAL_PLAYER_EVENT_NAME,
                            LocalPlayerPayload {
                                event_type: kind.to_string(),
                                status: snapshot,
                            },
                        );
                    }
                    continue;
                }
                // The song waiting for its key stays on screen.
                if matches!(event, PlayerEvent::Stopped { .. })
                    && recovery_for_events.resume().is_some()
                {
                    continue;
                }
                let event_type = apply_player_event(
                    &status_for_events,
                    &tracking_for_events,
                    cache_for_events.as_deref(),
                    event,
                )
                .await;
                if let (Some(kind), Some(handle)) = (event_type, app_for_events.as_ref()) {
                    if gen_for_events.load(Ordering::Acquire) != my_gen {
                        break;
                    }
                    let snapshot = status_for_events.read().await.clone();
                    if kind == "track_changed" {
                        tokio::spawn(add_album_uri(
                            session_for_events.clone(),
                            Arc::clone(&status_for_events),
                        ));
                    }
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

        let gen_for_spirc = Arc::clone(&self.generation);
        let runtime_for_spirc = Arc::clone(&self.runtime);
        let status_for_spirc = Arc::clone(&self.status);
        let tracking_for_spirc = Arc::clone(&self.tracking);
        let app_for_spirc = app_handle.clone();
        let recovery_for_spirc = Arc::clone(&self.recovery);
        tokio::spawn(async move {
            let mut spirc_task = Box::pin(spirc_task);
            loop {
                tokio::select! {
                    () = &mut spirc_task => break,
                    () = tokio::time::sleep(SESSION_CHECK_EVERY) => {}
                }
                if !session_for_spirc.is_invalid() {
                    if !recovery_for_spirc.take_stall(Instant::now()) {
                        continue;
                    }
                    log::warn!("playback stalled; replacing the session");
                    session_for_spirc.shutdown();
                }
                // Spirc can hang on a request over the dead connection.
                let _ = tokio::time::timeout(SESSION_END_GRACE, &mut spirc_task).await;
                break;
            }
            let ended_unexpectedly = gen_for_spirc.load(Ordering::Acquire) == my_gen;
            let resume = if ended_unexpectedly {
                capture_resume_point(&status_for_spirc, &tracking_for_spirc, &recovery_for_spirc)
                    .await
            } else {
                None
            };
            // Dropping the player joins its thread, which must not block the runtime.
            tokio::task::spawn_blocking(move || drop(spirc_task));
            if !ended_unexpectedly {
                return;
            }
            log::warn!("connection lost; to resume: {resume:?}");
            {
                let mut rt_guard = runtime_for_spirc.write().await;
                // Checked again under the lock: a shutdown may have come in between.
                if !rt_guard.as_ref().is_some_and(|rt| rt.generation == my_gen) {
                    return;
                }
                rt_guard.take();
                if let Some(point) = resume {
                    *recovery_for_spirc.resume() = Some(point);
                }
                recovery_for_spirc.set_pending(true);
            }
            session_for_spirc.shutdown();
            {
                let mut tr = tracking_for_spirc.write().await;
                *tr = PlaybackTracking::default();
            }
            let snapshot = {
                let mut st = status_for_spirc.write().await;
                st.running = false;
                st.connection = ConnectionPhase::Reconnecting;
                st.is_playing = false;
                let snapshot = st.clone();
                st.current_track = None;
                st.current_track_uri = None;
                st.position_ms = 0;
                snapshot
            };
            recovery_for_spirc.wake();
            if let Some(handle) = app_for_spirc {
                let _ = handle.emit(
                    LOCAL_PLAYER_EVENT_NAME,
                    LocalPlayerPayload {
                        // Generation still matches -> unexpected server/socket drop (not manual shutdown).
                        event_type: "engine_disconnected".to_string(),
                        status: snapshot,
                    },
                );
            }
        });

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

    /// Transfers active Spotify Connect playback (from phone or main Spotify app) directly to Spox.
    pub async fn transfer_here(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .transfer(None)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    /// Loads and starts playing a track or playlist directly via librespot (zero Web API rate limits).
    /// When `shuffle` is `Some(true)` and `track_uri` is `None`, librespot picks a random starting track.
    pub async fn load_and_play(
        &self,
        context_uri: Option<&str>,
        track_uri: Option<&str>,
        shuffle: Option<bool>,
        position_ms: Option<u32>,
    ) -> Result<(), AudioError> {
        let seek_to = position_ms.unwrap_or(0);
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
                self.local_queue.write().await.clear();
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
                self.local_queue.write().await.clear();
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
                // Single track (e.g. played from Search): populate Spotify Track Radio / Autoplay
                // queue via zero-rate-limit SpClient so Next & Queue work immediately like Spotify.
                let radio_tracks = tokio::time::timeout(
                    Duration::from_millis(1800),
                    self.fetch_track_radio(track),
                )
                .await
                .unwrap_or_default();

                let mut uris = Vec::with_capacity(1 + radio_tracks.len());
                uris.push(track.to_string());
                for item in &radio_tracks {
                    if item.uri != track {
                        uris.push(item.uri.clone());
                    }
                }
                *self.local_queue.write().await = radio_tracks;
                track_list = uris.clone();

                LoadRequest::from_tracks(
                    uris,
                    LoadRequestOptions {
                        start_playing: true,
                        seek_to,
                        ..LoadRequestOptions::default()
                    },
                )
            }
            (None, None) => {
                return rt
                    .spirc
                    .play()
                    .map_err(|e| AudioError::ControlFailed(e.to_string()));
            }
        };

        // Avoid redundant `Activate` when Spirc is already active (prevents log spam).
        let still_active = self
            .recovery
            .source()
            .as_ref()
            .is_none_or(|source| source.inactive_since.is_none());
        self.recovery.keys().reset();
        *self.recovery.resume() = None;
        let already_active = {
            let st = self.status.read().await;
            still_active && (st.is_playing || st.current_track_uri.is_some())
        };
        self.note_source(context_uri.map(str::to_string), track_list);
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
        // Apply immediately to local SoftMixer (0ms latency, guaranteed audible change).
        rt.mixer.set_volume(raw_vol);
        let is_active = {
            let mut st = self.status.write().await;
            st.volume_percent = clamped;
            st.is_playing || st.current_track_uri.is_some()
        };
        // Only send Spirc volume update when active so idle `Not Active` warnings don't fire. Each
        // one costs two requests, and too many of them make Spotify refuse the song changes as well.
        if is_active {
            let known = self.tracking.write().await.announced_volume.replace(raw_vol);
            if known != Some(raw_vol) {
                let _ = rt.spirc.set_volume(raw_vol);
            }
        }
        Ok(())
    }

    /// Changes what is heard here without telling Spotify. For a volume that only passes by.
    pub async fn fade_volume(&self, percent: u8) {
        if !self.is_active_playback().await {
            return;
        }
        let percent = percent.min(100);
        if let Some(rt) = self.runtime.read().await.as_ref() {
            rt.mixer.set_volume(percent_to_u16(percent));
            self.status.write().await.volume_percent = percent;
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

    /// Pre-caches Spotify's encrypted audio file for `track_uri` into librespot's local SSD cache
    /// so subsequent plays require zero streaming bandwidth and much lower CPU/battery draw.
    /// Stops early when `stop` changes.
    pub async fn precache_track_audio(
        &self,
        track_uri: &str,
        stop: tokio::sync::watch::Receiver<u64>,
    ) -> Result<u64, String> {
        use librespot_audio::AudioFile;
        use std::io::Read;

        /// librespot allows 300 requests in 30 seconds, and the playing song needs some of them.
        const CHUNK_BYTES: usize = 1024 * 1024;
        /// librespot gives up waiting after 8 seconds, which is too short on a slow connection.
        const MAX_WAITS: u32 = 3;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel ses motoru (librespot) aktif değil".to_string())?;
        let file_id = self.audio_file_id(&session, track_uri).await?;
        let track_id = track_uri.rsplit(':').next().unwrap_or(track_uri);

        // Check if already present in librespot's encrypted cache on disk.
        let cached_path = session
            .cache()
            .and_then(|cache| cache.file_path(file_id))
            .ok_or_else(|| "Ses önbelleği kullanılamıyor".to_string())?;
        if let Some(size) = downloads::protect(&cached_path, track_id) {
            return Ok(size);
        }

        let mut audio_file = AudioFile::open(&session, file_id, 40 * 1024)
            .await
            .map_err(|e| format!("Ses dosyası indirilemedi: {e}"))?;

        tokio::task::spawn_blocking(move || {
            let loader = audio_file
                .get_stream_loader_controller()
                .map_err(|e| format!("Ses dosyası indirilemedi: {e}"))?;
            let mut chunk = vec![0u8; CHUNK_BYTES];
            let mut left = loader.len();
            let mut waits = 0;
            while left > 0 {
                if stop.has_changed().unwrap_or(true) {
                    return Err("İndirme durduruldu".to_string());
                }
                if let Err(e) = loader.fetch_next_and_wait(CHUNK_BYTES, CHUNK_BYTES) {
                    waits += 1;
                    if waits == MAX_WAITS {
                        return Err(format!("Ses dosyası indirilemedi: {e}"));
                    }
                    continue;
                }
                waits = 0;
                match audio_file.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => left = left.saturating_sub(read),
                    Err(e) => return Err(format!("Önbellek okuma hatası: {e}")),
                }
            }
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())??;

        // librespot stores the file from another task once it is complete.
        for _ in 0..20 {
            if let Some(size) = downloads::protect(&cached_path, track_id) {
                return Ok(size);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Err("İndirilen dosya önbelleğe kaydedilemedi".to_string())
    }

    /// Protects songs downloaded by an earlier version of the app. Downloads nothing.
    /// Needed only once: from then on every download is protected right away.
    pub async fn protect_existing_downloads(self: Arc<Self>, app: AppHandle) {
        let Some(store) = self.cache.clone() else {
            return;
        };
        if downloads_checked(&store) {
            return;
        }
        while !self.is_running().await {
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        let protected = downloads::protected_tracks(&audio_files_dir());
        for record in store.list_downloaded_tracks() {
            if protected.contains(&record.track_id) {
                continue;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            let Some(session) = self.session().await else {
                return;
            };
            let Ok(file_id) = self.audio_file_id(&session, &record.track_uri).await else {
                continue;
            };
            if let Some(path) = session.cache().and_then(|cache| cache.file_path(file_id)) {
                downloads::protect(&path, &record.track_id);
            }
        }
        // Lookups on a dead session prove nothing. The next start tries again.
        if self.session().await.is_some_and(|session| !session.is_invalid()) {
            let _ = store.set_setting(crate::cache::SETTING_DOWNLOADS_CHECKED, "1");
            let _ = app.emit("spox://download-progress", serde_json::json!({ "active": false }));
        }
    }

    /// The audio file librespot plays for a track at the chosen quality.
    async fn audio_file_id(
        &self,
        session: &Session,
        track_uri: &str,
    ) -> Result<librespot_core::FileId, String> {
        use librespot_metadata::audio::AudioFileFormat;

        let parsed = SpotifyUri::from_uri(track_uri).map_err(|e| e.to_string())?;
        let meta = MetaTrack::get(session, &parsed)
            .await
            .map_err(|e| format!("Parça bilgisi alınamadı: {e}"))?;

        let selected_kbps = self.bitrate.load(Ordering::Acquire);
        let preferred_formats: &[AudioFileFormat] = match selected_kbps {
            96 => &[
                AudioFileFormat::OGG_VORBIS_96,
                AudioFileFormat::OGG_VORBIS_160,
                AudioFileFormat::OGG_VORBIS_320,
            ],
            160 => &[
                AudioFileFormat::OGG_VORBIS_160,
                AudioFileFormat::OGG_VORBIS_320,
                AudioFileFormat::OGG_VORBIS_96,
            ],
            _ => &[
                AudioFileFormat::OGG_VORBIS_320,
                AudioFileFormat::OGG_VORBIS_160,
                AudioFileFormat::OGG_VORBIS_96,
            ],
        };

        let pick_file_id = |files: &std::collections::HashMap<AudioFileFormat, librespot_core::FileId>| {
            preferred_formats
                .iter()
                .find_map(|fmt| files.get(fmt).copied())
                .or_else(|| files.values().next().copied())
        };

        let mut file_id = pick_file_id(&meta.files);
        if file_id.is_none() {
            for alt_uri in meta.alternatives.iter().take(5) {
                if let Ok(alt_meta) = MetaTrack::get(session, alt_uri).await {
                    if let Some(fid) = pick_file_id(&alt_meta.files) {
                        file_id = Some(fid);
                        break;
                    }
                }
            }
        }
        file_id.ok_or_else(|| "Bu parça için indirilebilir ses dosyası bulunamadı".to_string())
    }

    pub async fn invalidate_liked_cache(&self) {
        *self.liked_uris_cache.write().await = None;
    }

    pub async fn shutdown(&self) {
        let _lifecycle = self.lifecycle_lock.lock().await;
        self.generation.fetch_add(1, Ordering::AcqRel);
        let taken = self.runtime.write().await.take();
        self.recovery.clear();
        if let Some(rt) = taken {
            let _ = rt.spirc.shutdown();
            rt.session.shutdown();
        }
        *self.liked_uris_cache.write().await = None;
        self.local_queue.write().await.clear();
        self.friend_activity.write().await.clear();
        {
            let mut tr = self.tracking.write().await;
            *tr = PlaybackTracking::default();
        }
        let mut st = self.status.write().await;
        st.running = false;
        st.connection = ConnectionPhase::Stopped;
        st.is_playing = false;
        st.shuffle = false;
        st.last_error = None;
        st.repeat_mode = "off".to_string();
        st.position_ms = 0;
        st.current_track_uri = None;
        st.current_track = None;
    }

    /// Fetches the signed-in user's profile via internal SpClient (zero Web API rate limits).
    pub async fn fetch_spclient_user(&self) -> Result<SpotifyUser, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();

        #[derive(Deserialize)]
        struct SpProfile {
            name: Option<String>,
            image_url: Option<String>,
        }

        // An error must stay an error: the caller then keeps the name it already knows.
        let bytes = session
            .spclient()
            .get_user_profile(&username, None, None)
            .await
            .map_err(|e| e.to_string())?;
        let profile =
            serde_json::from_slice::<SpProfile>(&bytes).map_err(|e| e.to_string())?;

        Ok(SpotifyUser {
            display_name: profile
                .name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| username.clone()),
            id: username,
            email: None,
            product: Some("premium".to_string()),
            avatar_url: profile.image_url,
        })
    }

    /// Fetches the user's playlists via internal SpClient rootlist + Playlist metadata (zero 429).
    pub async fn fetch_spclient_playlists(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PlaylistSummary>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        // Fetch rootlist pages advancing past folder markers (`start-group` / `end-group`)
        // and accepting both `spotify:playlist:{id}` and legacy `spotify:user:{user}:playlist:{id}`.
        let target_end = offset.saturating_add(limit);
        let mut collected_uris: Vec<SpotifyUri> = Vec::with_capacity(limit);
        let mut seen_uris = std::collections::HashSet::new();
        let mut raw_offset = 0usize;
        let chunk_size = 100usize;
        for _ in 0..10 {
            let raw = session
                .spclient()
                .get_rootlist(raw_offset, Some(chunk_size))
                .await
                .map_err(|e| e.to_string())?;
            let rootlist =
                SelectedListContent::parse_from_bytes(&raw).map_err(|e| e.to_string())?;
            let items = &rootlist.contents.items;
            for item in items {
                let uri_str = item.uri();
                if let Ok(parsed) = SpotifyUri::from_uri(uri_str) {
                    if matches!(parsed, SpotifyUri::Playlist { .. }) {
                        if let Ok(canon) = parsed.to_uri() {
                            if seen_uris.insert(canon) {
                                collected_uris.push(parsed);
                            }
                        }
                    }
                }
            }
            let truncated = rootlist.contents.truncated();
            if collected_uris.len() >= target_end || !truncated || items.is_empty() {
                break;
            }
            raw_offset = raw_offset.saturating_add(items.len());
        }

        let uris: Vec<SpotifyUri> = collected_uris
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect();

        let sem = Arc::new(Semaphore::new(6));
        let mut handles = Vec::with_capacity(uris.len());

        for uri in uris {
            let sess = session.clone();
            let permit_sem = Arc::clone(&sem);
            handles.push(tokio::spawn(async move {
                let _permit = permit_sem.acquire().await.ok()?;
                let pl = MetaPlaylist::get(&sess, &uri).await.ok()?;
                let track_sample: Vec<SpotifyUri> = pl
                    .tracks()
                    .filter(|u| matches!(u, SpotifyUri::Track { .. }))
                    .take(8)
                    .cloned()
                    .collect();

                let mut summary = meta_playlist_to_summary(pl);

                // If the playlist has no custom cover image, synthesize a 2x2 mosaic from its first 4 unique track covers.
                if summary.image_url.is_none() && !track_sample.is_empty() {
                    let mut mosaic = Vec::with_capacity(4);
                    for track_uri in track_sample {
                        if mosaic.len() >= 4 {
                            break;
                        }
                        if let Ok(track) = MetaTrack::get(&sess, &track_uri).await {
                            let cover = track
                                .album
                                .covers
                                .iter()
                                .max_by_key(|img| img.width)
                                .or_else(|| track.album.cover_group.iter().max_by_key(|img| img.width))
                                .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                            if let Some(url) = cover {
                                if !mosaic.contains(&url) {
                                    mosaic.push(url);
                                }
                            }
                        }
                    }
                    if mosaic.len() == 1 {
                        summary.image_url = mosaic.pop();
                    } else if mosaic.len() >= 2 {
                        summary.mosaic_urls = mosaic;
                    }
                }

                Some(summary)
            }));
        }

        let mut playlists = Vec::new();
        for handle in handles {
            if let Ok(Some(summary)) = handle.await {
                playlists.push(summary);
            }
        }

        Ok(playlists)
    }

    /// Fetches tracks of a playlist with real server-side pagination (handles >100 tracks, zero 429).
    pub async fn fetch_spclient_playlist_tracks(
        &self,
        playlist_id: &str,
        limit: usize,
        offset: usize,
    ) -> Result<PagedTracks, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let clean_id = playlist_id.rsplit(':').next().unwrap_or(playlist_id);
        let spotify_id = SpotifyId::from_base62(clean_id).map_err(|e| e.to_string())?;
        let base62 = spotify_id.to_base62().map_err(|e| e.to_string())?;
        let clamped_limit = limit.clamp(1, 100);

        let endpoint = format!("/playlist/v2/playlist/{base62}?from={offset}&length={clamped_limit}");
        let raw = session
            .spclient()
            .request(&http::Method::GET, &endpoint, None, None)
            .await
            .map_err(|e| e.to_string())?;

        let pl = SelectedListContent::parse_from_bytes(&raw).map_err(|e| e.to_string())?;
        let raw_items_len = pl.contents.items.len();
        let total = (pl.length().max(0) as usize).max(offset.saturating_add(raw_items_len));
        let truncated = pl.contents.truncated();

        let mut added_by_map: HashMap<String, String> = HashMap::new();
        let mut page_uris: Vec<SpotifyUri> = Vec::with_capacity(pl.contents.items.len());
        for item in &pl.contents.items {
            if let Ok(u) = SpotifyUri::from_uri(item.uri()) {
                if matches!(u, SpotifyUri::Track { .. }) {
                    let added_by = item.attributes.added_by().trim();
                    if !added_by.is_empty() {
                        if let Ok(canon) = u.to_uri() {
                            added_by_map.entry(canon).or_insert_with(|| added_by.to_string());
                        }
                    }
                    page_uris.push(u);
                }
            }
        }

        // Resolve unique `added_by` raw Spotify usernames to real display names via zero-429 SpClient.
        // Known names are kept, so they are there offline and cost no request.
        let name_key = |uname: &str| format!("user_name:{uname}");
        let mut display_names: HashMap<String, String> = HashMap::new();
        let mut unique_users: std::collections::HashSet<String> =
            added_by_map.values().cloned().collect();
        if let Some(store) = &self.cache {
            unique_users.retain(|uname| {
                match store.get_cached_json::<String>(&name_key(uname)) {
                    Ok(Some(name)) => {
                        display_names.insert(uname.clone(), name);
                        false
                    }
                    _ => true,
                }
            });
        }
        for uname in unique_users.into_iter().take(8) {
            let prof_ep = format!(
                "/user-profile-view/v3/profile/{uname}?playlist_limit=0&artist_limit=0&episode_limit=0"
            );
            let mut prof_headers = http::HeaderMap::new();
            prof_headers.insert(
                http::header::ACCEPT,
                http::HeaderValue::from_static("application/json"),
            );
            if let Ok(raw_prof) = session
                .spclient()
                .request(&http::Method::GET, &prof_ep, Some(prof_headers), None)
                .await
            {
                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&raw_prof) {
                    if let Some(name) = json
                        .get("name")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if let Some(store) = &self.cache {
                            let _ = store.set_cached_json(&name_key(&uname), &name, USER_NAME_TTL);
                        }
                        display_names.insert(uname, name.to_string());
                    }
                }
            }
        }

        let mut items = resolve_tracks_batch(&session, page_uris).await?;
        for t in &mut items {
            if let Some(who) = added_by_map.get(&t.uri) {
                let resolved = display_names
                    .get(who)
                    .cloned()
                    .unwrap_or_else(|| who.clone());
                t.added_by = Some(resolved);
                t.added_by_id = Some(who.clone());
            }
        }
        let has_more = truncated || offset.saturating_add(raw_items_len) < total;

        Ok(PagedTracks {
            items,
            total,
            offset,
            has_more,
        })
    }

    /// Fast zero-429 fetch of ALL liked track IDs (no track metadata resolution, ~150ms)
    /// so heart icons in playlists, albums, search, and player bar are accurate immediately.
    pub async fn fetch_spclient_liked_track_ids(&self) -> Result<Vec<String>, String> {
        let uris = self.load_all_liked_uris(false).await?;
        Ok(uris
            .into_iter()
            .filter_map(|u| u.rsplit(':').next().map(ToString::to_string))
            .collect())
    }

    async fn load_all_liked_uris(&self, force_refresh: bool) -> Result<Vec<String>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();

        let cached_hit = {
            let guard = self.liked_uris_cache.read().await;
            guard.as_ref().and_then(|entry| {
                if !force_refresh
                    && entry.username == username
                    && entry.fetched_at.elapsed().as_secs() < LIKED_MEMORY_TTL_SECS
                {
                    Some(entry.uris.clone())
                } else {
                    None
                }
            })
        };

        if let Some(existing) = cached_hit {
            return Ok(existing);
        }

        let uri = format!("spotify:user:{username}:collection");
        let ctx = session
            .spclient()
            .get_context(&uri)
            .await
            .map_err(|e| e.to_string())?;

        let mut collected: Vec<String> = Vec::new();
        let mut seen_uris = std::collections::HashSet::new();
        let mut pending_next_urls: std::collections::VecDeque<String> =
            std::collections::VecDeque::new();
        let mut visited_urls = std::collections::HashSet::new();

        let mut push_track_uri = |raw: &str| {
            if let Ok(parsed) = SpotifyUri::from_uri(raw) {
                if matches!(parsed, SpotifyUri::Track { .. }) {
                    if let Ok(canon) = parsed.to_uri() {
                        if seen_uris.insert(canon.clone()) {
                            collected.push(canon);
                        }
                    }
                }
            }
        };

        for page in &ctx.pages {
            if !page.tracks.is_empty() {
                for t in &page.tracks {
                    push_track_uri(t.uri());
                }
            } else if let Some(ref page_url) = page.page_url {
                if !page_url.is_empty() && visited_urls.insert(page_url.clone()) {
                    if let Ok(bytes) = session.spclient().get_next_page(page_url).await {
                        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) {
                                for t in arr {
                                    if let Some(s) = t.get("uri").and_then(|u| u.as_str()) {
                                        push_track_uri(s);
                                    }
                                }
                            }
                            if let Some(next_u) = json
                                .get("next_page_url")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty())
                            {
                                pending_next_urls.push_back(next_u.to_string());
                            }
                        }
                    }
                }
            }

            if let Some(ref next_u) = page.next_page_url {
                if !next_u.is_empty() {
                    pending_next_urls.push_back(next_u.clone());
                }
            }
        }

        // Follow next_page_url chain (up to 30 pages = thousands of liked tracks).
        let mut hops = 0usize;
        while let Some(url) = pending_next_urls.pop_front() {
            if hops >= 30 {
                break;
            }
            if !visited_urls.insert(url.clone()) {
                continue;
            }
            hops += 1;
            let Ok(bytes) = session.spclient().get_next_page(&url).await else {
                continue;
            };
            let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                continue;
            };
            if let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) {
                for t in arr {
                    if let Some(s) = t.get("uri").and_then(|u| u.as_str()) {
                        push_track_uri(s);
                    }
                }
            }
            if let Some(next_u) = json
                .get("next_page_url")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                pending_next_urls.push_back(next_u.to_string());
            }
        }

        *self.liked_uris_cache.write().await = Some(LikedCacheEntry {
            username,
            fetched_at: Instant::now(),
            uris: collected.clone(),
        });
        Ok(collected)
    }

    /// Fetches the user's Liked Songs with full multi-page pagination via SpClient (zero 429!).
    pub async fn fetch_spclient_liked_tracks(
        &self,
        limit: usize,
        offset: usize,
        force_refresh: bool,
    ) -> Result<PagedTracks, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let all_uri_strings = self.load_all_liked_uris(force_refresh).await?;

        let total = all_uri_strings.len();
        let clamped_limit = limit.clamp(1, 100);
        let page_uris: Vec<SpotifyUri> = all_uri_strings
            .into_iter()
            .skip(offset)
            .take(clamped_limit)
            .filter_map(|s| SpotifyUri::from_uri(&s).ok())
            .filter(|u| matches!(u, SpotifyUri::Track { .. }))
            .collect();
        let items = resolve_tracks_batch(&session, page_uris).await?;

        Ok(PagedTracks {
            items,
            total,
            offset,
            has_more: offset.saturating_add(clamped_limit) < total,
        })
    }

    /// Zero-429 internal SpClient catalog search via context-resolve (`spotify:search:<q>`).
    pub async fn search_spclient(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<SearchResults, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(SearchResults::default());
        }

        let limit = limit.clamp(1, 30);

        // 1. Primary: Login5-authenticated Spotify catalog search (`track,artist,album,playlist`)
        //    Spotify Web API caps `/v1/search` limit at 10 (values > 10 return 400 Bad Request).
        let mut combined: Option<SearchResults> = None;
        let login5_token = session.login5().auth_token().await.ok();
        if let Some(ref token) = login5_token {
            let encoded_q: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
            let api_lim = limit.min(10);
            let url = format!(
                "https://api.spotify.com/v1/search?q={encoded_q}&type=track,artist,album,playlist&limit={api_lim}"
            );
            match self
                .http
                .get(&url)
                .bearer_auth(&token.access_token)
                .header("Accept", "application/json")
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let mut parsed = parse_web_api_search(&json, trimmed);
                        // If combined query returned no playlists (e.g. null items in Spotify's payload),
                        // run a dedicated playlist-only search.
                        if parsed.playlists.is_empty() {
                            let pl_url = format!(
                                "https://api.spotify.com/v1/search?q={encoded_q}&type=playlist&limit={api_lim}"
                            );
                            if let Ok(pl_resp) = self
                                .http
                                .get(&pl_url)
                                .bearer_auth(&token.access_token)
                                .header("Accept", "application/json")
                                .send()
                                .await
                            {
                                if pl_resp.status().is_success() {
                                    if let Ok(pl_json) = pl_resp.json::<serde_json::Value>().await {
                                        let pl_only = parse_web_api_search(&pl_json, trimmed);
                                        if !pl_only.playlists.is_empty() {
                                            parsed.playlists = pl_only.playlists;
                                        }
                                        if parsed.profiles.is_empty() && !pl_only.profiles.is_empty() {
                                            parsed.profiles = pl_only.profiles;
                                        }
                                    }
                                } else {
                                    let st = pl_resp.status();
                                    let body = pl_resp.text().await.unwrap_or_default();
                                    eprintln!("[Spox] Web API playlist search failed ({st}): {body}");
                                }
                            }
                        }
                        if !parsed.tracks.is_empty()
                            || !parsed.playlists.is_empty()
                            || !parsed.artists.is_empty()
                            || !parsed.albums.is_empty()
                            || !parsed.profiles.is_empty()
                        {
                            combined = Some(parsed);
                        }
                    }
                }
                Ok(resp) => {
                    let st = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    eprintln!("[Spox] Web API search failed ({st}): {body}");
                }
                Err(err) => {
                    eprintln!("[Spox] Web API search network error: {err}");
                }
            }
        }

        // 2. SpClient searchview as fallback when Web API was rate-limited or missed artists/playlists.
        let encoded = encode_path_segment(trimmed);
        let sv_endpoints = [
            format!(
                "/searchview/km/v4/search/{encoded}?entityVersion=2&limit={limit}&imageSize=small&catalogue=premium&locale=tr"
            ),
            format!(
                "/searchview/km/v4/search/{encoded}?entityVersion=2&limit={limit}&imageSize=small&catalogue=premium&locale=tr&types=artists,playlists"
            ),
            format!(
                "/searchview/v3/search/{encoded}?limit={limit}&catalogue=premium&locale=tr"
            ),
        ];

        for endpoint in &sv_endpoints {
            let already_has_both = combined
                .as_ref()
                .map(|c| !c.playlists.is_empty() && !c.artists.is_empty())
                .unwrap_or(false);
            if already_has_both {
                break;
            }

            match session
                .spclient()
                .request_as_json(&http::Method::GET, endpoint, None, None)
                .await
            {
                Ok(bytes) => {
                    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        let sv = parse_spclient_search(&json);
                        if let Some(ref mut base) = combined {
                            if base.artists.is_empty() && !sv.artists.is_empty() {
                                base.artists = sv.artists;
                            }
                            if base.playlists.is_empty() && !sv.playlists.is_empty() {
                                base.playlists = sv.playlists;
                            }
                        } else if !sv.tracks.is_empty()
                            || !sv.artists.is_empty()
                            || !sv.albums.is_empty()
                            || !sv.playlists.is_empty()
                        {
                            combined = Some(sv);
                        }
                    } else {
                        let preview = String::from_utf8_lossy(&bytes);
                        let short: String = preview.chars().take(180).collect();
                        eprintln!("[Spox] SpClient {endpoint} non-JSON response: {short}");
                    }
                }
                Err(err) => {
                    eprintln!("[Spox] SpClient {endpoint} failed: {err}");
                }
            }
        }

        if let Some(res) = combined {
            return Ok(res);
        }

        // 3. Final fallback: official librespot-supported `context-resolve/v1/spotify:search:<query+words>`.
        let encoded_words: String = trimmed
            .split_whitespace()
            .map(|word| {
                url::form_urlencoded::byte_serialize(word.as_bytes()).collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("+");
        let search_uri = format!("spotify:search:{encoded_words}");

        if let Ok(ctx) = session.spclient().get_context(&search_uri).await {
            let track_uris: Vec<SpotifyUri> = ctx
                .pages
                .iter()
                .flat_map(|p| p.tracks.iter())
                .filter_map(|t| SpotifyUri::from_uri(t.uri()).ok())
                .filter(|u| matches!(u, SpotifyUri::Track { .. }))
                .take(limit)
                .collect();

            if !track_uris.is_empty() {
                let raw_tracks = fetch_meta_tracks_batch(&session, track_uris).await?;
                return Ok(build_search_results_from_meta_tracks(raw_tracks));
            }
        }

        Ok(SearchResults::default())
    }

    /// Fetches a full Artist page (top tracks, albums, singles, related artists) with zero 429!
    pub async fn fetch_spclient_artist(&self, artist_id: &str) -> Result<ArtistDetail, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let uri = if artist_id.starts_with("spotify:artist:") {
            SpotifyUri::from_uri(artist_id).map_err(|e| e.to_string())?
        } else {
            let sid = SpotifyId::from_base62(artist_id).map_err(|e| e.to_string())?;
            SpotifyUri::Artist { id: sid }
        };

        let artist = MetaArtist::get(&session, &uri)
            .await
            .map_err(|e| e.to_string())?;

        let uri_str = artist.id.to_uri().unwrap_or_else(|_| artist_id.to_string());
        let id_str = uri_str.rsplit(':').next().unwrap_or(artist_id).to_string();

        let image_url = artist
            .portraits
            .iter()
            .max_by_key(|img| img.width)
            .or_else(|| artist.portrait_group.iter().max_by_key(|img| img.width))
            .map(|img| format!("https://i.scdn.co/image/{}", img.id));

        let country = session.country();
        let country_tracks = artist.top_tracks.for_country(&country);
        let mut seen_top = std::collections::HashSet::new();
        let top_uris: Vec<SpotifyUri> = if !country_tracks.is_empty() {
            country_tracks.iter().take(10).cloned().collect()
        } else {
            artist
                .top_tracks
                .iter()
                .flat_map(|ct| ct.tracks.iter())
                .filter(|u| u.to_uri().map(|s| seen_top.insert(s)).unwrap_or(false))
                .take(10)
                .cloned()
                .collect()
        };

        let album_uris: Vec<SpotifyUri> = artist
            .albums
            .iter()
            .filter_map(|g| g.first())
            .take(12)
            .cloned()
            .collect();

        let single_uris: Vec<SpotifyUri> = artist
            .singles
            .iter()
            .filter_map(|g| g.first())
            .take(12)
            .cloned()
            .collect();

        let (top_tracks, albums, singles) = tokio::join!(
            resolve_tracks_batch(&session, top_uris),
            fetch_album_summaries_batch(&session, album_uris),
            fetch_album_summaries_batch(&session, single_uris),
        );

        let related_artists: Vec<ArtistSummary> = artist
            .related
            .iter()
            .take(8)
            .filter_map(|rel| {
                let r_uri = rel.id.to_uri().ok()?;
                let r_id = r_uri.rsplit(':').next().unwrap_or(&r_uri).to_string();
                let r_img = rel
                    .portraits
                    .iter()
                    .min_by_key(|img| img.width)
                    .or_else(|| rel.portrait_group.iter().min_by_key(|img| img.width))
                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                Some(ArtistSummary {
                    id: r_id,
                    uri: r_uri,
                    name: rel.name.clone(),
                    image_url: r_img,
                })
            })
            .collect();

        Ok(ArtistDetail {
            id: id_str,
            uri: uri_str,
            name: artist.name,
            image_url,
            top_tracks: top_tracks.unwrap_or_default(),
            albums,
            singles,
            related_artists,
        })
    }

    /// Fetches a full Album page (cover, metadata, all disc tracks) with zero 429!
    pub async fn fetch_spclient_album(&self, album_id: &str) -> Result<AlbumDetail, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let uri = if album_id.starts_with("spotify:album:") {
            SpotifyUri::from_uri(album_id).map_err(|e| e.to_string())?
        } else {
            let sid = SpotifyId::from_base62(album_id).map_err(|e| e.to_string())?;
            SpotifyUri::Album { id: sid }
        };

        let album = MetaAlbum::get(&session, &uri)
            .await
            .map_err(|e| e.to_string())?;

        let uri_str = album.id.to_uri().unwrap_or_else(|_| album_id.to_string());
        let id_str = uri_str.rsplit(':').next().unwrap_or(album_id).to_string();

        let image_url = album
            .covers
            .iter()
            .max_by_key(|img| img.width)
            .or_else(|| album.cover_group.iter().max_by_key(|img| img.width))
            .map(|img| format!("https://i.scdn.co/image/{}", img.id));

        let artists: Vec<ArtistSummary> = album
            .artists
            .iter()
            .filter_map(|a| {
                let a_uri = a.id.to_uri().ok()?;
                let a_id = a_uri.rsplit(':').next().unwrap_or(&a_uri).to_string();
                Some(ArtistSummary {
                    id: a_id,
                    uri: a_uri,
                    name: a.name.clone(),
                    image_url: None,
                })
            })
            .collect();

        let track_uris: Vec<SpotifyUri> = album
            .discs
            .iter()
            .flat_map(|d| d.tracks.iter())
            .cloned()
            .collect();

        let tracks = resolve_tracks_batch(&session, track_uris).await?;
        let release_date = album.date.as_utc().year().to_string();

        Ok(AlbumDetail {
            id: id_str,
            uri: uri_str,
            name: album.name,
            artists,
            release_date,
            label: album.label,
            image_url,
            tracks,
        })
    }

    /// Fetches the user's followed podcast shows.
    /// Tries SpClient collection sets (`shows`, `podcast`) and falls back to `/v1/me/shows`
    /// using the session's Login5 token so it never fails with `400 Bad Request`.
    pub async fn fetch_spclient_saved_shows(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PodcastShow>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();
        let lim = limit.clamp(1, 50);
        let target_end = offset.saturating_add(lim);

        let mut seen = std::collections::HashSet::new();
        let mut collected: Vec<SpotifyUri> = Vec::with_capacity(target_end);

        // 1. Try SpClient `/collection/v2/paging` with valid show set names.
        for set_name in ["shows", "show"] {
            let mut next_token = String::new();
            let mut set_ok = true;
            for _ in 0..4 {
                let mut req_bytes = Vec::with_capacity(96);
                encode_proto_string(&mut req_bytes, 1, &username);
                encode_proto_string(&mut req_bytes, 2, set_name);
                encode_proto_string(&mut req_bytes, 3, &next_token);
                encode_proto_int32(&mut req_bytes, 4, 50);

                let mut headers = http::HeaderMap::new();
                headers.insert(
                    http::header::CONTENT_TYPE,
                    http::header::HeaderValue::from_static("application/x-protobuf"),
                );
                headers.insert(
                    http::header::ACCEPT,
                    http::header::HeaderValue::from_static("application/x-protobuf"),
                );

                let Ok(bytes) = session
                    .spclient()
                    .request(
                        &http::Method::POST,
                        "/collection/v2/paging",
                        Some(headers),
                        Some(&req_bytes),
                    )
                    .await
                else {
                    set_ok = false;
                    break;
                };

                let (raw_uris, token_opt) = decode_collection_page(&bytes);
                for uri_str in raw_uris {
                    let full_uri = if uri_str.starts_with("spotify:show:") {
                        uri_str
                    } else if !uri_str.contains(':') {
                        format!("spotify:show:{uri_str}")
                    } else {
                        continue;
                    };
                    if !seen.insert(full_uri.clone()) {
                        continue;
                    }
                    if let Ok(parsed) = SpotifyUri::from_uri(&full_uri) {
                        collected.push(parsed);
                    }
                }

                if collected.len() >= target_end {
                    break;
                }
                match token_opt {
                    Some(t) if !t.is_empty() && t != next_token => next_token = t,
                    _ => break,
                }
            }
            if set_ok {
                break;
            }
        }

        if !collected.is_empty() {
            let show_uris: Vec<SpotifyUri> = collected.into_iter().skip(offset).take(lim).collect();
            return Ok(fetch_shows_batch(&session, show_uris).await);
        }

        // 2. Fallback: Fetch directly via Web API `/v1/me/shows` using the active Login5 token.
        if let Ok(token) = session.login5().auth_token().await {
            let url = format!("https://api.spotify.com/v1/me/shows?limit={lim}&offset={offset}");
            if let Ok(resp) = self
                .http
                .get(&url)
                .bearer_auth(&token.access_token)
                .header("Accept", "application/json")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let items = json
                            .get("items")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let shows = items
                            .into_iter()
                            .filter_map(|item| {
                                let show = item.get("show")?;
                                let id = show.get("id")?.as_str()?.to_string();
                                let uri = show
                                    .get("uri")
                                    .and_then(|v| v.as_str())
                                    .map(String::from)
                                    .unwrap_or_else(|| format!("spotify:show:{id}"));
                                let name = show.get("name")?.as_str()?.to_string();
                                let publisher = show
                                    .get("publisher")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let description = show
                                    .get("description")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let image_url = show
                                    .get("images")
                                    .and_then(|v| v.as_array())
                                    .and_then(|arr| arr.first())
                                    .and_then(|img| img.get("url"))
                                    .and_then(|v| v.as_str())
                                    .map(String::from);
                                let total_episodes = show
                                    .get("total_episodes")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0) as u32;
                                Some(PodcastShow {
                                    id,
                                    uri,
                                    name,
                                    publisher,
                                    description,
                                    image_url,
                                    total_episodes,
                                })
                            })
                            .collect::<Vec<_>>();
                        return Ok(shows);
                    }
                }
            }
        }

        // 3. Final fallback: scan `"collection"` set for `spotify:show:` URIs.
        let mut next_token = String::new();
        for _ in 0..4 {
            let mut req_bytes = Vec::with_capacity(96);
            encode_proto_string(&mut req_bytes, 1, &username);
            encode_proto_string(&mut req_bytes, 2, "collection");
            encode_proto_string(&mut req_bytes, 3, &next_token);
            encode_proto_int32(&mut req_bytes, 4, 100);

            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::CONTENT_TYPE,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );
            headers.insert(
                http::header::ACCEPT,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );

            let Ok(bytes) = session
                .spclient()
                .request(
                    &http::Method::POST,
                    "/collection/v2/paging",
                    Some(headers),
                    Some(&req_bytes),
                )
                .await
            else {
                break;
            };

            let (raw_uris, token_opt) = decode_collection_page(&bytes);
            for uri_str in raw_uris {
                if !uri_str.starts_with("spotify:show:") {
                    continue;
                }
                if !seen.insert(uri_str.clone()) {
                    continue;
                }
                if let Ok(parsed) = SpotifyUri::from_uri(&uri_str) {
                    collected.push(parsed);
                }
            }
            if collected.len() >= target_end {
                break;
            }
            match token_opt {
                Some(t) if !t.is_empty() && t != next_token => next_token = t,
                _ => break,
            }
        }

        let show_uris: Vec<SpotifyUri> = collected.into_iter().skip(offset).take(lim).collect();
        if show_uris.is_empty() {
            return Ok(Vec::new());
        }
        Ok(fetch_shows_batch(&session, show_uris).await)
    }

    /// Fetches the user's saved albums via zero-429 SpClient `/collection/v2/paging`
    /// (`collection` set filtered to `spotify:album:` URIs) + `ALBUM_V4` batching,
    /// with a Login5 `/v1/me/albums` fallback.
    pub async fn fetch_spclient_saved_albums(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<AlbumSummary>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();
        let lim = limit.clamp(1, 50);
        let target_end = offset.saturating_add(lim);

        let mut seen = std::collections::HashSet::new();
        let mut collected: Vec<SpotifyUri> = Vec::with_capacity(target_end);

        // 1. Try Login5 `/v1/me/albums` first (fast, exact saved-album order, 1 call).
        if let Ok(token) = session.login5().auth_token().await {
            let url = format!("https://api.spotify.com/v1/me/albums?limit={lim}&offset={offset}");
            if let Ok(resp) = self
                .http
                .get(&url)
                .bearer_auth(&token.access_token)
                .header("Accept", "application/json")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let items = json
                            .get("items")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let albums = items
                            .into_iter()
                            .filter_map(|item| {
                                let alb = item.get("album")?;
                                let id = alb.get("id")?.as_str()?.to_string();
                                let uri = alb
                                    .get("uri")
                                    .and_then(|v| v.as_str())
                                    .map(String::from)
                                    .unwrap_or_else(|| format!("spotify:album:{id}"));
                                let name = alb.get("name")?.as_str()?.to_string();
                                let artists = alb
                                    .get("artists")
                                    .and_then(|v| v.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|a| {
                                                a.get("name").and_then(|n| n.as_str()).map(String::from)
                                            })
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default();
                                let release_date = alb
                                    .get("release_date")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let image_url = alb
                                    .get("images")
                                    .and_then(|v| v.as_array())
                                    .and_then(|arr| arr.first())
                                    .and_then(|img| img.get("url"))
                                    .and_then(|v| v.as_str())
                                    .map(String::from);
                                Some(AlbumSummary {
                                    id,
                                    uri,
                                    name,
                                    artists,
                                    release_date,
                                    image_url,
                                })
                            })
                            .collect::<Vec<_>>();
                        return Ok(albums);
                    }
                }
            }
        }

        // 2. Fallback: scan SpClient `"collection"` set for `spotify:album:` URIs (zero 429).
        let mut next_token = String::new();
        for _ in 0..8 {
            let mut req_bytes = Vec::with_capacity(96);
            encode_proto_string(&mut req_bytes, 1, &username);
            encode_proto_string(&mut req_bytes, 2, "collection");
            encode_proto_string(&mut req_bytes, 3, &next_token);
            encode_proto_int32(&mut req_bytes, 4, 200);

            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::CONTENT_TYPE,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );
            headers.insert(
                http::header::ACCEPT,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );

            let Ok(bytes) = session
                .spclient()
                .request(
                    &http::Method::POST,
                    "/collection/v2/paging",
                    Some(headers),
                    Some(&req_bytes),
                )
                .await
            else {
                break;
            };

            let (raw_uris, token_opt) = decode_collection_page(&bytes);
            for uri_str in raw_uris {
                if !uri_str.starts_with("spotify:album:") {
                    continue;
                }
                if !seen.insert(uri_str.clone()) {
                    continue;
                }
                if let Ok(parsed) = SpotifyUri::from_uri(&uri_str) {
                    collected.push(parsed);
                }
            }
            if collected.len() >= target_end {
                break;
            }
            match token_opt {
                Some(t) if !t.is_empty() && t != next_token => next_token = t,
                _ => break,
            }
        }

        let album_uris: Vec<SpotifyUri> = collected.into_iter().skip(offset).take(lim).collect();
        if album_uris.is_empty() {
            return Ok(Vec::new());
        }
        Ok(fetch_album_summaries_batch(&session, album_uris).await)
    }

    /// Generates a zero-429 20-track radio queue from either a `spotify:track:` or `spotify:artist:` seed.
    /// When `play_locally` is true and the local engine is running, loads and starts playback immediately.
    pub async fn start_or_fetch_radio(
        &self,
        seed_uri: &str,
        play_locally: bool,
    ) -> Result<Vec<TrackItem>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let mut tracks: Vec<TrackItem> = if seed_uri.starts_with("spotify:artist:") {
            let artist_id = seed_uri.rsplit(':').next().unwrap_or(seed_uri);
            let detail = self.fetch_spclient_artist(artist_id).await?;
            let mut seen = std::collections::HashSet::new();
            let mut pool = Vec::new();
            for t in detail.top_tracks.into_iter().take(8) {
                if seen.insert(t.uri.clone()) {
                    pool.push(t);
                }
            }
            for rel in detail.related_artists.into_iter().take(4) {
                if let Ok(rel_d) = self.fetch_spclient_artist(&rel.id).await {
                    for t in rel_d.top_tracks.into_iter().take(4) {
                        if seen.insert(t.uri.clone()) {
                            pool.push(t);
                            if pool.len() >= 24 {
                                break;
                            }
                        }
                    }
                }
                if pool.len() >= 24 {
                    break;
                }
            }
            use rand::seq::SliceRandom;
            pool.shuffle(&mut rand::thread_rng());
            pool.truncate(20);
            pool
        } else {
            let mut list = self.fetch_track_radio(seed_uri).await;
            if let Ok(parsed) = SpotifyUri::from_uri(seed_uri) {
                if let Ok(meta) = MetaTrack::get(&session, &parsed).await {
                    let seed_item = meta_track_to_item(meta);
                    list.retain(|t| t.uri != seed_item.uri);
                    list.insert(0, seed_item);
                }
            }
            list.truncate(20);
            list
        };

        if tracks.is_empty() {
            return Err("Bu içerik için benzer parça bulunamadı.".to_string());
        }

        if play_locally {
            let guard = self.runtime.read().await;
            if let Some(rt) = guard.as_ref() {
                let uris: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
                *self.local_queue.write().await = tracks.clone();
                let already_active = {
                    let st = self.status.read().await;
                    st.is_playing || st.current_track_uri.is_some()
                };
                if !already_active {
                    let _ = rt.spirc.activate();
                }
                let req = LoadRequest::from_tracks(
                    uris,
                    LoadRequestOptions {
                        start_playing: true,
                        ..LoadRequestOptions::default()
                    },
                );
                rt.spirc
                    .load(req)
                    .map_err(|e| format!("Radyo başlatılamadı: {e}"))?;
            }
        }

        // Keep returned list clean
        tracks.truncate(20);
        Ok(tracks)
    }

    /// Fetches newest album/single releases from the user's followed artists (zero 429).
    pub async fn fetch_new_releases(&self) -> Result<Vec<AlbumSummary>, String> {
        let profile = self.fetch_spclient_profile_for(None).await?;
        let artist_ids: Vec<String> = profile
            .following
            .into_iter()
            .filter(|p| p.is_artist)
            .take(8)
            .map(|p| p.uri.rsplit(':').next().unwrap_or(&p.uri).to_string())
            .filter(|id| !id.is_empty())
            .collect();
        if artist_ids.is_empty() {
            return Ok(Vec::new());
        }
        let futures = artist_ids
            .into_iter()
            .map(|id| async move { self.fetch_spclient_artist(&id).await.ok() });
        let details = futures_util::future::join_all(futures).await;

        let mut seen = std::collections::HashSet::new();
        let mut albums: Vec<AlbumSummary> = Vec::new();
        for detail in details.into_iter().flatten() {
            for alb in detail.albums.into_iter().take(4) {
                if seen.insert(alb.id.clone()) {
                    albums.push(alb);
                }
            }
        }
        albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));
        albums.truncate(14);
        Ok(albums)
    }

    /// Fetches a podcast show's episodes via internal SpClient `Show::get` + batched `EPISODE_V4` (zero 429!).
    pub async fn fetch_spclient_show_episodes(
        &self,
        show_id: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PodcastEpisode>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let uri = if show_id.starts_with("spotify:show:") {
            SpotifyUri::from_uri(show_id).map_err(|e| e.to_string())?
        } else {
            let sid = SpotifyId::from_base62(show_id).map_err(|e| e.to_string())?;
            SpotifyUri::Show { id: sid }
        };

        let show = MetaShow::get(&session, &uri)
            .await
            .map_err(|e| e.to_string())?;

        let ep_uris: Vec<SpotifyUri> = show
            .episodes
            .iter()
            .skip(offset)
            .take(limit.clamp(1, 40))
            .cloned()
            .collect();

        Ok(fetch_episodes_batch(&session, ep_uris).await)
    }

    /// Fetches Spotify Track Radio / Autoplay recommendations for a single seed track via
    /// zero-rate-limit internal SpClient (first `inspiredby-mix` radio playlist, then artist
    /// top tracks + related artists fallback).
    async fn fetch_track_radio(&self, track_uri: &str) -> Vec<TrackItem> {
        let Some(session) = self.session().await else {
            return Vec::new();
        };

        // 1. Primary: Spotify's official Track Radio seed endpoint
        let endpoint = format!("/inspiredby-mix/v2/seed_to_playlist/{track_uri}?response-format=json");
        if let Ok(bytes) = session
            .spclient()
            .request(&http::Method::GET, &endpoint, None, None)
            .await
        {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                let radio_uri = json
                    .get("mediaItems")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|item| item.get("uri"))
                    .and_then(|u| u.as_str());
                if let Some(pl_uri) = radio_uri {
                    let pl_id = pl_uri.rsplit(':').next().unwrap_or(pl_uri);
                    if let Ok(paged) = self.fetch_spclient_playlist_tracks(pl_id, 40, 0).await {
                        use rand::seq::SliceRandom;
                        let mut filtered: Vec<TrackItem> = paged
                            .items
                            .into_iter()
                            .filter(|t| t.uri != track_uri)
                            .collect();
                        filtered.shuffle(&mut rand::thread_rng());
                        filtered.truncate(20);
                        if !filtered.is_empty() {
                            return filtered;
                        }
                    }
                }
            }
        }

        // 2. Fallback: Seed track's primary artist top tracks + related artist top tracks
        let Ok(parsed_uri) = SpotifyUri::from_uri(track_uri) else {
            return Vec::new();
        };
        let Ok(meta_track) = MetaTrack::get(&session, &parsed_uri).await else {
            return Vec::new();
        };
        let Some(primary_artist_uri) = meta_track.artists.first().map(|a| a.id.to_uri()) else {
            return Vec::new();
        };
        let Ok(artist_uri_str) = primary_artist_uri else {
            return Vec::new();
        };
        let artist_id = artist_uri_str.rsplit(':').next().unwrap_or(&artist_uri_str);
        let Ok(artist_detail) = self.fetch_spclient_artist(artist_id).await else {
            return Vec::new();
        };

        let mut seen = std::collections::HashSet::new();
        seen.insert(track_uri.to_string());
        let mut results = Vec::new();

        for t in artist_detail.top_tracks {
            if seen.insert(t.uri.clone()) {
                results.push(t);
                if results.len() >= 8 {
                    break;
                }
            }
        }

        for rel in artist_detail.related_artists.into_iter().take(3) {
            if let Ok(rel_detail) = self.fetch_spclient_artist(&rel.id).await {
                for t in rel_detail.top_tracks.into_iter().take(4) {
                    if seen.insert(t.uri.clone()) {
                        results.push(t);
                        if results.len() >= 20 {
                            return results;
                        }
                    }
                }
            }
        }

        results
    }

    /// Saves or removes a track from the user's Liked Songs ("collection") via zero-rate-limit
    /// internal SpClient `/collection/v2/write`.
    pub async fn spclient_set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }

        let clean_id = track_id.rsplit(':').next().unwrap_or(track_id);
        let uri = format!("spotify:track:{clean_id}");
        let now_secs = chrono::Utc::now().timestamp().max(1) as i32;
        let update_id = format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            rand::random::<u32>(),
            rand::random::<u16>(),
            rand::random::<u16>() & 0x0fff,
            rand::random::<u16>() & 0x0fff,
            rand::random::<u64>() & 0xffff_ffff_ffff
        );

        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let http_client = &self.http;
        let url = "https://spclient.wg.spotify.com/collection/v2/write";

        // 1. Try JSON payload with exact `spotify.collection.proto.v2.WriteRequest` field names
        let json_body = serde_json::json!({
            "username": username,
            "set": "collection",
            "items": [{
                "uri": uri,
                "added_at": now_secs,
                "is_removed": !liked
            }],
            "client_update_id": update_id
        });

        let resp = http_client
            .post(url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&json_body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status().is_success() {
            self.invalidate_liked_cache().await;
            return Ok(());
        }

        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        eprintln!("[Spox] SpClient /collection/v2/write JSON failed ({status}): {body_text}");
        Err(format!("SpClient /collection/v2/write {status}: {body_text}"))
    }

    /// Saves/follows or removes an artist or album via zero-429 SpClient `/collection/v2/write`.
    pub async fn spclient_set_collection_item(
        &self,
        set_name: &str,
        uri: &str,
        saved: bool,
    ) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let now_secs = chrono::Utc::now().timestamp().max(1) as i32;
        let update_id = format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            rand::random::<u32>(),
            rand::random::<u16>(),
            rand::random::<u16>() & 0x0fff,
            rand::random::<u16>() & 0x0fff,
            rand::random::<u64>() & 0xffff_ffff_ffff
        );
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let json_body = serde_json::json!({
            "username": username,
            "set": set_name,
            "items": [{
                "uri": uri,
                "added_at": now_secs,
                "is_removed": !saved
            }],
            "client_update_id": update_id
        });

        let resp = self
            .http
            .post("https://spclient.wg.spotify.com/collection/v2/write")
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&json_body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status().is_success() {
            return Ok(());
        }
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        Err(format!("SpClient collection write {status}: {txt}"))
    }

    /// Follows or unfollows a Spotify user via zero-429 SpClient `/socialgraph/v2/following`.
    pub async fn spclient_set_user_followed(
        &self,
        user_id: &str,
        followed: bool,
    ) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let clean_id = user_id.rsplit(':').next().unwrap_or(user_id).trim();
        let uri = format!("spotify:user:{clean_id}");
        let url = "https://spclient.wg.spotify.com/socialgraph/v2/following?format=json";
        let body = serde_json::json!({ "target_uris": [uri] });

        let req = if followed {
            self.http.post(url)
        } else {
            self.http.delete(url)
        };

        let resp = req
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status().is_success() {
            return Ok(());
        }

        // Fallback to standard Web API endpoint if socialgraph rejects.
        let api_url = format!(
            "https://api.spotify.com/v1/me/following?type=user&ids={}",
            url::form_urlencoded::byte_serialize(clean_id.as_bytes()).collect::<String>()
        );
        let api_req = if followed {
            self.http.put(&api_url)
        } else {
            self.http.delete(&api_url)
        };
        let api_resp = api_req
            .bearer_auth(&token.access_token)
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if api_resp.status().is_success() {
            return Ok(());
        }
        let status = api_resp.status();
        let text = api_resp.text().await.unwrap_or_default();
        Err(format!("Kullanıcı takip güncellenemedi ({status}): {text}"))
    }

    /// Adds or removes (follows / unfollows / deletes) a playlist from the user's rootlist
    /// via zero-429 SpClient `playlist4`.
    pub async fn spclient_set_playlist_followed(
        &self,
        playlist_id: &str,
        follow: bool,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Add, Delta, Item, ItemAttributes, ListChanges, Op, Rem,
        };

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let clean_id = playlist_id.rsplit(':').next().unwrap_or(playlist_id);
        let playlist_uri = format!("spotify:playlist:{clean_id}");

        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let mut root_item = Item::new();
        root_item.uri = Some(playlist_uri);
        if follow {
            let mut item_attrs = ItemAttributes::new();
            item_attrs.timestamp = Some(chrono::Utc::now().timestamp_millis());
            root_item.attributes = protobuf::MessageField::some(item_attrs);
        }

        let mut root_op = Op::new();
        if follow {
            let mut add = Add::new();
            add.add_first = Some(true);
            add.items.push(root_item);
            root_op.kind = Some(OpKind::ADD.into());
            root_op.add = protobuf::MessageField::some(add);
        } else {
            let mut rem = Rem::new();
            rem.items.push(root_item);
            rem.items_as_key = Some(true);
            root_op.kind = Some(OpKind::REM.into());
            root_op.rem = protobuf::MessageField::some(rem);
        }

        let mut root_delta = Delta::new();
        root_delta.ops.push(root_op);

        let mut root_changes = ListChanges::new();
        root_changes.deltas.push(root_delta);
        root_changes.want_resulting_revisions = Some(false);
        root_changes.want_sync_result = Some(false);

        let root_base =
            format!("https://spclient.wg.spotify.com/playlist/v2/user/{username}/rootlist");
        if let Ok(rev_resp) = self
            .http
            .get(format!("{root_base}?from=0&length=0"))
            .bearer_auth(&token.access_token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        root_changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = root_changes.write_to_bytes().map_err(|e| e.to_string())?;
        let resp = self
            .http
            .post(format!("{root_base}/changes"))
            .bearer_auth(&token.access_token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient rootlist update {st}: {txt}"));
        }
        Ok(())
    }

    /// Creates a new Spotify playlist via zero-rate-limit SpClient `playlist4` protobuf
    /// (`POST /playlist/v2/playlist` + `POST /playlist/v2/user/{username}/rootlist/changes`).
    pub async fn spclient_create_playlist(
        &self,
        name: &str,
        description: &str,
    ) -> Result<PlaylistSummary, String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Add, CreateListReply, Delta, Item, ItemAttributes, ListAttributes,
            ListAttributesPartialState, ListChanges, Op, UpdateListAttributes,
        };
        use protobuf::Message as _;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let mut attrs = ListAttributes::new();
        attrs.name = Some(name.to_string());
        if !description.is_empty() {
            attrs.description = Some(description.to_string());
        }
        let mut partial = ListAttributesPartialState::new();
        partial.values = protobuf::MessageField::some(attrs);
        let mut upd = UpdateListAttributes::new();
        upd.new_attributes = protobuf::MessageField::some(partial);

        let mut op = Op::new();
        op.kind = Some(OpKind::UPDATE_LIST_ATTRIBUTES.into());
        op.update_list_attributes = protobuf::MessageField::some(upd);

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let client = &self.http;
        let resp = client
            .post("https://spclient.wg.spotify.com/playlist/v2/playlist")
            .bearer_auth(&token.access_token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient create_playlist {st}: {txt}"));
        }

        let reply_bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        let reply = CreateListReply::parse_from_bytes(&reply_bytes).map_err(|e| e.to_string())?;
        let playlist_uri = reply
            .uri
            .filter(|u| !u.is_empty())
            .ok_or_else(|| "Oluşturulan çalma listesi URI alınamadı".to_string())?;
        let playlist_id = playlist_uri
            .rsplit(':')
            .next()
            .unwrap_or(&playlist_uri)
            .to_string();

        // Attach the new playlist to the user's rootlist so it appears in their library immediately.
        let mut root_item = Item::new();
        root_item.uri = Some(playlist_uri.clone());
        let mut item_attrs = ItemAttributes::new();
        item_attrs.timestamp = Some(chrono::Utc::now().timestamp_millis());
        root_item.attributes = protobuf::MessageField::some(item_attrs);

        let mut add = Add::new();
        add.add_first = Some(true);
        add.items.push(root_item);

        let mut root_op = Op::new();
        root_op.kind = Some(OpKind::ADD.into());
        root_op.add = protobuf::MessageField::some(add);

        let mut root_delta = Delta::new();
        root_delta.ops.push(root_op);

        let mut root_changes = ListChanges::new();
        root_changes.deltas.push(root_delta);
        root_changes.want_resulting_revisions = Some(false);
        root_changes.want_sync_result = Some(false);

        if let Ok(root_body) = root_changes.write_to_bytes() {
            let root_base =
                format!("https://spclient.wg.spotify.com/playlist/v2/user/{username}/rootlist");
            if let Ok(rev_resp) = client
                .get(format!("{root_base}?from=0&length=0"))
                .bearer_auth(&token.access_token)
                .header("Accept", "application/x-protobuf")
                .send()
                .await
            {
                if let Ok(rev_bytes) = rev_resp.bytes().await {
                    if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                        if let Some(rev) = sel.revision {
                            root_changes.base_revision = Some(rev);
                        }
                    }
                }
            }
            let final_root_body = root_changes.write_to_bytes().unwrap_or(root_body);
            let root_url = format!("{root_base}/changes");
            let _ = client
                .post(&root_url)
                .bearer_auth(&token.access_token)
                .header("Content-Type", "application/x-protobuf")
                .header("Accept", "application/x-protobuf")
                .body(final_root_body)
                .send()
                .await;
        }

        Ok(PlaylistSummary {
            id: playlist_id,
            uri: playlist_uri,
            name: name.to_string(),
            description: description.to_string(),
            image_url: None,
            mosaic_urls: Vec::new(),
            track_count: 0,
            owner_name: username,
            collaborative: false,
        })
    }

    /// Adds or removes a track in a playlist via zero-rate-limit SpClient `playlist4` protobuf.
    pub async fn spclient_modify_playlist_track(
        &self,
        playlist_id: &str,
        track_uri: &str,
        add_track: bool,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Add, Delta, Item, ItemAttributes, ListChanges, Op, Rem,
        };
        use protobuf::Message as _;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let mut item = Item::new();
        item.uri = Some(track_uri.to_string());
        if add_track {
            let mut attrs = ItemAttributes::new();
            attrs.timestamp = Some(chrono::Utc::now().timestamp_millis());
            item.attributes = protobuf::MessageField::some(attrs);
        }

        let mut op = Op::new();
        if add_track {
            op.kind = Some(OpKind::ADD.into());
            let mut add = Add::new();
            add.add_last = Some(true);
            add.items.push(item);
            op.add = protobuf::MessageField::some(add);
        } else {
            op.kind = Some(OpKind::REM.into());
            let mut rem = Rem::new();
            rem.items.push(item);
            rem.items_as_key = Some(true);
            op.rem = protobuf::MessageField::some(rem);
        }

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let client = &self.http;
        let pl_base = format!("https://spclient.wg.spotify.com/playlist/v2/playlist/{playlist_id}");
        if let Ok(rev_resp) = client
            .get(format!("{pl_base}?from=0&length=0"))
            .bearer_auth(&token.access_token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let url = format!("{pl_base}/changes");
        let resp = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient modify_playlist_track {st}: {txt}"));
        }
        Ok(())
    }

    /// Updates a playlist's name and description via zero-rate-limit SpClient `playlist4` protobuf.
    pub async fn spclient_update_playlist_details(
        &self,
        playlist_id: &str,
        name: &str,
        description: &str,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Delta, ListAttributes, ListAttributesPartialState, ListChanges, Op,
            UpdateListAttributes,
        };
        use protobuf::Message as _;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let mut attrs = ListAttributes::new();
        attrs.name = Some(name.to_string());
        attrs.description = Some(description.to_string());

        let mut partial = ListAttributesPartialState::new();
        partial.values = protobuf::MessageField::some(attrs);

        let mut upd = UpdateListAttributes::new();
        upd.new_attributes = protobuf::MessageField::some(partial);

        let mut op = Op::new();
        op.kind = Some(OpKind::UPDATE_LIST_ATTRIBUTES.into());
        op.update_list_attributes = protobuf::MessageField::some(upd);

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let client = &self.http;
        let pl_base = format!("https://spclient.wg.spotify.com/playlist/v2/playlist/{playlist_id}");
        if let Ok(rev_resp) = client
            .get(format!("{pl_base}?from=0&length=0"))
            .bearer_auth(&token.access_token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let url = format!("{pl_base}/changes");
        let resp = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient update_playlist_details {st}: {txt}"));
        }
        Ok(())
    }

    /// Uploads a raw JPEG playlist cover via Spotify's internal `image-upload.spotify.com/v4/playlist`
    /// + SpClient (zero public Web API 429 rate limits).
    pub async fn spclient_upload_playlist_cover(
        &self,
        playlist_id: &str,
        jpeg_bytes: &[u8],
    ) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let client = &self.http;
        let up_resp = client
            .post("https://image-upload.spotify.com/v4/playlist")
            .bearer_auth(&token.access_token)
            .header("Content-Type", "image/jpeg")
            .header("Accept", "application/json")
            .body(jpeg_bytes.to_vec())
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !up_resp.status().is_success() {
            let st = up_resp.status();
            let txt = up_resp.text().await.unwrap_or_default();
            eprintln!("[Spox] image-upload.spotify.com failed ({st}): {txt}");
            return Err(format!("image-upload {st}: {txt}"));
        }

        let up_json: serde_json::Value = up_resp.json().await.map_err(|e| e.to_string())?;
        let upload_token = up_json
            .get("uploadToken")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "uploadToken alınamadı".to_string())?;

        let set_url = format!(
            "https://spclient.wg.spotify.com/playlist/v2/playlist/{playlist_id}/image"
        );
        let set_resp = client
            .post(&set_url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "uploadToken": upload_token }))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !set_resp.status().is_success() {
            let st = set_resp.status();
            let txt = set_resp.text().await.unwrap_or_default();
            eprintln!("[Spox] spclient set playlist image failed ({st}): {txt}");
            return Err(format!("spclient set image {st}: {txt}"));
        }
        Ok(())
    }

    /// Fetches all active Spotify Connect devices (Phone, PC Spotify, Web Player, TV, etc.)
    /// via zero-429 internal SpClient `connect-state/v1/cluster`.
    pub async fn fetch_spclient_devices(&self) -> Result<Vec<SpotifyDevice>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let resp = self.http
            .get("https://spclient.wg.spotify.com/connect-state/v1/cluster")
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("connect-state cluster {}", resp.status()));
        }

        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let active_id = json
            .get("active_device_id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let our_id = session.device_id();

        let mut out = Vec::new();
        if let Some(devices_obj) = json.get("devices").and_then(|v| v.as_object()) {
            for (dev_id, dev) in devices_obj {
                if dev_id == our_id {
                    continue;
                }
                let name = dev
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Spotify Cihazı")
                    .to_string();
                if name.eq_ignore_ascii_case(LOCAL_DEVICE_NAME) {
                    continue;
                }
                let raw_type = dev
                    .get("device_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("COMPUTER");
                let device_type = match raw_type.to_ascii_uppercase().as_str() {
                    "SMARTPHONE" | "PHONE" => "Telefon",
                    "TABLET" => "Tablet",
                    "COMPUTER" => "Bilgisayar",
                    "SPEAKER" | "CAST_AUDIO" => "Hoparlör",
                    "TV" | "CAST_VIDEO" => "TV",
                    "GAME_CONSOLE" => "Konsol",
                    _ => raw_type,
                }
                .to_string();
                let vol_raw = dev
                    .get("volume")
                    .and_then(|v| v.as_u64())
                    .map(|v| ((v * 100) / 65535).min(100) as u8);

                out.push(SpotifyDevice {
                    id: Some(dev_id.clone()),
                    name,
                    device_type,
                    is_active: dev_id == active_id,
                    volume_percent: vol_raw,
                });
            }
        }
        out.sort_by(|a, b| b.is_active.cmp(&a.is_active).then_with(|| a.name.cmp(&b.name)));
        Ok(out)
    }

    /// Transfers active Spotify Connect playback to another device via zero-429 SpClient.
    pub async fn spclient_transfer_playback(
        &self,
        target_device_id: &str,
        play: bool,
    ) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;
        let client = &self.http;

        // Resolve the currently active Connect device ID from cluster so transfer works
        // even when another device (e.g. Web SDK or phone) was previously active.
        let mut from_id = session.device_id().to_string();
        if let Ok(cl_resp) = client
            .get("https://spclient.wg.spotify.com/connect-state/v1/cluster")
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .send()
            .await
        {
            if let Ok(cl_json) = cl_resp.json::<serde_json::Value>().await {
                if let Some(active) = cl_json
                    .get("active_device_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    from_id = active.to_string();
                }
            }
        }

        let url = format!(
            "https://spclient.wg.spotify.com/connect-state/v1/connect/transfer/from/{from_id}/to/{target_device_id}"
        );
        let body = serde_json::json!({
            "transfer_options": {
                "restore_paused": if play { "resume" } else { "pause" }
            }
        });
        let resp = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if resp.status().is_success() {
            return Ok(());
        }
        // Retry once with minimal payload (some mobile Spotify Connect clients reject restore_paused).
        let retry = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "transfer_options": {} }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !retry.status().is_success() {
            return Err(format!("connect-state transfer {}", retry.status()));
        }
        Ok(())
    }

    /// Sends playback control commands (pause/resume/next/prev/seek/volume/shuffle/repeat)
    /// to any active or specified Spotify Connect device via zero-429 SpClient.
    pub async fn spclient_device_command(
        &self,
        target_device_id: Option<&str>,
        action: &str,
        value: Option<u64>,
    ) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;
        let from_id = session.device_id();
        let client = &self.http;

        let target_id = if let Some(tid) = target_device_id.filter(|s| !s.is_empty()) {
            tid.to_string()
        } else {
            let cl_resp = client
                .get("https://spclient.wg.spotify.com/connect-state/v1/cluster")
                .bearer_auth(&token.access_token)
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let cl_json: serde_json::Value = cl_resp.json().await.map_err(|e| e.to_string())?;
            cl_json
                .get("active_device_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Aktif Spotify Connect cihazı bulunamadı".to_string())?
                .to_string()
        };

        if action == "volume" {
            let pct = value.unwrap_or(70).min(100);
            let vol_u16 = ((pct * 65535) / 100).min(65535) as u32;
            let url = format!(
                "https://spclient.wg.spotify.com/connect-state/v1/connect/volume/from/{from_id}/to/{target_id}"
            );
            let resp = client
                .put(&url)
                .bearer_auth(&token.access_token)
                .header("Accept", "application/json")
                .json(&serde_json::json!({ "volume": vol_u16 }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("connect-state volume {}", resp.status()));
            }
            return Ok(());
        }

        let command = match action {
            "pause" => serde_json::json!({ "endpoint": "pause" }),
            "resume" => serde_json::json!({ "endpoint": "resume" }),
            "next" => serde_json::json!({ "endpoint": "skip_next" }),
            "prev" => serde_json::json!({ "endpoint": "skip_prev" }),
            "seek" => serde_json::json!({
                "endpoint": "seek_to",
                "value": value.unwrap_or(0)
            }),
            "shuffle_on" => serde_json::json!({ "endpoint": "set_shuffling_context", "value": true }),
            "shuffle_off" => serde_json::json!({ "endpoint": "set_shuffling_context", "value": false }),
            "repeat_off" => serde_json::json!({ "endpoint": "set_options", "repeating_context": false, "repeating_track": false }),
            "repeat_context" => serde_json::json!({ "endpoint": "set_options", "repeating_context": true, "repeating_track": false }),
            "repeat_track" => serde_json::json!({ "endpoint": "set_options", "repeating_context": false, "repeating_track": true }),
            other => return Err(format!("Desteklenmeyen komut: {other}")),
        };

        let url = format!(
            "https://spclient.wg.spotify.com/connect-state/v1/player/command/from/{from_id}/to/{target_id}"
        );
        let resp = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "command": command }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("connect-state cmd {action} {}", resp.status()));
        }
        Ok(())
    }

    /// Reads current Spotify Connect cluster playback state & upcoming queue via zero-429 SpClient.
    pub async fn spclient_get_cluster_playback_and_queue(
        &self,
    ) -> Result<(Option<crate::spotify::PlaybackState>, Vec<TrackItem>), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let resp = self.http
            .get("https://spclient.wg.spotify.com/connect-state/v1/cluster")
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("connect-state cluster {}", resp.status()));
        }
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let active_id = json
            .get("active_device_id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if active_id.is_empty() {
            return Ok((None, Vec::new()));
        }

        let dev_obj = json.get("devices").and_then(|d| d.get(active_id));
        let device = dev_obj.map(|d| {
            let vol = d
                .get("volume")
                .and_then(|v| v.as_u64())
                .map(|v| ((v * 100) / 65535).min(100) as u8);
            let raw_type = d
                .get("device_type")
                .and_then(|v| v.as_str())
                .unwrap_or("COMPUTER");
            let device_type = match raw_type.to_ascii_uppercase().as_str() {
                "SMARTPHONE" | "PHONE" => "Telefon",
                "TABLET" => "Tablet",
                "COMPUTER" => "Bilgisayar",
                "SPEAKER" | "CAST_AUDIO" => "Hoparlör",
                "TV" | "CAST_VIDEO" => "TV",
                "GAME_CONSOLE" => "Konsol",
                _ => raw_type,
            }
            .to_string();
            SpotifyDevice {
                id: Some(active_id.to_string()),
                name: d
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Spotify Cihazı")
                    .to_string(),
                device_type,
                is_active: true,
                volume_percent: vol,
            }
        });

        let ps = match json.get("player_state") {
            Some(v) if v.is_object() => v,
            _ => return Ok((None, Vec::new())),
        };

        // Resolve upcoming queue tracks (up to 15) via zero-429 batched extended metadata.
        let next_uris: Vec<SpotifyUri> = ps
            .get("next_tracks")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.get("uri").and_then(|u| u.as_str()))
                    .filter(|u| u.starts_with("spotify:track:"))
                    .take(15)
                    .filter_map(|u| SpotifyUri::from_uri(u).ok())
                    .collect()
            })
            .unwrap_or_default();
        let queue_items = if next_uris.is_empty() {
            Vec::new()
        } else {
            resolve_tracks_batch(&session, next_uris)
                .await
                .unwrap_or_default()
        };

        let track_obj = match ps.get("track") {
            Some(v) if v.is_object() => v,
            _ => return Ok((None, queue_items)),
        };
        let uri = track_obj
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if uri.is_empty() {
            return Ok((None, queue_items));
        }

        let parse_u64 = |v: Option<&serde_json::Value>| -> u64 {
            v.and_then(|x| {
                x.as_u64()
                    .or_else(|| x.as_i64().map(|n| n.max(0) as u64))
                    .or_else(|| x.as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .unwrap_or(0)
        };
        let duration_ms = parse_u64(ps.get("duration"));
        let base_pos = parse_u64(ps.get("position_as_of_timestamp"));
        let ts = parse_u64(ps.get("timestamp"));
        let is_paused = ps.get("is_paused").and_then(|v| v.as_bool()).unwrap_or(true);
        let is_playing = ps
            .get("is_playing")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            && !is_paused;
        let progress_ms = if is_playing && ts > 0 {
            let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
            let computed = base_pos.saturating_add(now_ms.saturating_sub(ts));
            if duration_ms > 0 {
                computed.min(duration_ms)
            } else {
                computed
            }
        } else {
            base_pos
        };

        let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
        let meta = track_obj.get("metadata");
        let name = meta
            .and_then(|m| m.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Parça")
            .to_string();
        let artist_name = meta
            .and_then(|m| m.get("artist_name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let artist_uri = meta
            .and_then(|m| m.get("artist_uri"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let album_name = meta
            .and_then(|m| m.get("album_title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let album_uri = meta
            .and_then(|m| m.get("album_uri"))
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let raw_img = meta
            .and_then(|m| {
                m.get("image_xlarge_url")
                    .or_else(|| m.get("image_large_url"))
                    .or_else(|| m.get("image_url"))
            })
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let album_image_url = normalize_spotify_image_url(raw_img);

        let mut track_item = TrackItem {
            id,
            uri: uri.clone(),
            name,
            artists: if artist_name.is_empty() {
                Vec::new()
            } else {
                vec![artist_name]
            },
            artist_uris: if artist_uri.is_empty() {
                Vec::new()
            } else {
                vec![artist_uri]
            },
            album_name,
            album_uri,
            album_image_url,
            duration_ms,
            explicit: false,
            added_by: None,
            added_by_id: None,
        };

        if (track_item.name == "Parça"
            || track_item.artists.is_empty()
            || track_item.album_image_url.is_none())
            && uri.starts_with("spotify:track:")
        {
            if let Ok(parsed_uri) = SpotifyUri::from_uri(&uri) {
                if let Ok(meta_track) = MetaTrack::get(&session, &parsed_uri).await {
                    let resolved = meta_track_to_item(meta_track);
                    if track_item.duration_ms == 0 {
                        track_item.duration_ms = resolved.duration_ms;
                    }
                    track_item.name = resolved.name;
                    track_item.artists = resolved.artists;
                    track_item.artist_uris = resolved.artist_uris;
                    track_item.album_name = resolved.album_name;
                    track_item.album_uri = resolved.album_uri;
                    track_item.album_image_url = resolved.album_image_url;
                    track_item.explicit = resolved.explicit;
                }
            }
        }

        Ok((
            Some(crate::spotify::PlaybackState {
                is_playing,
                progress_ms,
                device,
                track: Some(track_item),
            }),
            queue_items,
        ))
    }

    /// Starts playback of a context or track on a specific Spotify Connect device (e.g. Web Playback SDK)
    /// via zero-429 SpClient `connect-state/v1/player/command`.
    pub async fn spclient_play_on_device(
        &self,
        target_device_id: &str,
        context_uri: Option<&str>,
        track_uris: Option<&[String]>,
        offset_uri: Option<&str>,
        position_ms: Option<u32>,
    ) -> Result<(), String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;
        let from_id = session.device_id();
        let url = format!(
            "https://spclient.wg.spotify.com/connect-state/v1/player/command/from/{from_id}/to/{target_device_id}"
        );

        let mut command = if let Some(ctx) = context_uri {
            let mut cmd = serde_json::json!({
                "endpoint": "play",
                "context": {
                    "uri": ctx,
                    "url": format!("context://{ctx}")
                }
            });
            if let Some(off) = offset_uri {
                cmd["options"] = serde_json::json!({
                    "skip_to": { "track_uri": off }
                });
            }
            cmd
        } else if let Some(uris) = track_uris.filter(|u| !u.is_empty()) {
            let tracks_arr: Vec<serde_json::Value> = uris
                .iter()
                .map(|u| serde_json::json!({ "uri": u }))
                .collect();
            serde_json::json!({
                "endpoint": "play",
                "context": {
                    "uri": uris[0],
                    "pages": [{ "tracks": tracks_arr }]
                }
            })
        } else {
            serde_json::json!({ "endpoint": "resume" })
        };
        if let Some(position) = position_ms.filter(|_| command["endpoint"] == "play") {
            command["options"]["seek_to"] = position.into();
        }

        let body = serde_json::json!({ "command": command });
        let resp = self.http
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("connect-state play {st}: {txt}"));
        }
        Ok(())
    }

    /// Toggles collaborative (katkıya açık) mode on a playlist via zero-429 SpClient `playlist4`.
    pub async fn spclient_set_playlist_collaborative(
        &self,
        playlist_id: &str,
        collaborative: bool,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Delta, ListAttributes, ListAttributesPartialState, ListChanges, Op,
            UpdateListAttributes,
        };
        use protobuf::Message as _;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let mut attrs = ListAttributes::new();
        attrs.collaborative = Some(collaborative);

        let mut partial = ListAttributesPartialState::new();
        partial.values = protobuf::MessageField::some(attrs);

        let mut upd = UpdateListAttributes::new();
        upd.new_attributes = protobuf::MessageField::some(partial);

        let mut op = Op::new();
        op.kind = Some(OpKind::UPDATE_LIST_ATTRIBUTES.into());
        op.update_list_attributes = protobuf::MessageField::some(upd);

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let client = &self.http;
        let pl_base = format!("https://spclient.wg.spotify.com/playlist/v2/playlist/{playlist_id}");
        if let Ok(rev_resp) = client
            .get(format!("{pl_base}?from=0&length=0"))
            .bearer_auth(&token.access_token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let url = format!("{pl_base}/changes");
        let resp = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient set_collaborative {st}: {txt}"));
        }
        Ok(())
    }

    /// Reorders a single track inside a playlist via zero-429 SpClient `playlist4` `Op::MOV`.
    pub async fn spclient_move_playlist_track(
        &self,
        playlist_id: &str,
        from_index: i32,
        to_index: i32,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Delta, ListChanges, Mov, Op,
        };
        use protobuf::Message as _;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;

        let mut mov = Mov::new();
        mov.from_index = Some(from_index);
        mov.length = Some(1);
        mov.to_index = Some(to_index);

        let mut op = Op::new();
        op.kind = Some(OpKind::MOV.into());
        op.mov = protobuf::MessageField::some(mov);

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let client = &self.http;
        let pl_base = format!("https://spclient.wg.spotify.com/playlist/v2/playlist/{playlist_id}");
        if let Ok(rev_resp) = client
            .get(format!("{pl_base}?from=0&length=0"))
            .bearer_auth(&token.access_token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let url = format!("{pl_base}/changes");
        let resp = client
            .post(&url)
            .bearer_auth(&token.access_token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient move_playlist_track {st}: {txt}"));
        }
        Ok(())
    }

    /// Fetches Spotify "What's New" release notifications for the user's favorite & followed artists
    /// using zero-rate-limit SpClient metadata (never hits public Web API 429 limits).
    pub async fn fetch_spclient_notifications(&self) -> Result<Vec<NotificationItem>, String> {
        let mut artist_ids: Vec<(String, String)> = Vec::new();
        if let Ok(profile) = self.fetch_spclient_user_profile().await {
            for p in profile.following {
                if p.uri.starts_with("spotify:artist:") {
                    let id = p.uri.rsplit(':').next().unwrap_or(&p.uri).to_string();
                    artist_ids.push((id, p.name));
                }
            }
        }
        if artist_ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut seen_albums = std::collections::HashSet::new();
        let mut items: Vec<NotificationItem> = Vec::new();

        for (aid, aname) in artist_ids.into_iter().take(8) {
            if let Ok(detail) = self.fetch_spclient_artist(&aid).await {
                for alb in detail.albums.into_iter().take(2) {
                    if !seen_albums.insert(alb.id.clone()) {
                        continue;
                    }
                    items.push(NotificationItem {
                        id: alb.id,
                        title: alb.name,
                        subtitle: aname.clone(),
                        kind: "Yeni Yayın".to_string(),
                        uri: alb.uri,
                        image_url: alb.image_url,
                        release_date: if alb.release_date.is_empty() {
                            None
                        } else {
                            Some(alb.release_date)
                        },
                    });
                }
            }
        }

        items.sort_by(|a, b| {
            let da = a.release_date.as_deref().unwrap_or("");
            let db = b.release_date.as_deref().unwrap_or("");
            db.cmp(da)
        });
        items.truncate(20);
        Ok(items)
    }

    /// Fetches Spotify Desktop's live Friend Activity by combining:
    /// 1. `PUT /presence-view/v2/init-friend-feed/{connection_id}` (registers live Dealer pushes)
    /// 2. `GET /presence-view/v1/user/{friend}` in parallel for all followed user profiles
    /// 3. `GET /presence-view/v1/buddylist` + live Dealer presence updates already cached.
    pub async fn fetch_spclient_friend_activity(
        &self,
        _http: &reqwest::Client,
        _access_token: Option<&str>,
    ) -> Result<Vec<FriendActivityItem>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;

        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::ACCEPT,
            http::HeaderValue::from_static("application/json"),
        );
        headers.insert(
            http::header::CACHE_CONTROL,
            http::HeaderValue::from_static("no-cache"),
        );

        let mut merged: HashMap<String, FriendActivityItem> =
            self.friend_activity.read().await.clone();

        let mut upsert = |item: FriendActivityItem| {
            let key = if item.user_uri.is_empty() {
                item.user_name.clone()
            } else {
                item.user_uri.clone()
            };
            let replace = merged
                .get(&key)
                .is_none_or(|old| item.timestamp_ms >= old.timestamp_ms);
            if replace {
                merged.insert(key, item);
            }
        };

        // 1. Register active Dealer connection_id on v2 init-friend-feed (GET or POST) so Spotify
        // returns all current friends & pushes live updates over Dealer WebSocket.
        let conn_id = session.connection_id();
        if !conn_id.is_empty() {
            let v2_path = format!(
                "/presence-view/v2/init-friend-feed/{}",
                encode_path_segment(&conn_id)
            );
            let v2_res = match session
                .spclient()
                .request(&http::Method::GET, &v2_path, Some(headers.clone()), None)
                .await
            {
                Ok(b) => Ok(b),
                Err(_) => {
                    session
                        .spclient()
                        .request(&http::Method::POST, &v2_path, Some(headers.clone()), None)
                        .await
                }
            };
            if let Ok(bytes) = v2_res {
                for item in parse_friends_payload(&bytes) {
                    upsert(item);
                }
            }
        }

        // 2. Fetch buddylist baseline
        if let Ok(bytes) = session
            .spclient()
            .request(
                &http::Method::GET,
                "/presence-view/v1/buddylist",
                Some(headers.clone()),
                None,
            )
            .await
        {
            for item in parse_friends_payload(&bytes) {
                upsert(item);
            }
        }

        // 3. Query per-friend live presence for every followed user profile (not artists).
        if let Ok(profile) = self.fetch_spclient_user_profile().await {
            let friend_users: Vec<ProfilePerson> = profile
                .following
                .into_iter()
                .filter(|p| !p.is_artist && p.uri.starts_with("spotify:user:"))
                .take(25)
                .collect();

            for chunk in friend_users.chunks(6) {
                let mut tasks = Vec::with_capacity(chunk.len());
                for person in chunk {
                    let sess = session.clone();
                    let hdrs = headers.clone();
                    let uname = person
                        .uri
                        .rsplit(':')
                        .next()
                        .unwrap_or(&person.uri)
                        .to_string();
                    let fallback_name = person.name.clone();
                    let fallback_uri = person.uri.clone();
                    let fallback_img = person.image_url.clone();
                    tasks.push(tokio::spawn(async move {
                        let path = format!(
                            "/presence-view/v1/user/{}",
                            encode_path_segment(&uname)
                        );
                        let bytes = sess
                            .spclient()
                            .request(&http::Method::GET, &path, Some(hdrs), None)
                            .await
                            .ok()?;
                        let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                        let mut item = parse_single_friend_json(&json)?;
                        if item.user_name.is_empty() || item.user_name == "Arkadaş" {
                            item.user_name = fallback_name;
                        }
                        if item.user_uri.is_empty() {
                            item.user_uri = fallback_uri;
                        }
                        if item.user_image_url.is_none() {
                            item.user_image_url = fallback_img;
                        }
                        Some(item)
                    }));
                }

                for handle in tasks {
                    if let Ok(Some(item)) = handle.await {
                        upsert(item);
                    }
                }
            }
        }

        // Persist merged live state back into cache
        *self.friend_activity.write().await = merged.clone();

        let mut items: Vec<FriendActivityItem> = merged.into_values().collect();
        items.sort_by_key(|a| std::cmp::Reverse(a.timestamp_ms));
        Ok(items)
    }

    /// Fetches Spotify Desktop's rich User Profile (followers count, following count, followers list,
    /// following list, and public playlists) via zero-rate-limit internal SpClient `user-profile-view/v3`.
    pub async fn fetch_spclient_user_profile(&self) -> Result<UserProfileView, String> {
        self.fetch_spclient_profile_for(None).await
    }

    pub async fn fetch_spclient_profile_for(
        &self,
        target_user: Option<&str>,
    ) -> Result<UserProfileView, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = match target_user.and_then(clean_spotify_user_id) {
            Some(u) => u,
            None => session.username(),
        };
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let encoded_user = encode_path_segment(&username);

        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::ACCEPT,
            http::HeaderValue::from_static("application/json"),
        );

        let main_path = format!(
            "/user-profile-view/v3/profile/{encoded_user}?playlist_limit=30&artist_limit=15&episode_limit=0&market=from_token"
        );
        let main_bytes = session
            .spclient()
            .request(&http::Method::GET, &main_path, Some(headers.clone()), None)
            .await
            .map_err(|e| e.to_string())?;
        let main_json: serde_json::Value =
            serde_json::from_slice(&main_bytes).map_err(|e| e.to_string())?;

        let raw_name = main_json
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let has_uri = main_json
            .get("uri")
            .and_then(|v| v.as_str())
            .map(|u| u.starts_with("spotify:user:"))
            .unwrap_or(false);
        let name = raw_name.unwrap_or(&username).to_string();
        let image_url = main_json
            .get("image_url")
            .and_then(|v| v.as_str())
            .and_then(normalize_spotify_image_url);
        let followers_count = main_json
            .get("followers_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let following_count = main_json
            .get("following_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let has_public_playlists = main_json
            .get("public_playlists")
            .and_then(|v| v.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false);

        let is_placeholder_name = raw_name.is_none()
            || name.eq_ignore_ascii_case("Spotify User")
            || name.eq_ignore_ascii_case("Spotify Kullanıcısı");
        if target_user.is_some()
            && (!has_uri
                || (is_placeholder_name
                    && image_url.is_none()
                    && followers_count == 0
                    && following_count == 0
                    && !has_public_playlists))
        {
            return Err(format!("Kullanıcı profili bulunamadı: {username}"));
        }

        let public_playlists: Vec<PlaylistSummary> = main_json
            .get("public_playlists")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| {
                        let uri = p.get("uri")?.as_str()?.to_string();
                        let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                        let pl_name = p.get("name")?.as_str()?.to_string();
                        let owner_name = p
                            .get("owner_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&name)
                            .to_string();
                        let img = p
                            .get("image_url")
                            .and_then(|v| v.as_str())
                            .and_then(normalize_spotify_image_url);
                        let followers = p
                            .get("followers_count")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        Some(PlaylistSummary {
                            id,
                            uri,
                            name: pl_name,
                            description: if followers > 0 {
                                format!("{followers} takipçi")
                            } else {
                                String::new()
                            },
                            owner_name,
                            track_count: 0,
                            image_url: img,
                            mosaic_urls: Vec::new(),
                            collaborative: false,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let parse_people = |bytes: &[u8]| -> Vec<ProfilePerson> {
            let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) else {
                return Vec::new();
            };
            val.get("profiles")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let uri = p.get("uri")?.as_str()?.to_string();
                            let pname = p.get("name")?.as_str()?.to_string();
                            let pimg = p
                                .get("image_url")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_spotify_image_url);
                            let is_artist = uri.starts_with("spotify:artist:");
                            Some(ProfilePerson {
                                uri,
                                name: pname,
                                image_url: pimg,
                                is_artist,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

        let following_path = format!(
            "/user-profile-view/v3/profile/{encoded_user}/following?market=from_token"
        );
        let followers_path = format!(
            "/user-profile-view/v3/profile/{encoded_user}/followers?market=from_token"
        );

        let (following_res, followers_res) = tokio::join!(
            session
                .spclient()
                .request(&http::Method::GET, &following_path, Some(headers.clone()), None),
            session
                .spclient()
                .request(&http::Method::GET, &followers_path, Some(headers), None),
        );

        let following = following_res
            .map(|b| parse_people(&b))
            .unwrap_or_default();
        let followers = followers_res
            .map(|b| parse_people(&b))
            .unwrap_or_default();

        Ok(UserProfileView {
            name,
            image_url,
            followers_count: followers_count.max(followers.len() as u64),
            following_count: following_count.max(following.len() as u64),
            public_playlists,
            followers,
            following,
        })
    }

    /// Fetches Spotify's own synced lyrics (`color-lyrics/v2/track/{id}`) via internal SpClient.
    pub async fn fetch_spclient_lyrics(
        &self,
        track_id: &str,
    ) -> Option<crate::extras::LyricsResult> {
        let session = self.session().await?;
        let clean_id = track_id.rsplit(':').next().unwrap_or(track_id).trim();
        if clean_id.is_empty() {
            return None;
        }
        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::ACCEPT,
            http::HeaderValue::from_static("application/json"),
        );
        headers.insert(
            http::header::HeaderName::from_static("app-platform"),
            http::HeaderValue::from_static("WebPlayer"),
        );
        let path = format!(
            "/color-lyrics/v2/track/{}?format=json&vocalRemoval=false&market=from_token",
            encode_path_segment(clean_id)
        );
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &path, Some(headers), None)
            .await
            .ok()?;
        let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let lyrics_obj = json.get("lyrics")?;
        let sync_type = lyrics_obj
            .get("syncType")
            .and_then(|v| v.as_str())
            .unwrap_or("UNSYNCED");
        let lines_arr = lyrics_obj.get("lines").and_then(|v| v.as_array())?;
        if lines_arr.is_empty() {
            return None;
        }

        if sync_type == "LINE_SYNCED" {
            let synced: Vec<crate::extras::LyricLine> = lines_arr
                .iter()
                .filter_map(|line| {
                    let time_ms = line
                        .get("startTimeMs")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| line.get("startTimeMs").and_then(|v| v.as_u64()))?;
                    let text = line
                        .get("words")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    Some(crate::extras::LyricLine { time_ms, text })
                })
                .collect();
            if !synced.is_empty() {
                return Some(crate::extras::LyricsResult {
                    found: true,
                    instrumental: false,
                    synced,
                    plain: None,
                });
            }
        }

        let plain = lines_arr
            .iter()
            .filter_map(|line| line.get("words").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        if !plain.trim().is_empty() {
            return Some(crate::extras::LyricsResult {
                found: true,
                instrumental: false,
                synced: Vec::new(),
                plain: Some(plain),
            });
        }
        None
    }
}

async fn fetch_shows_batch(session: &Session, uris: Vec<SpotifyUri>) -> Vec<PodcastShow> {
    let mut resolved = std::collections::HashMap::with_capacity(uris.len());
    for chunk in uris.chunks(30) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::SHOW_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();
        if entity_request.is_empty() {
            continue;
        }
        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };
        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
            for ext in res.extended_metadata {
                for data in ext.extension_data {
                    let entity_uri = data.entity_uri;
                    if let Some(any) = data.extension_data.into_option() {
                        if let Ok(proto) = ProtoShow::parse_from_bytes(&any.value) {
                            if let Ok(show) = MetaShow::try_from(&proto) {
                                let uri_str = if !entity_uri.is_empty() {
                                    entity_uri
                                } else {
                                    show.id.to_uri().unwrap_or_default()
                                };
                                let id_str =
                                    uri_str.rsplit(':').next().unwrap_or(&uri_str).to_string();
                                let image_url = show
                                    .covers
                                    .iter()
                                    .min_by_key(|img| img.width)
                                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                                if !uri_str.is_empty() {
                                    resolved.insert(
                                        uri_str.clone(),
                                        PodcastShow {
                                            id: id_str,
                                            uri: uri_str,
                                            name: show.name,
                                            publisher: show.publisher,
                                            description: show.description,
                                            total_episodes: show.episodes.len() as u32,
                                            image_url,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(uris.len());
    for uri in uris {
        if let Ok(key) = uri.to_uri() {
            if let Some(s) = resolved.get(&key) {
                out.push(s.clone());
            }
        }
    }
    out
}

async fn fetch_episodes_batch(session: &Session, uris: Vec<SpotifyUri>) -> Vec<PodcastEpisode> {
    let mut resolved = std::collections::HashMap::with_capacity(uris.len());
    for chunk in uris.chunks(30) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::EPISODE_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();
        if entity_request.is_empty() {
            continue;
        }
        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };
        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
            for ext in res.extended_metadata {
                for data in ext.extension_data {
                    let entity_uri = data.entity_uri;
                    if let Some(any) = data.extension_data.into_option() {
                        if let Ok(proto) = ProtoEpisode::parse_from_bytes(&any.value) {
                            if let Ok(ep) = MetaEpisode::try_from(&proto) {
                                let uri_str = if !entity_uri.is_empty() {
                                    entity_uri
                                } else {
                                    ep.id.to_uri().unwrap_or_default()
                                };
                                let id_str =
                                    uri_str.rsplit(':').next().unwrap_or(&uri_str).to_string();
                                let image_url = ep
                                    .covers
                                    .iter()
                                    .min_by_key(|img| img.width)
                                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                                let dt = ep.publish_time.as_utc();
                                let release_date =
                                    format!("{:04}-{:02}-{:02}", dt.year(), u8::from(dt.month()), dt.day());
                                if !uri_str.is_empty() {
                                    resolved.insert(
                                        uri_str.clone(),
                                        PodcastEpisode {
                                            id: id_str,
                                            uri: uri_str,
                                            name: ep.name,
                                            description: ep.description,
                                            release_date,
                                            duration_ms: ep.duration.max(0) as u64,
                                            image_url,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(uris.len());
    for uri in uris {
        if let Ok(key) = uri.to_uri() {
            if let Some(ep) = resolved.get(&key) {
                out.push(ep.clone());
            }
        }
    }
    out
}

async fn fetch_album_summaries_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Vec<AlbumSummary> {
    if uris.is_empty() {
        return Vec::new();
    }

    let mut resolved = std::collections::HashMap::with_capacity(uris.len());
    for chunk in uris.chunks(30) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::ALBUM_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();

        if entity_request.is_empty() {
            continue;
        }

        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };

        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
            for ext in res.extended_metadata {
                for data in ext.extension_data {
                    let entity_uri = data.entity_uri;
                    if let Some(any) = data.extension_data.into_option() {
                        if let Ok(proto) = ProtoAlbum::parse_from_bytes(&any.value) {
                            if let Ok(album) = MetaAlbum::try_from(&proto) {
                                let uri_str = if !entity_uri.is_empty() {
                                    entity_uri
                                } else {
                                    album.id.to_uri().unwrap_or_default()
                                };
                                let id_str =
                                    uri_str.rsplit(':').next().unwrap_or(&uri_str).to_string();
                                let image_url = album
                                    .covers
                                    .iter()
                                    .max_by_key(|img| img.width)
                                    .or_else(|| album.cover_group.iter().max_by_key(|img| img.width))
                                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                                let artists =
                                    album.artists.iter().map(|a| a.name.clone()).collect();
                                let release_date = album.date.as_utc().year().to_string();
                                if !uri_str.is_empty() {
                                    resolved.insert(
                                        uri_str.clone(),
                                        AlbumSummary {
                                            id: id_str,
                                            uri: uri_str,
                                            name: album.name,
                                            artists,
                                            release_date,
                                            image_url,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut ordered = Vec::with_capacity(uris.len());
    for uri in uris {
        if let Ok(key) = uri.to_uri() {
            if let Some(a) = resolved.get(&key) {
                ordered.push(a.clone());
            }
        }
    }
    ordered
}

/// Ultra-fast batched track metadata fetcher using Spotify's `extended-metadata` endpoint.
/// Resolves 50 tracks in ONE single protobuf HTTP request (~100ms, zero burst-drop!).
async fn fetch_meta_tracks_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Result<Vec<MetaTrack>, String> {
    if uris.is_empty() {
        return Ok(Vec::new());
    }

    let mut resolved_map: std::collections::HashMap<String, MetaTrack> =
        std::collections::HashMap::with_capacity(uris.len());
    let mut batch_successes = 0usize;
    let mut last_batch_error: Option<String> = None;

    // Fetch in batches of 50 URIs per single HTTP request.
    for chunk in uris.chunks(50) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::TRACK_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();

        if entity_request.is_empty() {
            continue;
        }

        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };

        match session.spclient().get_extended_metadata(req).await {
            Ok(res) => {
                batch_successes += 1;
                for ext in res.extended_metadata {
                    for data in ext.extension_data {
                        let entity_uri = data.entity_uri;
                        if let Some(any) = data.extension_data.into_option() {
                            if let Ok(proto_track) = ProtoTrack::parse_from_bytes(&any.value) {
                                if let Ok(meta) = MetaTrack::try_from(&proto_track) {
                                    let key = if !entity_uri.is_empty() {
                                        entity_uri
                                    } else {
                                        meta.id.to_uri().unwrap_or_default()
                                    };
                                    if !key.is_empty() {
                                        resolved_map.insert(key, meta);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                last_batch_error = Some(e.to_string());
            }
        }
    }

    if batch_successes == 0 {
        if let Some(err) = last_batch_error {
            return Err(format!("Parça bilgileri alınamadı: {err}"));
        }
    }

    // Preserve exact playlist/collection ordering (including duplicate tracks);
    // fall back individually only for rare missing entries, stopping early on consecutive errors.
    let mut ordered = Vec::with_capacity(uris.len());
    let mut consecutive_fallback_errors = 0usize;
    for uri in uris {
        let Ok(key) = uri.to_uri() else { continue };
        if let Some(track) = resolved_map.get(&key) {
            ordered.push(track.clone());
        } else if consecutive_fallback_errors < 3 {
            match MetaTrack::get(session, &uri).await {
                Ok(track) => {
                    consecutive_fallback_errors = 0;
                    resolved_map.insert(key, track.clone());
                    ordered.push(track);
                }
                Err(_) => {
                    consecutive_fallback_errors += 1;
                }
            }
        }
    }
    Ok(ordered)
}

async fn resolve_tracks_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Result<Vec<TrackItem>, String> {
    let raw = fetch_meta_tracks_batch(session, uris).await?;
    Ok(raw.into_iter().map(meta_track_to_item).collect())
}

fn build_search_results_from_meta_tracks(raw_tracks: Vec<MetaTrack>) -> SearchResults {
    let mut tracks = Vec::with_capacity(raw_tracks.len());
    let mut artists = Vec::new();
    let mut albums = Vec::new();
    let mut seen_artists = std::collections::HashSet::new();
    let mut seen_albums = std::collections::HashSet::new();

    for t in raw_tracks {
        // Extract unique artists & albums directly from resolved tracks (zero extra network calls!).
        for artist in t.artists.iter() {
            let uri = artist.id.to_uri().unwrap_or_default();
            if !uri.is_empty() && seen_artists.insert(uri.clone()) {
                let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                let image_url = artist
                    .portraits
                    .iter()
                    .max_by_key(|img| img.width)
                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                artists.push(ArtistSummary {
                    id,
                    uri,
                    name: artist.name.clone(),
                    image_url,
                });
            }
        }

        let album_uri = t.album.id.to_uri().unwrap_or_default();
        if !album_uri.is_empty() && seen_albums.insert(album_uri.clone()) {
            let id = album_uri.rsplit(':').next().unwrap_or(&album_uri).to_string();
            let image_url = t
                .album
                .covers
                .iter()
                .max_by_key(|img| img.width)
                .or_else(|| t.album.cover_group.iter().max_by_key(|img| img.width))
                .map(|img| format!("https://i.scdn.co/image/{}", img.id));
            let album_artists: Vec<String> = if !t.artists_with_role.is_empty() {
                t.artists_with_role.iter().map(|a| a.name.clone()).collect()
            } else {
                t.artists.iter().map(|a| a.name.clone()).collect()
            };
            albums.push(AlbumSummary {
                id,
                uri: album_uri,
                name: t.album.name.clone(),
                artists: album_artists,
                release_date: String::new(),
                image_url,
            });
        }

        tracks.push(meta_track_to_item(t));
    }

    SearchResults {
        tracks,
        playlists: Vec::new(),
        artists,
        albums,
        profiles: Vec::new(),
    }
}

fn normalize_spotify_image_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return Some(trimmed.to_string());
    }
    if let Some(id) = trimmed.strip_prefix("spotify:image:") {
        return Some(format!("https://i.scdn.co/image/{id}"));
    }
    if let Some(id) = trimmed.strip_prefix("spotify:mosaic:") {
        return Some(format!("https://mosaic.scdn.co/300/{id}"));
    }
    None
}

fn parse_web_api_search(root: &serde_json::Value, query: &str) -> SearchResults {
    let tracks = root
        .pointer("/tracks/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let id = t.get("id")?.as_str()?.to_string();
                    let uri = t
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:track:{id}"));
                    let name = t.get("name")?.as_str()?.to_string();
                    let mut artists = Vec::new();
                    let mut artist_uris = Vec::new();
                    if let Some(a_arr) = t.get("artists").and_then(|v| v.as_array()) {
                        for a in a_arr {
                            if let Some(an) = a.get("name").and_then(|v| v.as_str()) {
                                artists.push(an.to_string());
                                artist_uris.push(
                                    a.get("uri")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                );
                            }
                        }
                    }
                    let album = t.get("album");
                    let album_name = album
                        .and_then(|a| a.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let album_uri = album
                        .and_then(|a| a.get("uri"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let album_image_url = album
                        .and_then(|a| a.get("images"))
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let duration_ms = t.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                    let explicit = t.get("explicit").and_then(|v| v.as_bool()).unwrap_or(false);
                    Some(TrackItem {
                        id,
                        uri,
                        name,
                        artists,
                        artist_uris,
                        album_name,
                        album_uri,
                        album_image_url,
                        duration_ms,
                        explicit,
                        added_by: None,
                        added_by_id: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let artists = root
        .pointer("/artists/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let id = a.get("id")?.as_str()?.to_string();
                    let uri = a
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:artist:{id}"));
                    let name = a.get("name")?.as_str()?.to_string();
                    let image_url = a
                        .get("images")
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    Some(ArtistSummary {
                        id,
                        uri,
                        name,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let albums = root
        .pointer("/albums/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let id = a.get("id")?.as_str()?.to_string();
                    let uri = a
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:album:{id}"));
                    let name = a.get("name")?.as_str()?.to_string();
                    let artists = a
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.get("name").and_then(|v| v.as_str()).map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    let release_date = a
                        .get("release_date")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let image_url = a
                        .get("images")
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    Some(AlbumSummary {
                        id,
                        uri,
                        name,
                        artists,
                        release_date,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let playlists = root
        .pointer("/playlists/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let id = p.get("id")?.as_str()?.to_string();
                    let uri = p
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:playlist:{id}"));
                    let name = p.get("name")?.as_str()?.to_string();
                    let description = p
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let owner_name = p
                        .pointer("/owner/display_name")
                        .or_else(|| p.pointer("/owner/id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Spotify")
                        .to_string();
                    let track_count = p
                        .pointer("/tracks/total")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let image_url = p
                        .get("images")
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let collaborative = p
                        .get("collaborative")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    Some(PlaylistSummary {
                        id,
                        uri,
                        name,
                        description,
                        owner_name,
                        track_count,
                        image_url,
                        mosaic_urls: Vec::new(),
                        collaborative,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut profiles = Vec::new();
    let mut seen_profiles = std::collections::HashSet::new();
    let q_norm = crate::spotify::normalize_search_text(query);
    let q_words: Vec<&str> = q_norm.split_whitespace().collect();
    if let Some(arr) = root.pointer("/playlists/items").and_then(|v| v.as_array()) {
        for p in arr {
            let Some(owner_id) = p.pointer("/owner/id").and_then(|v| v.as_str()).map(str::trim) else {
                continue;
            };
            if owner_id.is_empty() || owner_id.eq_ignore_ascii_case("spotify") {
                continue;
            }
            let display = p
                .pointer("/owner/display_name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(owner_id);
            let hay = format!(
                "{} {}",
                crate::spotify::normalize_search_text(display),
                crate::spotify::normalize_search_text(owner_id)
            );
            let matches = !q_norm.is_empty()
                && (hay.contains(&q_norm)
                    || (!q_words.is_empty() && q_words.iter().all(|w| hay.contains(w))));
            if matches {
                let uri = p
                    .pointer("/owner/uri")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| format!("spotify:user:{owner_id}"));
                if seen_profiles.insert(uri.clone()) {
                    profiles.push(ProfilePerson {
                        uri,
                        name: display.to_string(),
                        image_url: None,
                        is_artist: false,
                    });
                }
            }
        }
    }

    SearchResults {
        tracks,
        playlists,
        artists,
        albums,
        profiles,
    }
}

fn parse_spclient_search(root: &serde_json::Value) -> SearchResults {
    let results = root.get("results").unwrap_or(root);

    let tracks = results
        .pointer("/tracks/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let mut artists = Vec::new();
                    let mut artist_uris = Vec::new();
                    if let Some(arr) = item.get("artists").and_then(|v| v.as_array()) {
                        for x in arr {
                            if let Some(aname) = x.get("name").and_then(|n| n.as_str()) {
                                artists.push(aname.to_string());
                                artist_uris.push(
                                    x.get("uri")
                                        .and_then(|n| n.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                );
                            }
                        }
                    }
                    let album_name = item
                        .pointer("/album/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let album_uri = item
                        .pointer("/album/uri")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let album_image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url)
                        .or_else(|| {
                            item.pointer("/album/image")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_spotify_image_url)
                        });
                    let duration_ms = item
                        .get("duration")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let explicit = item
                        .get("explicit")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);

                    Some(TrackItem {
                        id,
                        uri,
                        name,
                        artists,
                        artist_uris,
                        album_name,
                        album_uri,
                        album_image_url,
                        duration_ms,
                        explicit,
                        added_by: None,
                        added_by_id: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let artists = results
        .pointer("/artists/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    Some(ArtistSummary {
                        id,
                        uri,
                        name,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let albums = results
        .pointer("/albums/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let artists = item
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    let release_date = item
                        .get("releaseYear")
                        .and_then(|v| v.as_i64())
                        .map(|y| y.to_string())
                        .unwrap_or_default();
                    Some(AlbumSummary {
                        id,
                        uri,
                        name,
                        artists,
                        release_date,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut playlists: Vec<PlaylistSummary> = results
        .pointer("/playlists/hits")
        .or_else(|| results.pointer("/playlists/items"))
        .or_else(|| root.pointer("/playlists/hits"))
        .or_else(|| root.pointer("/playlists/items"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(parse_spclient_playlist_item)
                .collect()
        })
        .unwrap_or_default();

    if playlists.is_empty() {
        let mut seen = std::collections::HashSet::new();
        collect_spclient_playlists(root, &mut seen, &mut playlists, 20);
    }

    let mut profiles: Vec<ProfilePerson> = results
        .pointer("/profiles/hits")
        .or_else(|| results.pointer("/users/hits"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let name = item
                        .get("name")
                        .or_else(|| item.get("username"))
                        .and_then(|v| v.as_str())?
                        .to_string();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    Some(ProfilePerson {
                        uri,
                        name,
                        image_url,
                        is_artist: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    if profiles.is_empty() {
        let mut seen = std::collections::HashSet::new();
        collect_spclient_profiles(root, &mut seen, &mut profiles, 12);
    }

    SearchResults {
        tracks,
        playlists,
        artists,
        albums,
        profiles,
    }
}

fn collect_spclient_profiles(
    val: &serde_json::Value,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<ProfilePerson>,
    max_items: usize,
) {
    if out.len() >= max_items {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(uri) = map.get("uri").and_then(|v| v.as_str()) {
                if uri.starts_with("spotify:user:") {
                    if let Some(name) = map
                        .get("name")
                        .or_else(|| map.get("display_name"))
                        .or_else(|| map.get("username"))
                        .and_then(|v| v.as_str())
                    {
                        if seen.insert(uri.to_string()) {
                            let image_url = map
                                .get("image")
                                .or_else(|| map.get("image_url"))
                                .and_then(|v| v.as_str())
                                .and_then(normalize_spotify_image_url);
                            out.push(ProfilePerson {
                                uri: uri.to_string(),
                                name: name.to_string(),
                                image_url,
                                is_artist: false,
                            });
                            if out.len() >= max_items {
                                return;
                            }
                        }
                    }
                }
            }
            for child in map.values() {
                collect_spclient_profiles(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr {
                collect_spclient_profiles(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn parse_spclient_playlist_item(item: &serde_json::Value) -> Option<PlaylistSummary> {
    let uri = item.get("uri")?.as_str()?.to_string();
    if !uri.starts_with("spotify:playlist:") {
        return None;
    }
    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
    let name = item
        .get("name")
        .or_else(|| item.get("title"))
        .and_then(|v| v.as_str())?
        .to_string();
    let owner_name = item
        .get("author")
        .or_else(|| item.pointer("/owner/display_name"))
        .or_else(|| item.pointer("/owner/name"))
        .or_else(|| item.pointer("/owner/id"))
        .and_then(|v| v.as_str())
        .unwrap_or("Spotify")
        .to_string();
    let image_url = item
        .get("image")
        .and_then(|v| v.as_str())
        .and_then(normalize_spotify_image_url)
        .or_else(|| {
            item.get("images")
                .and_then(|v| v.as_array())
                .and_then(|imgs| imgs.first())
                .and_then(|img| img.get("url").or_else(|| img.get("uri")))
                .and_then(|v| v.as_str())
                .and_then(normalize_spotify_image_url)
        });
    let track_count = item
        .get("trackCount")
        .or_else(|| item.pointer("/tracks/total"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    Some(PlaylistSummary {
        id,
        uri,
        name,
        description: item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        owner_name,
        track_count,
        image_url,
        mosaic_urls: Vec::new(),
        collaborative: item
            .get("collaborative")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    })
}

fn collect_spclient_playlists(
    val: &serde_json::Value,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<PlaylistSummary>,
    max_items: usize,
) {
    if out.len() >= max_items {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(pl) = parse_spclient_playlist_item(val) {
                if seen.insert(pl.uri.clone()) {
                    out.push(pl);
                    if out.len() >= max_items {
                        return;
                    }
                }
            }
            for child in map.values() {
                collect_spclient_playlists(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr {
                collect_spclient_playlists(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn meta_playlist_to_summary(pl: MetaPlaylist) -> PlaylistSummary {
    let (id_str, owner_name) = match &pl.id {
        SpotifyUri::Playlist { id, user } => (
            id.to_base62().unwrap_or_default(),
            user.clone().unwrap_or_else(|| "Spotify".to_string()),
        ),
        _ => (String::new(), "Spotify".to_string()),
    };

    let uri = pl.id.to_uri().unwrap_or_else(|_| format!("spotify:playlist:{id_str}"));

    let image_url = pl
        .attributes
        .picture_sizes
        .first()
        .and_then(|p| normalize_spotify_image_url(&p.url))
        .or_else(|| {
            pl.attributes
                .format_attributes
                .get("image_url")
                .and_then(|u| normalize_spotify_image_url(u))
        })
        .or_else(|| {
            if pl.attributes.picture.is_empty() {
                None
            } else {
                let hex: String = pl
                    .attributes
                    .picture
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                Some(format!("https://i.scdn.co/image/{hex}"))
            }
        });

    PlaylistSummary {
        id: id_str,
        uri,
        name: pl.attributes.name,
        description: pl.attributes.description,
        owner_name,
        track_count: pl.length.max(0) as u32,
        image_url,
        mosaic_urls: Vec::new(),
        collaborative: pl.attributes.is_collaborative,
    }
}

fn meta_track_to_item(track: MetaTrack) -> TrackItem {
    let uri = track.id.to_uri().unwrap_or_default();
    let id = uri
        .rsplit(':')
        .next()
        .unwrap_or(&uri)
        .to_string();

    let (artists, artist_uris): (Vec<String>, Vec<String>) = if !track.artists_with_role.is_empty()
    {
        (
            track
                .artists_with_role
                .iter()
                .map(|a| a.name.clone())
                .collect(),
            track
                .artists_with_role
                .iter()
                .filter_map(|a| a.id.to_uri().ok())
                .collect(),
        )
    } else {
        (
            track.artists.iter().map(|a| a.name.clone()).collect(),
            track
                .artists
                .iter()
                .filter_map(|a| a.id.to_uri().ok())
                .collect(),
        )
    };

    let album_uri = track.album.id.to_uri().ok();
    let album_image_url = track
        .album
        .covers
        .iter()
        .max_by_key(|img| img.width)
        .or_else(|| track.album.cover_group.iter().max_by_key(|img| img.width))
        .map(|img| format!("https://i.scdn.co/image/{}", img.id));

    TrackItem {
        id,
        uri,
        name: track.name,
        artists,
        artist_uris,
        album_name: track.album.name,
        album_uri,
        album_image_url,
        duration_ms: track.duration.max(0) as u64,
        explicit: track.is_explicit,
        added_by: None,
        added_by_id: None,
    }
}

/// librespot describes a playing song without its album's address. The page gets it with the next
/// position report, at most a second later.
async fn add_album_uri(session: Session, status: Arc<RwLock<LocalEngineStatus>>) {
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

fn audio_item_to_track_item(item: &AudioItem) -> TrackItem {
    let id = item
        .uri
        .rsplit(':')
        .next()
        .unwrap_or(&item.uri)
        .to_string();

    let (artists, artist_uris, album_name) = match &item.unique_fields {
        UniqueFields::Track {
            artists,
            album,
            album_artists,
            ..
        } => {
            let names: Vec<String> = if !artists.is_empty() {
                artists.iter().map(|a| a.name.clone()).collect()
            } else {
                album_artists.clone()
            };
            let uris: Vec<String> = artists.iter().filter_map(|a| a.id.to_uri().ok()).collect();
            (names, uris, album.clone())
        }
        UniqueFields::Episode { show_name, .. } => {
            (vec![show_name.clone()], Vec::new(), show_name.clone())
        }
        UniqueFields::Local { artists, album, .. } => (
            artists.clone().into_iter().collect(),
            Vec::new(),
            album.clone().unwrap_or_default(),
        ),
    };

    let album_image_url = item
        .covers
        .iter()
        .max_by_key(|c| c.width)
        .map(|c| c.url.clone());

    TrackItem {
        id,
        uri: item.uri.clone(),
        name: item.name.clone(),
        artists,
        artist_uris,
        album_name,
        album_uri: None,
        album_image_url,
        duration_ms: u64::from(item.duration_ms),
        explicit: item.is_explicit,
        added_by: None,
        added_by_id: None,
    }
}

async fn capture_resume_point(
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
    recovery: &Recovery,
) -> Option<ResumePoint> {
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
fn key_failure(recovery: &Recovery, event: &PlayerEvent) -> Option<(ResumePoint, LoadFailure)> {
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
async fn stop_skipping(runtime: &RwLock<Option<ActiveRuntime>>) {
    if let Some(rt) = runtime.read().await.as_ref() {
        let _ = rt.spirc.disconnect(true);
    }
}

/// Feeds the stall detection and notices other devices taking playback over.
fn watch_player_event(recovery: &Recovery, event: &PlayerEvent) {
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
            recovery.watch().settled(true, now);
            recovery.keys().reset();
            *recovery.resume() = None;
            clear_load_failure();
        }
        PlayerEvent::Paused { .. }
        | PlayerEvent::Stopped { .. }
        | PlayerEvent::EndOfTrack { .. }
        | PlayerEvent::Unavailable { .. } => recovery.watch().settled(false, now),
        PlayerEvent::SessionDisconnected { .. } => {
            if let Some(source) = recovery.source().as_mut() {
                source.inactive_since = Some(now);
            }
        }
        _ => recovery.watch().heard(now),
    }
}

async fn apply_player_event(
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
                if let Ok(raw) = serde_json::to_string(&track) {
                    store.record_play_history(&track.uri, &raw);
                }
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

static LAST_LIBRESPOT_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static LAST_LOAD_FAILURE: std::sync::Mutex<Option<LoadFailure>> = std::sync::Mutex::new(None);
static LIBRESPOT_LOG_RING: std::sync::Mutex<Option<std::collections::VecDeque<String>>> =
    std::sync::Mutex::new(None);

struct LibrespotErrorLogger;

impl log::Log for LibrespotErrorLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        let target = metadata.target();
        metadata.level() <= log::Level::Warn
            && (target.starts_with("librespot") || target.starts_with("spox"))
    }

    fn log(&self, record: &log::Record) {
        // Downloads are kept out of librespot's size limit on purpose (see `downloads`).
        let expected = record.target() == "librespot_core::cache"
            && record.args().to_string().starts_with("limiter could not touch");
        if self.enabled(record.metadata()) && !expected {
            let ts = chrono::Local::now().format("%H:%M:%S");
            let line = format!("[{ts}] [{}] [{}] {}", record.level(), record.target(), record.args());
            if cfg!(debug_assertions) {
                eprintln!("{line}");
            }
            if let Some(failure) = LoadFailure::from_log(&record.args().to_string()) {
                if let Ok(mut guard) = LAST_LOAD_FAILURE.lock() {
                    *guard = Some(failure);
                }
            }
            if record.level() == log::Level::Error {
                if let Ok(mut guard) = LAST_LIBRESPOT_ERROR.lock() {
                    *guard = Some(format!("[{}] {}", record.target(), record.args()));
                }
            }
            if let Ok(mut guard) = LIBRESPOT_LOG_RING.lock() {
                let ring = guard.get_or_insert_with(|| std::collections::VecDeque::with_capacity(64));
                if ring.len() >= 60 {
                    ring.pop_front();
                }
                ring.push_back(line);
            }
        }
    }

    fn flush(&self) {}
}

static ERROR_LOGGER: LibrespotErrorLogger = LibrespotErrorLogger;

pub fn init_librespot_error_logger() {
    let _ = log::set_logger(&ERROR_LOGGER);
    log::set_max_level(log::LevelFilter::Warn);
}

fn last_librespot_error() -> Option<String> {
    LAST_LIBRESPOT_ERROR.lock().ok().and_then(|g| g.clone())
}

fn last_load_failure() -> Option<LoadFailure> {
    LAST_LOAD_FAILURE.lock().ok().and_then(|g| *g)
}

fn clear_load_failure() {
    if let Ok(mut guard) = LAST_LOAD_FAILURE.lock() {
        *guard = None;
    }
}

pub fn get_diagnostic_logs() -> Vec<String> {
    LIBRESPOT_LOG_RING
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|r| r.iter().cloned().collect()))
        .unwrap_or_default()
}

pub fn clear_diagnostic_logs() {
    if let Ok(mut g) = LIBRESPOT_LOG_RING.lock() {
        if let Some(ring) = g.as_mut() {
            ring.clear();
        }
    }
    if let Ok(mut g) = LAST_LIBRESPOT_ERROR.lock() {
        *g = None;
    }
}

/// Eco streams in a lower quality. librespot finds a downloaded file only in the quality it was
/// downloaded in, so with downloads the chosen quality stays: they need no network at all.
fn playback_kbps(chosen: u16, eco: bool, has_downloads: bool) -> u16 {
    if eco && !has_downloads {
        chosen.min(ECO_KBPS)
    } else {
        chosen
    }
}

fn normalize_bitrate_kbps(kbps: u16) -> u16 {
    match kbps {
        0..=128 => 96,
        129..=240 => 160,
        _ => 320,
    }
}

pub(crate) fn clean_spotify_user_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let id = if let Some(rest) = trimmed.strip_prefix("spotify:user:") {
        rest.trim()
    } else if let Some(idx) = trimmed.find("open.spotify.com/user/") {
        let after = &trimmed[idx + "open.spotify.com/user/".len()..];
        after.split(&['?', '/', '#'][..]).next().unwrap_or("").trim()
    } else {
        trimmed
    };
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn encode_path_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn build_audio_cache(limit_mb: u64) -> Option<Cache> {
    let base = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Spox")
        .join("audio");
    let volume_dir = base.join("volume");
    let files_dir = base.join("files");
    // Kept out of librespot's sight while it applies the size limit.
    downloads::detach(&files_dir);
    let cache = Cache::new(
        None,
        Some(volume_dir),
        Some(files_dir.clone()),
        Some(limit_mb.saturating_mul(1024 * 1024)),
    )
    .ok();
    downloads::attach(&files_dir);
    cache
}

pub fn audio_cache_dir_size_bytes() -> u64 {
    let files_dir = audio_files_dir();
    fn walk_size(dir: &std::path::Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total = total.saturating_add(walk_size(&path));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }
    walk_size(&files_dir)
}

fn audio_files_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Spox")
        .join("audio")
        .join("files")
}

/// Until this is true, a download without a protected file is not known to be missing.
pub fn downloads_checked(store: &CacheStore) -> bool {
    matches!(
        store.get_setting(crate::cache::SETTING_DOWNLOADS_CHECKED),
        Ok(Some(_))
    )
}

/// The downloads that play from disk in this quality.
pub fn usable_downloads(store: &CacheStore, kbps: u16) -> std::collections::HashSet<String> {
    let on_disk = downloads::protected_tracks(&audio_files_dir());
    store
        .list_downloaded_tracks()
        .into_iter()
        .filter(|rec| rec.bitrate_kbps.is_none_or(|saved| saved == kbps))
        .map(|rec| rec.track_id)
        .filter(|id| on_disk.contains(id))
        .collect()
}

pub fn forget_download(track_id: &str) {
    downloads::forget(&audio_files_dir(), track_id);
}

pub fn clear_audio_cache_files() {
    let files_dir = audio_files_dir();
    downloads::forget_all(&files_dir);
    let _ = std::fs::remove_dir_all(&files_dir);
    let _ = std::fs::create_dir_all(&files_dir);
}

fn percent_to_u16(percent: u8) -> u16 {
    ((u32::from(percent.min(100)) * u32::from(u16::MAX)) / 100) as u16
}

fn u16_to_percent(volume: u16) -> u8 {
    ((u32::from(volume) * 100 + u32::from(u16::MAX) / 2) / u32::from(u16::MAX)) as u8
}

fn encode_proto_varint(buf: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
}

fn encode_proto_string(buf: &mut Vec<u8>, field_num: u32, s: &str) {
    if s.is_empty() {
        return;
    }
    encode_proto_varint(buf, (u64::from(field_num) << 3) | 2);
    encode_proto_varint(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

fn encode_proto_int32(buf: &mut Vec<u8>, field_num: u32, v: i32) {
    if v == 0 {
        return;
    }
    encode_proto_varint(buf, u64::from(field_num) << 3);
    encode_proto_varint(buf, v as u64);
}

fn read_proto_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    while *pos < bytes.len() && shift < 64 {
        let b = bytes[*pos];
        *pos += 1;
        result |= u64::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

fn skip_proto_field(bytes: &[u8], pos: &mut usize, wire_type: u64) -> bool {
    match wire_type {
        0 => read_proto_varint(bytes, pos).is_some(),
        1 => match pos.checked_add(8) {
            Some(end) if end <= bytes.len() => {
                *pos = end;
                true
            }
            _ => false,
        },
        2 => {
            let Some(raw_len) = read_proto_varint(bytes, pos) else {
                return false;
            };
            let Ok(len) = usize::try_from(raw_len) else {
                return false;
            };
            match pos.checked_add(len) {
                Some(end) if end <= bytes.len() => {
                    *pos = end;
                    true
                }
                _ => false,
            }
        }
        5 => match pos.checked_add(4) {
            Some(end) if end <= bytes.len() => {
                *pos = end;
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// Decodes `spotify.collection.proto.v2.PageResponse` extracting non-removed `CollectionItem.uri`
/// values and optional `next_page_token` (field 2).
fn decode_collection_page(bytes: &[u8]) -> (Vec<String>, Option<String>) {
    let mut uris = Vec::new();
    let mut next_page_token: Option<String> = None;
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(tag) = read_proto_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        match (field_num, wire_type) {
            (1, 2) => {
                let Some(raw_len) = read_proto_varint(bytes, &mut pos) else {
                    break;
                };
                let Ok(len) = usize::try_from(raw_len) else {
                    break;
                };
                let Some(end) = pos.checked_add(len) else {
                    break;
                };
                if end > bytes.len() {
                    break;
                }
                let item_bytes = &bytes[pos..end];
                pos = end;
                if let Some(uri) = decode_collection_item_uri(item_bytes) {
                    uris.push(uri);
                }
            }
            (2, 2) => {
                let Some(raw_len) = read_proto_varint(bytes, &mut pos) else {
                    break;
                };
                let Ok(len) = usize::try_from(raw_len) else {
                    break;
                };
                let Some(end) = pos.checked_add(len) else {
                    break;
                };
                if end > bytes.len() {
                    break;
                }
                if let Ok(token) = std::str::from_utf8(&bytes[pos..end]) {
                    if !token.is_empty() {
                        next_page_token = Some(token.to_string());
                    }
                }
                pos = end;
            }
            _ => {
                if !skip_proto_field(bytes, &mut pos, wire_type) {
                    break;
                }
            }
        }
    }
    (uris, next_page_token)
}

fn decode_collection_item_uri(bytes: &[u8]) -> Option<String> {
    let mut uri: Option<String> = None;
    let mut is_removed = false;
    let mut pos = 0usize;
    while pos < bytes.len() {
        let tag = read_proto_varint(bytes, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        match (field_num, wire_type) {
            (1, 2) => {
                let raw_len = read_proto_varint(bytes, &mut pos)?;
                let len = usize::try_from(raw_len).ok()?;
                let end = pos.checked_add(len)?;
                if end > bytes.len() {
                    return None;
                }
                if let Ok(s) = std::str::from_utf8(&bytes[pos..end]) {
                    uri = Some(s.to_string());
                }
                pos = end;
            }
            (3, 0) => {
                is_removed = read_proto_varint(bytes, &mut pos)? != 0;
            }
            _ => {
                if !skip_proto_field(bytes, &mut pos, wire_type) {
                    break;
                }
            }
        }
    }
    if is_removed {
        None
    } else {
        uri.filter(|u| !u.is_empty())
    }
}

fn parse_single_friend_json(f: &serde_json::Value) -> Option<FriendActivityItem> {
    let ts = f.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
    let user = f.get("user")?;
    let track = f.get("track")?;
    let user_name = user
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Arkadaş")
        .to_string();
    let user_uri = user
        .get("uri")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let user_image_url = user
        .get("imageUrl")
        .and_then(|v| v.as_str())
        .and_then(normalize_spotify_image_url);
    let track_name = track.get("name")?.as_str()?.to_string();
    let track_uri = track
        .get("uri")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let track_image_url = track
        .get("imageUrl")
        .and_then(|v| v.as_str())
        .and_then(normalize_spotify_image_url);
    let artist_name = track
        .pointer("/artist/name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let artist_uri = track
        .pointer("/artist/uri")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let album_name = track
        .pointer("/album/name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let album_uri = track
        .pointer("/album/uri")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let context_name = track
        .pointer("/context/name")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let context_uri = track
        .pointer("/context/uri")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);

    Some(FriendActivityItem {
        timestamp_ms: ts,
        user_name,
        user_uri,
        user_image_url,
        track_name,
        track_uri,
        track_image_url,
        artist_name,
        artist_uri,
        album_name,
        album_uri,
        context_name,
        context_uri,
    })
}

fn parse_friends_payload(bytes: &[u8]) -> Vec<FriendActivityItem> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Vec::new();
    };
    if let Some(arr) = json.get("friends").and_then(|v| v.as_array()) {
        return arr.iter().filter_map(parse_single_friend_json).collect();
    }
    if let Some(single) = parse_single_friend_json(&json) {
        return vec![single];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::playback_kbps;

    #[test]
    fn eco_lowers_the_quality_only_without_downloads() {
        assert_eq!(playback_kbps(320, false, false), 320);
        assert_eq!(playback_kbps(320, true, false), 160);
        assert_eq!(playback_kbps(96, true, false), 96);
        assert_eq!(playback_kbps(320, true, true), 320);
    }
}
