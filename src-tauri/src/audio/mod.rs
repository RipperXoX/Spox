//! Local native Rust audio playback engine powered by librespot 0.8 (Rodio + Spotify Connect)
//! plus zero-rate-limit Spotify SpClient metadata/playlist access and 10-band Biquad EQ.

mod artist;
mod ask;
mod avatar;
pub mod blend;
pub mod blocked;
mod catalog;
mod collection;
mod controls;
mod cover;
mod device_settings;
mod devices;
mod downloads;
pub mod eq;
mod events;
mod fade;
pub mod folders;
mod friends;
pub mod jam;
mod key_retry;
pub mod links;
mod logs;
mod lyrics;
pub mod mixes;
mod output;
mod pathfinder;
pub mod people;
pub mod playlist_edit;
pub mod playlist_songs;
mod playlists;
mod precache;
pub use precache::NOT_OFFERED;
mod profile;
mod queue;
mod radio;
pub mod reconnect;
mod releases;
mod search;
pub mod social;
mod storage;
pub mod tags;
mod visibility;

use crate::audio::eq::{AudioLevels, AudioMeter, EqConfig, EqSink, SharedEqState};
use crate::audio::key_retry::{KeyStep, LoadFailure};
use crate::audio::reconnect::{ConnectionPhase, LoadedSource, PendingTrack, Recovery, ResumePoint};
use crate::auth::{AuthError, AuthManager};
use crate::cache::CacheStore;
use crate::spotify::TrackItem;
use catalog::{
    audio_item_to_track_item, fetch_album_summaries_batch, fetch_episodes_batch,
    fetch_meta_tracks_batch, fetch_shows_batch, meta_track_to_item, normalize_spotify_image_url,
    resolve_tracks_batch,
};
use collection::LikedCacheEntry;
use controls::{percent_to_u16, u16_to_percent};
use events::{
    add_album_uri, apply_player_event, capture_resume_point, heard_status, key_failure,
    stop_skipping, watch_player_event,
};
use futures_util::StreamExt;
use librespot_connect::{
    ConnectConfig, LoadContextOptions, LoadRequest, LoadRequestOptions,
    Options as ConnectLoadOptions, PlayingTrack, Spirc,
};
use librespot_core::{Session, SessionConfig};
use librespot_core::authentication::Credentials;
use librespot_core::config::DeviceType;
use librespot_core::error::ErrorKind;
use librespot_playback::config::{Bitrate, PlayerConfig, VolumeCtrl};
use librespot_playback::mixer::{self, Mixer, MixerConfig};
use librespot_playback::player::{Player, PlayerEvent};
use logs::{clear_load_failure, last_librespot_error, last_load_failure};
use playlists::meta_playlist_to_summary;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use storage::{audio_files_dir, build_audio_cache};
use tauri::{AppHandle, Emitter};
use thiserror::Error;
use tokio::sync::{mpsc, Mutex, RwLock};
pub use logs::{
    clear_diagnostic_logs, get_diagnostic_logs, init_librespot_error_logger, start_log_file,
};
pub(crate) use profile::clean_spotify_user_id;
pub use storage::{
    audio_cache_dir_size_bytes, audio_cache_limit_mb, clear_audio_cache_files, downloads_checked,
    forget_download, usable_downloads,
};

pub const LOCAL_DEVICE_NAME: &str = "Spox";
pub const LOCAL_PLAYER_EVENT_NAME: &str = "spox://local-player";
/// The music was stopped because the user wants to sleep.
pub const SLEEP_EVENT_NAME: &str = "spox://sleep-timer";

fn announce_sleep(app: Option<&AppHandle>) {
    if let Some(app) = app {
        let _ = app.emit(SLEEP_EVENT_NAME, ());
    }
}
const RADIO_SONGS: usize = 50;
/// A stop this soon after "next" means that there was no next song.
const NEXT_ENDS_LIST_WITHIN: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Ses mikseri başlatılamadı: {0}")]
    MixerInit(String),
    #[error("Spotify Connect yerel oturumu başlatılamadı: {0}")]
    ConnectInit(String),
    #[error("Spotify oturumu reddetti: {0}")]
    Rejected(String),
    #[error("Oturum açılmadı")]
    SignedOut,
    #[error("Bu Spotify hesabı Premium değil. Spox yalnızca Premium hesaplarla çalışır, Premium bir hesapla giriş yap.")]
    NotPremium,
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
    /// The volume Spotify knows.
    announced_volume: Option<u16>,
    is_active: bool,
    position_anchor: Option<Instant>,
    active_play_request_id: Option<u64>,
}
const CONNECT_TIMEOUT: Duration = Duration::from_secs(45);
const ACCOUNT_LOOK_EVERY: Duration = Duration::from_millis(50);
const ACCOUNT_TOLD_WITHIN: Duration = Duration::from_secs(2);

/// Not known until Spotify has told what kind of account it is.
fn is_premium(session: &Session) -> Option<bool> {
    session.get_user_attribute("type").map(|kind| kind == "premium")
}

async fn until_not_premium(session: &Session) {
    while is_premium(session) != Some(false) {
        tokio::time::sleep(ACCOUNT_LOOK_EVERY).await;
    }
}
/// How long a dead session gets to wind down before it is dropped.
const SESSION_END_GRACE: Duration = Duration::from_secs(3);
const RESUME_CHECK_EVERY: Duration = Duration::from_millis(200);
const RESUME_CHECKS: u32 = 12;
const RESUMED_CHECKS: u32 = 40;
const WAKE_CHECKS: u32 = 25;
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
    /// Goes up with every pause, so that a song that is still being started notices it.
    pauses: AtomicU64,
    /// Goes up with everything the user starts. Looking up a radio takes a moment, and by then the
    /// user may have picked something else.
    picks: AtomicU64,
    fade: Arc<fade::Fade>,
    /// Others do not see what is played. Until Spox is closed.
    private_session: AtomicBool,
    unheard: output::Unheard,
    /// The music stops at the end of this song.
    stop_after: Arc<AtomicBool>,
    /// Goes up with every volume the user picks, so that only the last one is announced.
    volume_picks: Arc<AtomicU64>,
    /// The songs of the queue as it was last read, by address.
    queue_songs: Mutex<HashMap<String, TrackItem>>,
    /// Held while the artists of the liked songs are looked up.
    singers: Mutex<()>,
    watched_friends: Mutex<friends::WatchedFriends>,
    /// The Jam the user is in, as Spotify last told.
    jam: jam::SharedJam,
    /// The song that no radio follows.
    alone: std::sync::Mutex<Option<String>>,
    pub blocked: blocked::Blocked,
    recovery: Arc<Recovery>,
    key_retry: mpsc::UnboundedSender<Duration>,
    key_retry_due: Mutex<mpsc::UnboundedReceiver<Duration>>,
    /// The last song of a list that is over, for more of its kind.
    radio_over: mpsc::UnboundedSender<String>,
    radio_over_due: Mutex<mpsc::UnboundedReceiver<String>>,
    /// When "next" was last pressed. On the last song it ends the list, just like the song itself.
    next_asked: Arc<std::sync::Mutex<Option<Instant>>>,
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
        let (radio_over, radio_over_due) = mpsc::unbounded_channel();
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
            pauses: AtomicU64::new(0),
            picks: AtomicU64::new(0),
            fade: Arc::default(),
            private_session: AtomicBool::default(),
            unheard: output::Unheard::default(),
            stop_after: Arc::default(),
            volume_picks: Arc::default(),
            queue_songs: Mutex::new(HashMap::new()),
            singers: Mutex::default(),
            watched_friends: Mutex::default(),
            jam: Default::default(),
            alone: Default::default(),
            blocked: Default::default(),
            recovery: Arc::new(Recovery::default()),
            key_retry,
            key_retry_due: Mutex::new(key_retry_due),
            radio_over,
            radio_over_due: Mutex::new(radio_over_due),
            next_asked: Arc::default(),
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
        heard_status(&self.status, &self.tracking, &self.unheard).await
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
        *self.recovery.parked() = None;
        *self.recovery.source() = None;
        self.recovery.watch().answered();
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
                } else if matches!(e, AudioError::NotPremium) {
                    self.recovery.clear();
                    self.set_phase(ConnectionPhase::NotPremium, Some(app)).await;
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
        let started = self.start(&token, Some(app.clone()), only_if_pending).await;
        if matches!(started, Err(AudioError::NotPremium)) {
            // Kept, it would be refused again at each start.
            let _ = auth.logout().await;
        }
        started.map(|_| ())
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

    /// Moves inside the song waiting for the connection or for its key. False when there is none.
    pub fn seek_pending(&self, position_ms: u32) -> bool {
        let mut resume = self.recovery.resume();
        let Some(point) = resume.as_mut() else {
            return false;
        };
        point.position_ms = position_ms;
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
        let in_list = point.context_uri.is_some() && !self.is_guest();
        let Some(expected) = point.track_uri.clone().filter(|_| in_list) else {
            return;
        };
        // A song that is no longer in its context (autoplay, edited playlist) makes librespot
        // start the context from the top, and a context it cannot look up makes it do nothing.
        // Load the song on its own then.
        for check in 1..=RESUMED_CHECKS {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if !self.is_running().await {
                return;
            }
            let loaded = self.status.read().await.current_track_uri.clone();
            let ignored = check == RESUMED_CHECKS / 2 && self.recovery.watch().is_unanswered();
            if loaded.is_none() && !ignored {
                continue;
            }
            if loaded.as_ref() != Some(&expected) {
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
        if let Some(heard) = self.hear_jam_again().await {
            return heard;
        }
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
            Some(ctx) => LoadRequest::from_context_uri(links::playlist_address(ctx), options),
            None => LoadRequest::from_tracks(point.uris.clone(), options),
        };
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        self.note_source(point.context_uri.clone(), point.uris.clone());
        self.recovery.watch().ask(Some(point.clone()), Instant::now());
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

        let limit_mb = audio_cache_limit_mb(
            self.cache
                .as_ref()
                .and_then(|c| c.get_setting(crate::cache::SETTING_AUDIO_CACHE_LIMIT_MB).ok().flatten())
                .and_then(|s| s.parse().ok()),
        );
        let cache = build_audio_cache(limit_mb);
        let session = Session::new(
            SessionConfig {
                device_id: self.device_id.clone(),
                ..SessionConfig::default()
            },
            cache,
        );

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
        let initial_volume_pct = self.status.read().await.volume_percent.max(1);
        mixer.set_volume(percent_to_u16(initial_volume_pct));
        let mixer_handle: Arc<dyn Mixer> = Arc::clone(&mixer);

        let eq_for_sink = Arc::clone(&self.eq_state);
        let meter_for_sink = Arc::clone(&self.meter);
        let mixer_for_sink = Arc::clone(&mixer);
        let unheard_for_sink = self.unheard.clone();
        let unheard_for_events = self.unheard.clone();
        let news = output::PlayerNews::default();
        let news_for_sink = Arc::clone(&news);
        let player = Player::new(
            player_config,
            session.clone(),
            Box::new(fade::FadeGain(Arc::clone(&self.fade))),
            move || {
                Box::new(EqSink::new(
                    Box::new(output::Speaker::new(
                        selected_output_device,
                        Arc::clone(&mixer_for_sink),
                        unheard_for_sink,
                        news_for_sink,
                    )),
                    eq_for_sink,
                    meter_for_sink,
                ))
            },
        );

        *news.lock().unwrap_or_else(|e| e.into_inner()) = Some(player.get_player_event_channel());
        let mut event_channel = player.get_player_event_channel();

        let connect_config = ConnectConfig {
            name: LOCAL_DEVICE_NAME.to_string(),
            device_type: DeviceType::Computer,
            initial_volume: percent_to_u16(initial_volume_pct),
            private_session: self.is_private(),
            ..ConnectConfig::default()
        };

        let credentials = Credentials::with_access_token(access_token);
        let player_for_spirc = Arc::clone(&player);
        let connecting = Spirc::new(connect_config, session.clone(), credentials, player, mixer);
        let connected = tokio::select! {
            biased;
            () = until_not_premium(&session) => {
                session.shutdown();
                return Err(AudioError::NotPremium);
            }
            connected = tokio::time::timeout(CONNECT_TIMEOUT, connecting) => connected,
        };
        if matches!(connected, Ok(Ok(_))) {
            // Spotify tells the kind of account on its own, mostly before this point.
            let told = async {
                while is_premium(&session).is_none() {
                    tokio::time::sleep(ACCOUNT_LOOK_EVERY).await;
                }
            };
            let _ = tokio::time::timeout(ACCOUNT_TOLD_WITHIN, told).await;
        }
        if is_premium(&session) == Some(false) {
            session.shutdown();
            return Err(AudioError::NotPremium);
        }
        let (spirc, spirc_task) = match connected {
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

        // The panel asks for the activity again when a followed person plays something else.
        if let Ok(mut changes) = session.dealer().add_listen_for(friends::PUSH_ADDRESS) {
            let generation = Arc::clone(&self.generation);
            let app = app_handle.clone();
            tokio::spawn(async move {
                while changes.next().await.is_some() {
                    if generation.load(Ordering::Acquire) != my_gen {
                        break;
                    }
                    if let Some(app) = &app {
                        let _ = app.emit("spox://friend-activity", ());
                    }
                }
            });
        }

        jam::watch(&session, Arc::clone(&self.jam), app_handle.clone());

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
        let radio_over = self.radio_over.clone();
        let next_asked = Arc::clone(&self.next_asked);
        let fade = Arc::clone(&self.fade);
        let stop_after = Arc::clone(&self.stop_after);
        tokio::spawn(async move {
            let mut activating = false;
            let mut song_ended = false;
            while let Some(mut event) = event_channel.recv().await {
                // What waits in the output stays there during a pause.
                if let PlayerEvent::Paused { position_ms, .. } = &mut event {
                    *position_ms = position_ms.saturating_sub(unheard_for_events.ms());
                }
                if gen_for_events.load(Ordering::Acquire) != my_gen {
                    break;
                }
                // A song that fails because its session died is loaded again on the next one. No
                // other device took over then either.
                if session_for_events.is_invalid()
                    && matches!(
                        event,
                        PlayerEvent::Unavailable { .. }
                            | PlayerEvent::Stopped { .. }
                            | PlayerEvent::SessionDisconnected { .. }
                    )
                {
                    continue;
                }
                // On becoming the active device librespot announces the volume it was started with,
                // and has not heard of any change since.
                match event {
                    PlayerEvent::SessionConnected { .. } => activating = true,
                    PlayerEvent::VolumeChanged { volume } if activating => {
                        activating = false;
                        let wanted = percent_to_u16(status_for_events.read().await.volume_percent);
                        if volume != wanted {
                            tracking_for_events.write().await.announced_volume = Some(wanted);
                            if let Some(rt) = runtime_for_events.read().await.as_ref() {
                                let _ = rt.spirc.set_volume(wanted);
                            }
                            continue;
                        }
                    }
                    _ => {}
                }
                // Read before the event clears the song.
                if matches!(
                    event,
                    PlayerEvent::SessionDisconnected { .. } | PlayerEvent::Stopped { .. }
                ) {
                    let held = capture_resume_point(
                        &status_for_events,
                        &tracking_for_events,
                        &recovery_for_events,
                    )
                    .await;
                    if held.is_some() {
                        *recovery_for_events.parked() = held;
                    }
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
                match event {
                    // The next song starts by itself, so it is paused right away and not heard.
                    PlayerEvent::EndOfTrack { .. } if stop_after.load(Ordering::Acquire) => {
                        fade.hush(true);
                    }
                    PlayerEvent::EndOfTrack { .. } => song_ended = true,
                    PlayerEvent::Loading { .. }
                    | PlayerEvent::TrackChanged { .. }
                    | PlayerEvent::Playing { .. } => {
                        song_ended = false;
                        *next_asked.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        if matches!(event, PlayerEvent::Playing { .. })
                            && fade.is_hushed()
                            && stop_after.swap(false, Ordering::AcqRel)
                        {
                            if let Some(rt) = runtime_for_events.read().await.as_ref() {
                                recovery_for_events.watch().pause_asked();
                                let _ = rt.spirc.pause();
                                let _ = rt.spirc.set_position_ms(0);
                            }
                            // The pause ends the silence. Should it get lost, the music is not.
                            let fade = Arc::clone(&fade);
                            tokio::spawn(async move {
                                tokio::time::sleep(Duration::from_secs(3)).await;
                                fade.hush(false);
                            });
                            announce_sleep(app_for_events.as_ref());
                        }
                    }
                    PlayerEvent::Paused { .. } => fade.hush(false),
                    PlayerEvent::Stopped { .. } if fade.is_hushed() => {
                        fade.hush(false);
                        stop_after.store(false, Ordering::Release);
                        announce_sleep(app_for_events.as_ref());
                    }
                    PlayerEvent::Stopped { .. } => {
                        let skipped = next_asked
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .take()
                            .is_some_and(|at| at.elapsed() < NEXT_ENDS_LIST_WITHIN);
                        let own_list = recovery_for_events.source().as_ref().is_some_and(|source| {
                            source.context_uri.is_none()
                                && !source.uris.is_empty()
                                && source.inactive_since.is_none()
                        });
                        let last = status_for_events.read().await.current_track_uri.clone();
                        if let Some(last) = last.filter(|uri| {
                            own_list && (song_ended || skipped) && radio::is_song(uri)
                        }) {
                            let _ = radio_over.send(last);
                        }
                        song_ended = false;
                    }
                    _ => {}
                }
                let event_type = apply_player_event(
                    &status_for_events,
                    &tracking_for_events,
                    cache_for_events.as_deref(),
                    event,
                )
                .await;
                if matches!(event_type, Some("position_changed" | "playing")) {
                    fade::start_if_due(
                        &fade,
                        &status_for_events,
                        &tracking_for_events,
                    )
                    .await;
                }
                if let (Some(kind), Some(handle)) = (event_type, app_for_events.as_ref()) {
                    if gen_for_events.load(Ordering::Acquire) != my_gen {
                        break;
                    }
                    let snapshot =
                        heard_status(&status_for_events, &tracking_for_events, &unheard_for_events).await;
                    if let (Some(store), Some(track)) = (&cache_for_events, &snapshot.current_track) {
                        if matches!(kind, "playing" | "paused" | "position_changed") {
                            let list = recovery_for_events.source().as_ref().and_then(|s| s.context_uri.clone());
                            store.keep_song(track, list, u64::from(snapshot.position_ms), snapshot.is_playing);
                        }
                    }
                    if kind == "playback_stopped" {
                        if let Some(store) = &cache_for_events {
                            store.song_stopped();
                        }
                    }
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
        tokio::spawn(reconnect::test_connection(session_for_spirc.clone()));
        tokio::spawn(async move {
            let connected = Instant::now();
            let mut spirc_task = Box::pin(spirc_task);
            loop {
                tokio::select! {
                    () = &mut spirc_task => break,
                    () = tokio::time::sleep(reconnect::look_every(connected.elapsed())) => {}
                }
                if !session_for_spirc.is_invalid() {
                    if !recovery_for_spirc.take_stall(Instant::now()) {
                        continue;
                    }
                    let ignored = recovery_for_spirc.watch().is_unanswered();
                    log::warn!("playback stalled (request ignored: {ignored}); replacing the session");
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
            // Dropping the player joins its thread, which may still wait for data from the dead
            // connection. That must not hold up the next one.
            tokio::task::spawn_blocking(move || drop((spirc_task, player_for_spirc)));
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
                    // A song asked for while the session was dying comes first.
                    recovery_for_spirc.resume().get_or_insert(point);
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

    pub async fn shutdown(&self) {
        let _lifecycle = self.lifecycle_lock.lock().await;
        // A paused song was kept when it stopped, and another player may have played since.
        let last = self.status().await;
        if let (Some(store), Some(track)) = (&self.cache, last.current_track.filter(|_| last.is_playing)) {
            let list = self.recovery.source().as_ref().and_then(|s| s.context_uri.clone());
            store.write_song(&track, list, u64::from(last.position_ms), true, true);
        }
        self.generation.fetch_add(1, Ordering::AcqRel);
        let taken = self.runtime.write().await.take();
        self.recovery.clear();
        if let Some(rt) = taken {
            let _ = rt.spirc.shutdown();
            rt.session.shutdown();
        }
        *self.liked_uris_cache.write().await = None;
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

#[cfg(test)]
mod tests {
    use super::{is_premium, playback_kbps, until_not_premium};
    use librespot_core::{Session, SessionConfig};
    use std::time::Duration;

    /// librespot itself ends the whole program here, so this also tests `librespot.patch`.
    #[tokio::test]
    async fn an_account_without_premium_ends_only_the_session() {
        let session = Session::new(SessionConfig::default(), None);
        assert_eq!(is_premium(&session), None);
        session.set_user_attribute("type", "premium");
        assert_eq!(is_premium(&session), Some(true));
        assert!(!session.is_invalid());

        session.set_user_attribute("type", "free");
        assert_eq!(is_premium(&session), Some(false));
        assert!(session.is_invalid());
        let seen = tokio::time::timeout(Duration::from_secs(1), until_not_premium(&session));
        assert!(seen.await.is_ok());
    }

    #[test]
    fn eco_lowers_the_quality_only_without_downloads() {
        assert_eq!(playback_kbps(320, false, false), 320);
        assert_eq!(playback_kbps(320, true, false), 160);
        assert_eq!(playback_kbps(96, true, false), 96);
        assert_eq!(playback_kbps(320, true, true), 320);
    }
}
