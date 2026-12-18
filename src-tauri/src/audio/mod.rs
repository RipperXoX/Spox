//! Local native Rust audio playback engine powered by librespot 0.8 (Rodio + Spotify Connect)
//! plus zero-rate-limit Spotify SpClient metadata/playlist access and 10-band Biquad EQ.

pub mod eq;

use crate::audio::eq::{EqConfig, EqSink, SharedEqState};
use crate::spotify::{
    AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, PagedTracks, PlaylistSummary,
    PodcastEpisode, PodcastShow, SearchResults, SpotifyUser, TrackItem,
};
use librespot_connect::{ConnectConfig, LoadRequest, LoadRequestOptions, PlayingTrack, Spirc};
use librespot_core::authentication::Credentials;
use librespot_core::cache::Cache;
use librespot_core::config::DeviceType;
use librespot_core::spotify_id::SpotifyId;
use librespot_core::{Session, SessionConfig, SpotifyUri};
use librespot_metadata::audio::{AudioItem, UniqueFields};
use librespot_metadata::{
    Album as MetaAlbum, Artist as MetaArtist, Episode as MetaEpisode, Metadata,
    Playlist as MetaPlaylist, Show as MetaShow, Track as MetaTrack,
};
use librespot_playback::audio_backend;
use librespot_playback::config::{AudioFormat, Bitrate, PlayerConfig};
use librespot_playback::mixer::{self, MixerConfig};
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
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use thiserror::Error;
use tokio::sync::{RwLock, Semaphore};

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
    pub shuffle: bool,
    pub repeat_mode: String,
    pub volume_percent: u8,
    pub position_ms: u32,
    pub current_track_uri: Option<String>,
    pub current_track: Option<TrackItem>,
    pub last_error: Option<String>,
}

impl Default for LocalEngineStatus {
    fn default() -> Self {
        Self {
            running: false,
            device_name: LOCAL_DEVICE_NAME.to_string(),
            is_playing: false,
            shuffle: false,
            repeat_mode: "off".to_string(),
            volume_percent: 70,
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
    spirc: Spirc,
    session: Session,
}

pub struct LocalAudioEngine {
    runtime: RwLock<Option<ActiveRuntime>>,
    status: Arc<RwLock<LocalEngineStatus>>,
    eq_state: Arc<SharedEqState>,
    liked_uris_cache: RwLock<Vec<String>>,
}

impl Default for LocalAudioEngine {
    fn default() -> Self {
        Self::new(EqConfig::default())
    }
}

impl LocalAudioEngine {
    pub fn new(initial_eq: EqConfig) -> Self {
        Self {
            runtime: RwLock::new(None),
            status: Arc::new(RwLock::new(LocalEngineStatus::default())),
            eq_state: Arc::new(SharedEqState::new(initial_eq)),
            liked_uris_cache: RwLock::new(Vec::new()),
        }
    }

    pub fn get_eq_config(&self) -> EqConfig {
        self.eq_state.get()
    }

    pub fn set_eq_config(&self, next: EqConfig) -> EqConfig {
        self.eq_state.update(next)
    }

    pub async fn status(&self) -> LocalEngineStatus {
        self.status.read().await.clone()
    }

    pub async fn is_running(&self) -> bool {
        self.runtime.read().await.is_some()
    }

    pub async fn session(&self) -> Option<Session> {
        self.runtime.read().await.as_ref().map(|rt| rt.session.clone())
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

        let eq_for_sink = Arc::clone(&self.eq_state);
        let player = Player::new(
            player_config,
            session.clone(),
            mixer.get_soft_volume(),
            move || Box::new(EqSink::new(sink_builder(None, audio_format), Arc::clone(&eq_for_sink))),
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

    /// Transfers active Spotify Connect playback (from phone or main Spotify app) directly to Spox.
    pub async fn transfer_here(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .transfer(None)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    /// Loads and starts playing a track or playlist directly via librespot (zero Web API rate limits).
    pub async fn load_and_play(
        &self,
        context_uri: Option<&str>,
        track_uri: Option<&str>,
    ) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;

        let request = match (context_uri, track_uri) {
            (Some(ctx), Some(track)) => LoadRequest::from_context_uri(
                ctx.to_string(),
                LoadRequestOptions {
                    start_playing: true,
                    playing_track: Some(PlayingTrack::Uri(track.to_string())),
                    ..LoadRequestOptions::default()
                },
            ),
            (Some(ctx), None) => LoadRequest::from_context_uri(
                ctx.to_string(),
                LoadRequestOptions {
                    start_playing: true,
                    ..LoadRequestOptions::default()
                },
            ),
            (None, Some(track)) => LoadRequest::from_tracks(
                vec![track.to_string()],
                LoadRequestOptions {
                    start_playing: true,
                    ..LoadRequestOptions::default()
                },
            ),
            (None, None) => {
                return rt
                    .spirc
                    .play()
                    .map_err(|e| AudioError::ControlFailed(e.to_string()));
            }
        };

        let _ = rt.spirc.activate();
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

    pub async fn invalidate_liked_cache(&self) {
        self.liked_uris_cache.write().await.clear();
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

        let (display_name, avatar_url) = match session
            .spclient()
            .get_user_profile(&username, None, None)
            .await
        {
            Ok(bytes) => {
                let parsed = serde_json::from_slice::<SpProfile>(&bytes).ok();
                let name = parsed
                    .as_ref()
                    .and_then(|p| p.name.clone())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| username.clone());
                let avatar = parsed.and_then(|p| p.image_url);
                (name, avatar)
            }
            Err(_) => (username.clone(), None),
        };

        Ok(SpotifyUser {
            id: username,
            display_name,
            email: None,
            product: Some("premium".to_string()),
            avatar_url,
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

        let raw = session
            .spclient()
            .get_rootlist(offset, Some(limit.clamp(1, 60)))
            .await
            .map_err(|e| e.to_string())?;

        let rootlist =
            SelectedListContent::parse_from_bytes(&raw).map_err(|e| e.to_string())?;

        let uris: Vec<SpotifyUri> = rootlist
            .contents
            .items
            .iter()
            .filter_map(|item| {
                let uri_str = item.uri();
                if !uri_str.starts_with("spotify:playlist:") {
                    return None;
                }
                SpotifyUri::from_uri(uri_str).ok()
            })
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
                                .min_by_key(|img| img.width)
                                .or_else(|| track.album.cover_group.iter().min_by_key(|img| img.width))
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

    /// Fetches tracks of a playlist with total count & pagination (zero 429).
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

        let spotify_id = SpotifyId::from_base62(playlist_id).map_err(|e| e.to_string())?;
        let playlist_uri = SpotifyUri::Playlist {
            id: spotify_id,
            user: None,
        };

        let pl = MetaPlaylist::get(&session, &playlist_uri)
            .await
            .map_err(|e| e.to_string())?;

        let all_uris: Vec<SpotifyUri> = pl
            .tracks()
            .filter(|u| matches!(u, SpotifyUri::Track { .. }))
            .cloned()
            .collect();
        let total = all_uris.len();
        let clamped_limit = limit.clamp(1, 100);
        let page_uris: Vec<SpotifyUri> = all_uris
            .into_iter()
            .skip(offset)
            .take(clamped_limit)
            .collect();
        let fetched_len = page_uris.len();
        let items = resolve_tracks_batch(&session, page_uris).await?;

        Ok(PagedTracks {
            items,
            total,
            offset,
            has_more: offset + fetched_len < total,
        })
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

        let all_uri_strings = {
            let existing = self.liked_uris_cache.read().await.clone();
            if !force_refresh && !existing.is_empty() {
                existing
            } else {
                let username = session.username();
                let uri = format!("spotify:user:{username}:collection");
                let ctx = session
                    .spclient()
                    .get_context(&uri)
                    .await
                    .map_err(|e| e.to_string())?;

                let mut collected: Vec<String> = Vec::new();
                for page in &ctx.pages {
                    if !page.tracks.is_empty() {
                        for t in &page.tracks {
                            let s = t.uri();
                            if s.starts_with("spotify:track:") {
                                collected.push(s.to_string());
                            }
                        }
                    } else if let Some(ref page_url) = page.page_url {
                        if !page_url.is_empty() {
                            if let Ok(bytes) = session.spclient().get_next_page(page_url).await {
                                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                                    if let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) {
                                        for t in arr {
                                            if let Some(s) = t.get("uri").and_then(|u| u.as_str()) {
                                                if s.starts_with("spotify:track:") {
                                                    collected.push(s.to_string());
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Follow next_page_url chain if present (up to 20 pages = thousands of liked tracks).
                let mut next_url = ctx
                    .pages
                    .last()
                    .and_then(|p| p.next_page_url.clone())
                    .filter(|s| !s.is_empty());
                let mut hops = 0usize;
                while let Some(url) = next_url {
                    if hops >= 20 {
                        break;
                    }
                    hops += 1;
                    let Ok(bytes) = session.spclient().get_next_page(&url).await else {
                        break;
                    };
                    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                        break;
                    };
                    if let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) {
                        for t in arr {
                            if let Some(s) = t.get("uri").and_then(|u| u.as_str()) {
                                if s.starts_with("spotify:track:") {
                                    collected.push(s.to_string());
                                }
                            }
                        }
                    }
                    next_url = json
                        .get("next_page_url")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);
                }

                *self.liked_uris_cache.write().await = collected.clone();
                collected
            }
        };

        let total = all_uri_strings.len();
        let clamped_limit = limit.clamp(1, 100);
        let page_uris: Vec<SpotifyUri> = all_uri_strings
            .into_iter()
            .skip(offset)
            .take(clamped_limit)
            .filter_map(|s| SpotifyUri::from_uri(&s).ok())
            .filter(|u| matches!(u, SpotifyUri::Track { .. }))
            .collect();
        let fetched_len = page_uris.len();
        let items = resolve_tracks_batch(&session, page_uris).await?;

        Ok(PagedTracks {
            items,
            total,
            offset,
            has_more: offset + fetched_len < total,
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

        // Primary: official librespot-supported `context-resolve/v1/spotify:search:<query+words>` (zero 429!)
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
                let raw_tracks = fetch_meta_tracks_batch(&session, track_uris).await;
                return Ok(build_search_results_from_meta_tracks(raw_tracks));
            }
        }

        // Secondary fallback: SpClient searchview endpoint.
        let encoded = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect::<String>();
        let endpoint = format!(
            "/searchview/km/v4/search/{encoded}?entityVersion=2&limit={limit}&imageSize=small&catalogue=premium&locale=tr"
        );

        let bytes = session
            .spclient()
            .request_as_json(&http::Method::GET, &endpoint, None, None)
            .await
            .map_err(|e| e.to_string())?;

        let json: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;

        Ok(parse_spclient_search(&json))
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

        let top_uris: Vec<SpotifyUri> = artist
            .top_tracks
            .iter()
            .flat_map(|ct| ct.tracks.iter())
            .take(10)
            .cloned()
            .collect();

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

    /// Fetches the user's followed podcast shows via internal SpClient Protobuf `/collection/v2/paging` (zero 429!).
    pub async fn fetch_spclient_saved_shows(&self, limit: usize) -> Result<Vec<PodcastShow>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let username = session.username();

        let mut req_bytes = Vec::with_capacity(64);
        encode_proto_string(&mut req_bytes, 1, &username);
        encode_proto_string(&mut req_bytes, 2, "show");
        encode_proto_int32(&mut req_bytes, 4, limit.clamp(1, 50) as i32);

        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::CONTENT_TYPE,
            http::header::HeaderValue::from_static("application/x-protobuf"),
        );
        headers.insert(
            http::header::ACCEPT,
            http::header::HeaderValue::from_static("application/x-protobuf"),
        );

        let bytes = session
            .spclient()
            .request(
                &http::Method::POST,
                "/collection/v2/paging",
                Some(headers),
                Some(&req_bytes),
            )
            .await
            .map_err(|e| e.to_string())?;

        let raw_uris = decode_collection_page_uris(&bytes);
        let mut seen = std::collections::HashSet::new();
        let show_uris: Vec<SpotifyUri> = raw_uris
            .into_iter()
            .filter_map(|uri_str| {
                let full_uri = if uri_str.starts_with("spotify:show:") {
                    uri_str
                } else if !uri_str.contains(':') {
                    format!("spotify:show:{uri_str}")
                } else {
                    return None;
                };
                if !seen.insert(full_uri.clone()) {
                    return None;
                }
                SpotifyUri::from_uri(&full_uri).ok()
            })
            .collect();

        if show_uris.is_empty() {
            return Ok(Vec::new());
        }

        Ok(fetch_shows_batch(&session, show_uris).await)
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
            if let Some(s) = resolved.remove(&key) {
                out.push(s);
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
            if let Some(ep) = resolved.remove(&key) {
                out.push(ep);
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
                                    .min_by_key(|img| img.width)
                                    .or_else(|| album.cover_group.iter().min_by_key(|img| img.width))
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
            if let Some(a) = resolved.remove(&key) {
                ordered.push(a);
            }
        }
    }
    ordered
}

/// Ultra-fast batched track metadata fetcher using Spotify's `extended-metadata` endpoint.
/// Resolves 50 tracks in ONE single protobuf HTTP request (~100ms, zero burst-drop!).
async fn fetch_meta_tracks_batch(session: &Session, uris: Vec<SpotifyUri>) -> Vec<MetaTrack> {
    if uris.is_empty() {
        return Vec::new();
    }

    let mut resolved_map: std::collections::HashMap<String, MetaTrack> =
        std::collections::HashMap::with_capacity(uris.len());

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

        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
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
    }

    // Preserve exact playlist/collection ordering; fall back individually only for rare missing entries.
    let mut ordered = Vec::with_capacity(uris.len());
    for uri in uris {
        let Ok(key) = uri.to_uri() else { continue };
        if let Some(track) = resolved_map.remove(&key) {
            ordered.push(track);
        } else if let Ok(track) = MetaTrack::get(session, &uri).await {
            ordered.push(track);
        }
    }
    ordered
}

async fn resolve_tracks_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Result<Vec<TrackItem>, String> {
    let raw = fetch_meta_tracks_batch(session, uris).await;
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
                    .min_by_key(|img| img.width)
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
                .min_by_key(|img| img.width)
                .or_else(|| t.album.cover_group.iter().min_by_key(|img| img.width))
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
                    let artists = item
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    let artist_uris = item
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.get("uri").and_then(|n| n.as_str()).map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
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

    let playlists = results
        .pointer("/playlists/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let owner_name = item
                        .get("author")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Spotify")
                        .to_string();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    Some(PlaylistSummary {
                        id,
                        uri,
                        name,
                        description: String::new(),
                        owner_name,
                        track_count: 0,
                        image_url,
                        mosaic_urls: Vec::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    SearchResults {
        tracks,
        playlists,
        artists,
        albums,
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
        .min_by_key(|img| img.width)
        .or_else(|| track.album.cover_group.iter().min_by_key(|img| img.width))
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
        .min_by_key(|c| c.width)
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
        PlayerEvent::TrackChanged { audio_item } => {
            let track = audio_item_to_track_item(&audio_item);
            let mut st = status.write().await;
            st.current_track_uri = Some(track.uri.clone());
            st.current_track = Some(track);
            st.position_ms = 0;
            Some("track_changed")
        }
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
        1 => {
            if *pos + 8 <= bytes.len() {
                *pos += 8;
                true
            } else {
                false
            }
        }
        2 => {
            if let Some(len) = read_proto_varint(bytes, pos) {
                let len = len as usize;
                if *pos + len <= bytes.len() {
                    *pos += len;
                    return true;
                }
            }
            false
        }
        5 if *pos + 4 <= bytes.len() => {
            *pos += 4;
            true
        }
        _ => false,
    }
}

/// Decodes `spotify.collection.proto.v2.PageResponse` extracting non-removed `CollectionItem.uri` values.
fn decode_collection_page_uris(bytes: &[u8]) -> Vec<String> {
    let mut uris = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(tag) = read_proto_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        if field_num == 1 && wire_type == 2 {
            let Some(len) = read_proto_varint(bytes, &mut pos) else {
                break;
            };
            let len = len as usize;
            if pos + len > bytes.len() {
                break;
            }
            let item_bytes = &bytes[pos..pos + len];
            pos += len;
            if let Some(uri) = decode_collection_item_uri(item_bytes) {
                uris.push(uri);
            }
        } else if !skip_proto_field(bytes, &mut pos, wire_type) {
            break;
        }
    }
    uris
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
                let len = read_proto_varint(bytes, &mut pos)? as usize;
                if pos + len > bytes.len() {
                    return None;
                }
                if let Ok(s) = std::str::from_utf8(&bytes[pos..pos + len]) {
                    uri = Some(s.to_string());
                }
                pos += len;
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
