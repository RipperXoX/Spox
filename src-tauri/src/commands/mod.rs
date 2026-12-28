use tauri::Emitter;
use crate::audio::mixes::MixGroup;
use crate::audio::eq::{AudioLevels, EqConfig};
use crate::audio::links::LinkTarget;
use crate::audio::playlist_edit::SongAt;
use crate::audio::people::{is_named, merge_people, person_matches};
use crate::audio::reconnect::ResumePoint;
use crate::audio::{SLEEP_EVENT_NAME, AudioError, LocalAudioEngine, LocalEngineStatus};
use crate::auth::{AuthManager, AuthStatus};
use crate::cache::history::{self, Play, PlayedBy};
use crate::cache::{CacheStats, CacheStore, SETTING_SPOTIFY_CLIENT_ID};
use crate::extras::discord::{DiscordRpcManager, SETTING_DISCORD_RPC};
use crate::extras::obs_link::{self, LinkResult};
use crate::extras::obs::{ObsNowPlaying, ObsOverlayManager, ObsOverlayStatus, SETTING_OBS_ENABLED, SETTING_OBS_OPTIONS};
use crate::extras::lyrics::{LyricsFinder, LyricsResult, Song};
use crate::extras::{self, CoverTint};
use crate::soloist::settings::SoloistSettings;
use crate::soloist::{Soloist, SoloistStatus};
use crate::spotify::{
    AlbumDetail, ArtistDetail, ArtistSummary, FriendActivityItem, HistoryEntry,
    ListeningActivity, NotificationItem, PagedTracks, PlaybackState, PlaylistSummary,
    PodcastEpisode, PodcastShow, ProfilePerson, QueueState, SearchResults, SpotifyClient, SpotifyDevice,
    SpotifyUser, TrackItem, UserProfileView,
};
use crate::system::shortcuts::{
    self, apply_global_shortcuts, GlobalShortcutsConfig, GlobalShortcutsState,
    SETTING_GLOBAL_SHORTCUTS,
};
use crate::system::sleep_timer::SleepTimer;
use crate::system::{self, ResourceUsage, SystemManager, SETTING_ECO_TRAY};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::UpdaterExt;

const SETTING_EQ_CONFIG: &str = "eq_config_v1";
const SETTING_AUDIO_BITRATE: &str = "audio_bitrate_kbps_v1";
const SETTING_FADE_SECONDS: &str = "fade_seconds";
const RECONNECTING_MESSAGE: &str = "Spotify bağlantısı yeniden kuruluyor, birazdan tekrar dene.";

pub struct AppState {
    pub http: reqwest::Client,
    pub auth: Arc<AuthManager>,
    pub cache: Arc<CacheStore>,
    pub spotify: Arc<SpotifyClient>,
    pub audio: Arc<LocalAudioEngine>,
    pub system: Arc<SystemManager>,
    pub discord: Arc<DiscordRpcManager>,
    pub obs: Arc<ObsOverlayManager>,
    pub twitch: crate::extras::twitch::TwitchChat,
    pub lastfm: crate::extras::lastfm::Lastfm,
    pub kick: crate::extras::kick::Kick,
    pub requests: crate::extras::requests::SongRequests,
    pub soloist: Arc<Soloist>,
    sleep_timer: SleepTimer,
    discord_paused: AtomicBool,
    /// One batch of downloads runs at a time; the next one waits here.
    download_queue: tokio::sync::Mutex<()>,
    /// Changes when the user stops the downloads.
    download_stop: tokio::sync::watch::Sender<u64>,
}

impl AppState {
    pub fn lyrics(&self) -> LyricsFinder {
        LyricsFinder {
            http: self.http.clone(),
            cache: Arc::clone(&self.cache),
            audio: Arc::clone(&self.audio),
        }
    }

    pub fn initialize() -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("Spox/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(8))
            .timeout(std::time::Duration::from_secs(20))
            .pool_max_idle_per_host(6)
            .build()
            .map_err(|e| e.to_string())?;

        let cache = Arc::new(CacheStore::open_default().map_err(|e| e.to_string())?);
        crate::i18n::use_saved(&cache);
        let auth = Arc::new(AuthManager::new(http.clone()));
        let spotify = Arc::new(SpotifyClient::new(
            http.clone(),
            Arc::clone(&auth),
            Arc::clone(&cache),
        ));
        let initial_eq = cache
            .get_setting(SETTING_EQ_CONFIG)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<EqConfig>(&raw).ok())
            .unwrap_or_default();
        let initial_bitrate = cache
            .get_setting(SETTING_AUDIO_BITRATE)
            .ok()
            .flatten()
            .and_then(|raw| raw.parse::<u16>().ok())
            .unwrap_or(320);
        let audio = Arc::new(LocalAudioEngine::new(
            http.clone(),
            initial_eq,
            initial_bitrate,
            Some(Arc::clone(&cache)),
        ));
        let fade_seconds = cache.get_setting(SETTING_FADE_SECONDS).ok().flatten();
        audio.set_fade_seconds(fade_seconds.and_then(|raw| raw.parse().ok()).unwrap_or(0));
        let eco_tray_initial = cache
            .get_setting(SETTING_ECO_TRAY)
            .ok()
            .flatten()
            .map(|v| v != "false")
            .unwrap_or(true);
        let system = Arc::new(SystemManager::new(eco_tray_initial));
        let discord_initial = cache
            .get_setting(SETTING_DISCORD_RPC)
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(false);
        let discord = Arc::new(DiscordRpcManager::new(discord_initial));
        let obs_initial = cache
            .get_setting(SETTING_OBS_ENABLED)
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(false);
        let obs_options = cache.get_setting(SETTING_OBS_OPTIONS).ok().flatten().unwrap_or_default();
        let obs = Arc::new(ObsOverlayManager::new(obs_initial, obs_options));
        let twitch = crate::extras::twitch::TwitchChat::new(crate::extras::twitch::saved_settings(&cache));
        let kick = crate::extras::kick::Kick::new(&cache);
        let soloist_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("Spox")
            .join("soloist");

        Ok(Self {
            http,
            auth,
            cache,
            spotify,
            audio,
            system,
            discord,
            obs,
            twitch,
            lastfm: Default::default(),
            kick,
            requests: Default::default(),
            soloist: Arc::new(Soloist::new(soloist_dir)),
            sleep_timer: SleepTimer::default(),
            discord_paused: AtomicBool::new(false),
            download_queue: tokio::sync::Mutex::new(()),
            download_stop: tokio::sync::watch::Sender::new(0),
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemHealth {
    pub app_name: String,
    pub version: String,
    pub audio_engine: String,
    pub eco_tray_enabled: bool,
    pub on_battery: bool,
}

#[tauri::command]
pub async fn get_system_health(state: State<'_, AppState>) -> Result<SystemHealth, String> {
    let local_running = state.audio.is_running().await;
    Ok(SystemHealth {
        app_name: "Spox".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        audio_engine: if local_running {
            "librespot 0.8 (Yerel Aktif)".to_string()
        } else {
            "librespot 0.8 + Spotify Connect".to_string()
        },
        eco_tray_enabled: state.system.is_eco_tray_enabled(),
        on_battery: system::is_on_battery(),
    })
}

#[tauri::command]
pub fn set_eco_tray_enabled(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.system.set_eco_tray_enabled(enabled);
    state
        .cache
        .set_setting(SETTING_ECO_TRAY, if enabled { "true" } else { "false" })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn toggle_mini_player(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        system::toggle_mini_player(&app).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_main_window(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        system::open_or_focus_main_window(&app).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Güncelleyici başlatılamadı: {e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("Güncelleme kontrolü başarısız: {e}"))?;

    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        notes: u.body.clone(),
    }))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Güncelleyici başlatılamadı: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Güncelleme kontrolü başarısız: {e}"))?
    else {
        return Ok(false);
    };

    let downloaded = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let dl_for_cb = std::sync::Arc::clone(&downloaded);
    let app_for_dl = app.clone();
    let app_for_fin = app.clone();

    let _ = app.emit(
        "spox://update-progress",
        serde_json::json!({ "downloaded": 0u64, "total": Option::<u64>::None, "stage": "downloading" }),
    );

    update
        .download_and_install(
            move |chunk_len, content_len| {
                let acc = dl_for_cb
                    .fetch_add(chunk_len as u64, std::sync::atomic::Ordering::Relaxed)
                    + chunk_len as u64;
                let _ = app_for_dl.emit(
                    "spox://update-progress",
                    serde_json::json!({
                        "downloaded": acc,
                        "total": content_len,
                        "stage": "downloading"
                    }),
                );
            },
            move || {
                let _ = app_for_fin.emit(
                    "spox://update-progress",
                    serde_json::json!({
                        "downloaded": 100u64,
                        "total": Some(100u64),
                        "stage": "installing"
                    }),
                );
            },
        )
        .await
        .map_err(|e| format!("Güncelleme kurulamadı: {e}"))?;

    // Cleanly stop audio & Discord RPC before restarting into the new version.
    state.system.mark_quitting();
    let discord = Arc::clone(&state.discord);
    let _ = tauri::async_runtime::spawn_blocking(move || discord.disconnect()).await;
    state.audio.shutdown().await;

    app.restart();
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    let allowed = trimmed.starts_with("https://")
        || trimmed.starts_with("http://127.0.0.1:17492/");
    if !allowed {
        return Err("Yalnızca güvenli HTTPS veya yerel OBS önizleme bağlantıları açılabilir.".to_string());
    }
    open::that(trimmed).map_err(|e| format!("Tarayıcı açılamadı: {e}"))
}

/// Opens the settings of the Spotify app, the only place where the account's privacy switches
/// can be changed: Spotify's website does not have them.
#[tauri::command]
pub fn open_spotify_settings() -> Result<(), String> {
    open::that("spotify:app:preferences")
        .map_err(|_| "Spotify uygulaması bu bilgisayarda bulunamadı.".to_string())
}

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

    if state.discord.is_enabled() {
        let discord = Arc::clone(&state.discord);
        let seq = discord.next_seq();
        tauri::async_runtime::spawn_blocking(move || {
            discord.update_presence_ordered(
                seq,
                title.as_deref(),
                artist.as_deref(),
                album.as_deref(),
                cover_url.as_deref(),
                position_ms,
                duration_ms,
                is_playing,
            );
        });
    }
}

#[tauri::command]
pub fn get_eq_config(state: State<'_, AppState>) -> EqConfig {
    state.audio.get_eq_config()
}

#[tauri::command]
pub fn set_eq_config(state: State<'_, AppState>, config: EqConfig) -> Result<EqConfig, String> {
    let saved = state.audio.set_eq_config(config);
    let raw = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    state
        .cache
        .set_setting(SETTING_EQ_CONFIG, &raw)
        .map_err(|e| e.to_string())?;
    Ok(saved)
}

#[tauri::command]
pub fn get_discord_rpc_enabled(state: State<'_, AppState>) -> bool {
    matches!(state.cache.get_setting(SETTING_DISCORD_RPC), Ok(Some(v)) if v == "true")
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
pub async fn set_discord_rpc_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    state
        .cache
        .set_setting(SETTING_DISCORD_RPC, if enabled { "true" } else { "false" })
        .map_err(|e| e.to_string())?;
    apply_discord_rpc(&state).await;
    Ok(())
}

/// Eco pauses Discord without changing what the user chose.
#[tauri::command]
pub async fn set_discord_rpc_paused(
    state: State<'_, AppState>,
    paused: bool,
) -> Result<(), String> {
    if state.discord_paused.swap(paused, Ordering::AcqRel) != paused {
        apply_discord_rpc(&state).await;
    }
    Ok(())
}

async fn apply_discord_rpc(state: &State<'_, AppState>) {
    let enabled =
        get_discord_rpc_enabled(state.clone()) && !state.discord_paused.load(Ordering::Acquire);
    let discord = Arc::clone(&state.discord);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        discord.set_enabled(enabled);
    })
    .await;

    // If enabling while music is already playing locally, push presence right away.
    if enabled {
        let local = state.audio.status().await;
        if local.is_playing {
            if let Some(track) = local.current_track {
                let discord = Arc::clone(&state.discord);
                let seq = discord.next_seq();
                let artist = track.artists.join(", ");
                let pos_ms = u64::from(local.position_ms);
                let dur_ms = track.duration_ms;
                tauri::async_runtime::spawn_blocking(move || {
                    discord.update_presence_ordered(
                        seq,
                        Some(&track.name),
                        Some(&artist),
                        Some(&track.album_name),
                        track.album_image_url.as_deref(),
                        Some(pos_ms),
                        Some(dur_ms),
                        true,
                    );
                });
            }
        }
    }
}

#[tauri::command]
pub async fn get_saved_shows(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PodcastShow>, String> {
    let lim = limit.unwrap_or(30).clamp(1, 50);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("shows_v2:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<PodcastShow>>(&cache_key) {
            return Ok(cached);
        }
    }

    // Prefer internal SpClient / Login5 shows lookup, falling back to SpotifyClient if needed.
    if state.audio.is_running().await {
        if let Ok(shows) = state
            .audio
            .fetch_spclient_saved_shows(lim as usize, off as usize)
            .await
        {
            let _ = state.cache.set_cached_json(&cache_key, &shows, 600);
            return Ok(shows);
        }
    }

    state
        .spotify
        .get_saved_shows(lim, off, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_show_episodes(
    state: State<'_, AppState>,
    show_id: String,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PodcastEpisode>, String> {
    let lim = limit.unwrap_or(30).clamp(1, 40);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("show_episodes_v2:{show_id}:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<PodcastEpisode>>(&cache_key) {
            if !cached.is_empty() {
                return Ok(cached);
            }
        }
    }

    // Prefer internal SpClient Show::get + batched EPISODE_V4 (zero 429!).
    if state.audio.is_running().await {
        let eps = state
            .audio
            .fetch_spclient_show_episodes(&show_id, lim as usize, off as usize)
            .await
            .map_err(|e| format!("Podcast bölümleri yüklenemedi: {e}"))?;
        if !eps.is_empty() {
            let _ = state.cache.set_cached_json(&cache_key, &eps, 600);
        }
        return Ok(eps);
    }

    state
        .spotify
        .get_show_episodes(&show_id, lim, off, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_artist_detail(
    state: State<'_, AppState>,
    artist_id: String,
    force_refresh: Option<bool>,
) -> Result<ArtistDetail, String> {
    let force = force_refresh.unwrap_or(false);
    let clean_id = artist_id.rsplit(':').next().unwrap_or(&artist_id);
    let cache_key = format!("artist_v2:{clean_id}");
    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<ArtistDetail>(&cache_key) {
            return Ok(cached);
        }
    }
    let detail = state.audio.fetch_spclient_artist(clean_id).await?;
    let _ = state.cache.set_cached_json(&cache_key, &detail, 1800);
    Ok(detail)
}

/// "This Is …" and the other playlists on the page of the artist.
#[tauri::command]
pub async fn get_artist_playlists(
    state: State<'_, AppState>,
    artist_id: String,
) -> Result<Vec<PlaylistSummary>, String> {
    let id = artist_id.rsplit(':').next().unwrap_or(&artist_id);
    let cache_key = format!("artist_playlists_v1:{id}");
    if let Ok(Some(cached)) = state.cache.get_cached_json(&cache_key) {
        return Ok(cached);
    }
    let playlists = state.audio.fetch_artist_playlists(id).await?;
    let _ = state.cache.set_cached_json(&cache_key, &playlists, 6 * 3600);
    Ok(playlists)
}

#[tauri::command]
pub async fn get_liked_tracks_of_artist(
    state: State<'_, AppState>,
    artist_id: String,
) -> Result<Vec<TrackItem>, String> {
    state.audio.fetch_liked_of_artist(artist_id.rsplit(':').next().unwrap_or(&artist_id)).await
}

#[tauri::command]
pub async fn get_album_detail(
    state: State<'_, AppState>,
    album_id: String,
    force_refresh: Option<bool>,
) -> Result<AlbumDetail, String> {
    let force = force_refresh.unwrap_or(false);
    let clean_id = album_id.rsplit(':').next().unwrap_or(&album_id);
    let cache_key = format!("album_v1:{clean_id}");
    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<AlbumDetail>(&cache_key) {
            return Ok(cached);
        }
    }
    let detail = state.audio.fetch_spclient_album(clean_id).await?;
    let _ = state.cache.set_cached_json(&cache_key, &detail, 1800);
    Ok(detail)
}

/// `playing` is the song on screen.
#[tauri::command]
pub async fn get_queue(
    state: State<'_, AppState>,
    playing: Option<String>,
) -> Result<QueueState, String> {
    state.audio.fetch_queue(playing.as_deref()).await
}

#[tauri::command]
pub async fn set_shuffle(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    if state.audio.is_active_playback().await && state.audio.set_shuffle(enabled).await.is_ok() {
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
    if state.audio.is_active_playback().await && state.audio.set_repeat(&mode).await.is_ok() {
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

/// Likes the songs, or takes the like back.
#[tauri::command]
pub async fn set_tracks_liked(
    state: State<'_, AppState>,
    track_ids: Vec<String>,
    liked: bool,
) -> Result<(), String> {
    if let Err(direct) = state.audio.set_tracks_liked(&track_ids, liked).await {
        log::warn!("like: {direct}");
        for id in &track_ids {
            let done = if liked {
                state.spotify.save_track(id).await
            } else {
                state.spotify.remove_saved_track(id).await
            };
            done.map_err(|e| e.to_string())?;
        }
        state.audio.invalidate_liked_cache().await;
    }
    let _ = state.cache.delete_by_prefix("liked_v4:");
    let _ = state.cache.delete_by_prefix("liked:");
    Ok(())
}

fn forget_playlist_songs(state: &AppState, playlist_id: &str) {
    for prefix in [
        format!("playlist_tracks_v5:{playlist_id}:"),
        format!("playlist_tracks:{playlist_id}:"),
        "playlists_v2:".to_string(),
        "playlists:".to_string(),
    ] {
        let _ = state.cache.delete_by_prefix(&prefix);
    }
}

/// Returns false when the song is in the list already and `allow_repeat` is not set. `position`
/// puts it at a place in the whole list instead of at the end.
/// Returns the songs that were added. Without `allow_repeat` those already in the list are left out.
#[tauri::command]
pub async fn add_tracks_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_uris: Vec<String>,
    allow_repeat: bool,
) -> Result<Vec<String>, String> {
    let added = state
        .audio
        .add_playlist_tracks(&playlist_id, track_uris.clone(), allow_repeat)
        .await;
    let added = match added {
        Ok(added) => added,
        Err(direct) => {
            log::warn!("add to playlist: {direct}");
            // Spotify's Web API takes a hundred at a time.
            for uris in track_uris.chunks(100) {
                state
                    .spotify
                    .add_tracks_to_playlist(&playlist_id, uris)
                    .await
                    .map_err(|_| format!("Şarkı listeye eklenemedi: {direct}"))?;
            }
            track_uris
        }
    };
    forget_playlist_songs(&state, &playlist_id);
    Ok(added)
}

/// Returns the places the songs had in the whole list, for `put_back_playlist_tracks`.
#[tauri::command]
pub async fn remove_tracks_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    songs: Vec<SongAt>,
) -> Result<Vec<usize>, String> {
    let places = state.audio.remove_playlist_tracks(&playlist_id, &songs).await?;
    forget_playlist_songs(&state, &playlist_id);
    Ok(places)
}

#[tauri::command]
pub async fn put_back_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    songs: Vec<SongAt>,
) -> Result<(), String> {
    state.audio.put_back_playlist_tracks(&playlist_id, songs).await?;
    forget_playlist_songs(&state, &playlist_id);
    Ok(())
}

#[tauri::command]
pub async fn create_playlist(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    is_public: Option<bool>,
) -> Result<PlaylistSummary, String> {
    new_playlist(&state, &name, description.as_deref().unwrap_or(""), is_public).await
}

pub async fn new_playlist(
    state: &AppState,
    name: &str,
    desc: &str,
    is_public: Option<bool>,
) -> Result<PlaylistSummary, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Çalma listesi adı boş olamaz".to_string());
    }
    let created = match state.audio.spclient_create_playlist(trimmed, desc).await {
        Ok(pl) => {
            if let Some(pub_flag) = is_public {
                // Best-effort visibility sync without blocking creation on Web API rate limits
                let _ = state
                    .spotify
                    .update_playlist_details(&pl.id, trimmed, desc, Some(pub_flag))
                    .await;
            }
            pl
        }
        Err(_) => {
            let user_id = if let Some(sess) = state.audio.session().await {
                sess.username()
            } else {
                "me".to_string()
            };
            state
                .spotify
                .create_playlist(&user_id, trimmed, desc, is_public.unwrap_or(false))
                .await
                .map_err(|e| e.to_string())?
        }
    };
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(created)
}

#[tauri::command]
pub async fn update_playlist_details(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
    description: Option<String>,
    is_public: Option<bool>,
) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Çalma listesi adı boş olamaz".to_string());
    }
    let desc = description.as_deref().unwrap_or("");
    if state
        .audio
        .spclient_update_playlist_details(&playlist_id, trimmed, desc)
        .await
        .is_ok()
    {
        if is_public.is_some() {
            let shared = state
                .spotify
                .update_playlist_details(&playlist_id, trimmed, desc, is_public)
                .await;
            if let Err(e) = shared {
                log::warn!("playlist visibility: {e}");
                let _ = state.cache.delete_by_prefix("playlists_v2:");
                return Err("Ad ve açıklama kaydedildi, ama Spotify gizlilik ayarını değiştirmedi. Biraz sonra yeniden dene.".to_string());
            }
        }
    } else {
        state
            .spotify
            .update_playlist_details(&playlist_id, trimmed, desc, is_public)
            .await
            .map_err(|e| e.to_string())?;
    }
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

#[tauri::command]
pub async fn upload_playlist_cover(
    state: State<'_, AppState>,
    playlist_id: String,
    image_base64: String,
) -> Result<Option<String>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use image::codecs::jpeg::JpegEncoder;

    let jpeg_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let raw_b64 = image_base64
            .split_once(',')
            .map(|(_, data)| data)
            .unwrap_or(&image_base64)
            .trim();
        let decoded = STANDARD
            .decode(raw_b64.as_bytes())
            .map_err(|_| "Görsel verisi okunamadı.".to_string())?;

        let img = image::load_from_memory(&decoded)
            .map_err(|_| "Desteklenmeyen görsel formatı (JPG veya PNG seçin).".to_string())?;

        // Center-crop to square and resize to 512x512 so it always stays well under Spotify's 256 KB limit.
        let (w, h) = (img.width(), img.height());
        let side = w.min(h);
        let cropped = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
        let resized = cropped.resize_exact(512, 512, image::imageops::FilterType::Lanczos3);
        let rgb = resized.to_rgb8();

        let mut jpeg_bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, 84);
        encoder
            .encode_image(&rgb)
            .map_err(|e| format!("JPEG dönüştürme hatası: {e}"))?;

        if jpeg_bytes.len() > 250_000 {
            jpeg_bytes.clear();
            let mut encoder_low = JpegEncoder::new_with_quality(&mut jpeg_bytes, 68);
            encoder_low
                .encode_image(&rgb)
                .map_err(|e| format!("JPEG sıkıştırma hatası: {e}"))?;
        }
        Ok(jpeg_bytes)
    })
    .await
    .map_err(|e| e.to_string())??;

    let cover = match state
        .audio
        .spclient_upload_playlist_cover(&playlist_id, &jpeg_bytes)
        .await
    {
        Ok(url) => Some(url),
        Err(direct) => {
            log::warn!("playlist cover: {direct}");
            // This way does not tell the new address.
            state
                .spotify
                .upload_playlist_cover_jpeg(&playlist_id, &STANDARD.encode(&jpeg_bytes))
                .await
                .map_err(|_| format!("Kapak kaydedilemedi: {direct}"))?;
            None
        }
    };

    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(cover)
}

#[tauri::command]
pub async fn remove_playlist_cover(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<(), String> {
    state.audio.spclient_remove_playlist_cover(&playlist_id).await?;
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

/// `image_base64` is the JPEG data URL the interface has already cropped to a square.
#[tauri::command]
pub async fn set_profile_photo(
    state: State<'_, AppState>,
    image_base64: String,
) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let encoded = image_base64.split_once(',').map_or(image_base64.as_str(), |(_, data)| data);
    let jpeg_bytes = STANDARD
        .decode(encoded.trim())
        .map_err(|_| "Görsel verisi okunamadı.".to_string())?;
    if !jpeg_bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err("Görsel JPEG değil.".to_string());
    }
    state.audio.spclient_set_profile_image(&jpeg_bytes).await?;
    forget_own_profile(&state);
    Ok(())
}

#[tauri::command]
pub async fn remove_profile_photo(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.spclient_remove_profile_image().await?;
    forget_own_profile(&state);
    Ok(())
}

fn forget_own_profile(state: &AppState) {
    for prefix in ["user_profile_view_v1", "user:me"] {
        let _ = state.cache.delete_by_prefix(prefix);
    }
}

/// Shows what a pasted Spotify link points to.
#[tauri::command]
pub async fn resolve_spotify_link(
    state: State<'_, AppState>,
    link: String,
) -> Result<LinkTarget, String> {
    state.audio.wait_until_running(SESSION_WAIT).await;
    state.audio.resolve_link(&link).await
}

/// Finds people by name or account id.
#[tauri::command]
pub async fn search_profiles(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<ProfilePerson>, String> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let cache_key = format!("people_v3:{}", query.to_lowercase());
    if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<ProfilePerson>>(&cache_key) {
        return Ok(cached);
    }

    state.audio.wait_until_running(SESSION_WAIT).await;
    // Spotify's search misses people at times, so known people and an exact account id count too.
    let exact = async {
        if query.contains(char::is_whitespace) {
            return Vec::new();
        }
        match state.audio.fetch_spclient_profile_for(Some(query)).await {
            Ok(profile) => vec![ProfilePerson {
                uri: format!("spotify:user:{query}"),
                name: profile.name,
                image_url: profile.image_url,
                is_artist: false,
            }],
            Err(_) => Vec::new(),
        }
    };
    let known = async {
        let own = get_user_profile_view(state.clone(), None, None).await;
        own.map_or_else(
            |_| Vec::new(),
            |own| {
                own.following
                    .into_iter()
                    .chain(own.followers)
                    .filter(|person| person_matches(person, query))
                    .collect()
            },
        )
    };
    let (known, exact, found) = tokio::join!(known, exact, state.audio.search_people(query));
    let search_error = found.as_ref().err().cloned();
    let mut people = merge_people([known, exact, found.unwrap_or_default()]);
    // The one who is called exactly so comes before the ones with a longer name.
    people.sort_by_key(|person| !is_named(person, query));
    match search_error {
        Some(e) => {
            log::warn!("people search failed: {e}");
            if people.is_empty() {
                return Err("Profil araması şu anda yanıt vermiyor. Kişinin profil bağlantısını yapıştırabilirsin.".to_string());
            }
        }
        None if people.is_empty() => {}
        None => {
            let _ = state.cache.set_cached_json(&cache_key, &people, 300);
        }
    }
    Ok(people)
}

#[tauri::command]
pub async fn set_playlist_collaborative(
    state: State<'_, AppState>,
    playlist_id: String,
    collaborative: bool,
) -> Result<(), String> {
    state
        .audio
        .spclient_set_playlist_collaborative(&playlist_id, collaborative)
        .await?;
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

/// Moves the songs next to `target`: behind it when they go down, else before it.
#[tauri::command]
pub async fn move_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    songs: Vec<SongAt>,
    target: SongAt,
    down: bool,
) -> Result<(), String> {
    let moved = state.audio.move_playlist_tracks(&playlist_id, &songs, &target, down).await;
    forget_playlist_songs(&state, &playlist_id);
    moved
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

async fn pause_for_sleep(app: AppHandle) {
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
pub async fn get_notifications(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<Vec<NotificationItem>, String> {
    let cache_key = "notifications_v2:latest";
    if !force_refresh.unwrap_or(false) {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<NotificationItem>>(cache_key) {
            return Ok(cached);
        }
    }
    state.audio.wait_until_running(SESSION_WAIT).await;
    let items = state.audio.fetch_whats_new().await?;
    if !items.is_empty() {
        let _ = state.cache.set_cached_json(cache_key, &items, 1800);
    }
    Ok(items)
}

#[tauri::command]
pub async fn get_people_news(
    state: State<'_, AppState>,
    lists: Vec<crate::audio::social::WatchedList>,
) -> Result<Vec<crate::audio::social::PersonNews>, String> {
    state.audio.wait_until_running(SESSION_WAIT).await;
    state.audio.people_news(lists).await
}

#[tauri::command]
pub async fn get_playlist_people(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<Vec<crate::spotify::ProfilePerson>, String> {
    state.audio.playlist_people(&playlist_id).await
}

#[tauri::command]
pub fn get_diagnostic_logs() -> Vec<String> {
    crate::audio::get_diagnostic_logs()
}

#[tauri::command]
pub fn clear_diagnostic_logs() {
    crate::audio::clear_diagnostic_logs();
}

#[tauri::command]
pub fn get_global_shortcuts(app: AppHandle, state: State<'_, AppState>) -> GlobalShortcutsState {
    let config = state
        .cache
        .get_setting(SETTING_GLOBAL_SHORTCUTS)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<GlobalShortcutsConfig>(&raw).ok())
        .unwrap_or_default();
    GlobalShortcutsState::of(&app, config)
}

#[tauri::command]
pub fn set_global_shortcuts(
    app: AppHandle,
    state: State<'_, AppState>,
    config: GlobalShortcutsConfig,
) -> Result<GlobalShortcutsState, String> {
    shortcuts::check(&config)?;
    let json = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    state
        .cache
        .set_setting(SETTING_GLOBAL_SHORTCUTS, &json)
        .map_err(|e| e.to_string())?;
    apply_global_shortcuts(&app, &config);
    Ok(GlobalShortcutsState::of(&app, config))
}

#[tauri::command]
pub async fn get_local_engine_status(
    state: State<'_, AppState>,
) -> Result<LocalEngineStatus, String> {
    Ok(state.audio.status().await)
}

#[tauri::command]
pub async fn start_local_engine(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalEngineStatus, String> {
    state
        .audio
        .ensure_running(&state.auth, &app)
        .await
        .map_err(|e| e.to_string())
}

/// Called when the internet comes back or the user asks to try again.
#[tauri::command]
pub async fn retry_connection(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.retry_now().await;
    Ok(())
}

#[tauri::command]
pub async fn stop_local_engine(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.shutdown().await;
    Ok(())
}

#[tauri::command]
pub async fn activate_local_engine(state: State<'_, AppState>) -> Result<(), String> {
    state
        .audio
        .transfer_here()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn seek_local(state: State<'_, AppState>, position_ms: u32) -> Result<(), String> {
    if state.audio.is_active_playback().await {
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
pub async fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    let client_id = state
        .cache
        .get_setting(SETTING_SPOTIFY_CLIENT_ID)
        .map_err(|e| e.to_string())?;
    Ok(state.auth.status(client_id).await)
}

#[tauri::command]
pub fn save_spotify_client_id(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<(), String> {
    state
        .cache
        .set_setting(SETTING_SPOTIFY_CLIENT_ID, client_id.trim())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_spotify(
    app: AppHandle,
    state: State<'_, AppState>,
    _client_id: Option<String>,
) -> Result<SpotifyUser, String> {
    let _ = state.cache.set_setting(SETTING_SPOTIFY_CLIENT_ID, "");

    state
        .auth
        .start_pkce_login(None)
        .await
        .map_err(|e| e.to_string())?;

    // Shut down any previous account's audio session & clear metadata cache before starting fresh.
    state.audio.shutdown().await;
    let _ = state.cache.clear_responses();

    // Start local librespot engine automatically (non-fatal if account is not Premium).
    let _ = state.audio.ensure_running(&state.auth, &app).await;

    // Prefer internal SpClient profile (zero Web API rate limit), fall back to Web API.
    if let Ok(user) = state.audio.fetch_spclient_user().await {
        let _ = state.cache.set_cached_json("user:me", &user, 1800);
        return Ok(user);
    }

    let user = match state.spotify.get_current_user(true).await {
        Ok(u) => u,
        Err(_) => SpotifyUser {
            id: "me".to_string(),
            display_name: "Spotify Kullanıcısı".to_string(),
            email: None,
            product: None,
            avatar_url: None,
        },
    };
    Ok(user)
}

#[tauri::command]
pub async fn logout_spotify(state: State<'_, AppState>) -> Result<(), String> {
    state.sleep_timer.stop();
    state.audio.shutdown().await;
    state.soloist.stop().await;
    state.system.update_os_media(None, None, None, None, None, false);
    let discord = Arc::clone(&state.discord);
    let _ = tauri::async_runtime::spawn_blocking(move || discord.disconnect()).await;
    state.auth.logout().await.map_err(|e| e.to_string())?;
    state.cache.clear_responses().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_current_user(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<SpotifyUser, String> {
    let force = force_refresh.unwrap_or(false);
    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<SpotifyUser>("user:me") {
            // Older versions stored the id as the name when Spotify could not be reached.
            if cached.display_name != cached.id {
                return Ok(cached);
            }
        }
    }
    if state.audio.is_running().await {
        if let Ok(user) = state.audio.fetch_spclient_user().await {
            let _ = state.cache.set_cached_json("user:me", &user, 1800);
            return Ok(user);
        }
    }
    state
        .spotify
        .get_current_user(force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_user_playlists(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PlaylistSummary>, String> {
    let lim = limit.unwrap_or(40).clamp(1, 50);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("playlists_v2:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<PlaylistSummary>>(&cache_key) {
            if !cached.is_empty() {
                return Ok(cached);
            }
        }
    }

    // Prefer internal SpClient rootlist (zero Web API 429 rate limits!).
    if state.audio.is_running().await {
        if let Ok(playlists) = state
            .audio
            .fetch_spclient_playlists(lim as usize, off as usize)
            .await
        {
            let ttl = if playlists.is_empty() { 60 } else { 300 };
            let _ = state.cache.set_cached_json(&cache_key, &playlists, ttl);
            return Ok(playlists);
        }
    }

    state
        .spotify
        .get_user_playlists(lim, off, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_playlist_folders(
    state: State<'_, AppState>,
) -> Result<Vec<crate::audio::folders::SpotifyFolder>, String> {
    state.audio.playlist_folders().await
}

/// `id` is made in Spox the first time: sixteen hexadecimal digits, as Spotify's own apps do it.
#[tauri::command]
pub async fn save_folder_to_spotify(
    state: State<'_, AppState>,
    id: String,
    name: String,
    playlist_ids: Vec<String>,
) -> Result<(), String> {
    if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Klasör kimliği geçersiz".to_string());
    }
    state.audio.save_folder(&id, &name, &playlist_ids).await
}

/// The playlists of the folder stay in the library.
#[tauri::command]
pub async fn remove_folder_from_spotify(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.audio.remove_folder(&id).await
}

#[tauri::command]
pub async fn get_liked_track_ids(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    if state.audio.is_running().await {
        return state.audio.fetch_spclient_liked_track_ids().await;
    }
    Ok(Vec::new())
}

#[tauri::command]
pub async fn get_liked_tracks(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<PagedTracks, String> {
    let lim = limit.unwrap_or(100).clamp(1, 100) as usize;
    let off = offset.unwrap_or(0) as usize;
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("liked_v4:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<PagedTracks>(&cache_key) {
            return Ok(cached);
        }
    }

    // Prefer internal SpClient context-resolve (`spotify:user:<me>:collection`) — zero 429!
    if state.audio.is_running().await {
        if let Ok(page) = state
            .audio
            .fetch_spclient_liked_tracks(lim, off, force)
            .await
        {
            let expected = page.total.saturating_sub(off).min(lim);
            if expected == 0 || page.items.len() * 2 >= expected {
                let ttl = if page.items.is_empty() { 60 } else { 300 };
                let _ = state.cache.set_cached_json(&cache_key, &page, ttl);
            }
            return Ok(page);
        }
    }

    state
        .spotify
        .get_liked_tracks(lim.min(50) as u32, off as u32, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<PagedTracks, String> {
    let lim = limit.unwrap_or(100).clamp(1, 100) as usize;
    let off = offset.unwrap_or(0) as usize;
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("playlist_tracks_v5:{playlist_id}:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<PagedTracks>(&cache_key) {
            return Ok(cached);
        }
    }

    // Prefer internal SpClient playlist + batched extended-metadata (zero Web API 429!).
    if state.audio.is_running().await {
        if let Ok(page) = state
            .audio
            .fetch_spclient_playlist_tracks(&playlist_id, lim, off)
            .await
        {
            let expected = page.total.saturating_sub(off).min(lim);
            if expected == 0 || page.items.len() * 2 >= expected {
                let ttl = if page.items.is_empty() { 60 } else { 300 };
                let _ = state.cache.set_cached_json(&cache_key, &page, ttl);
            }
            return Ok(page);
        }
    }

    state
        .spotify
        .get_playlist_tracks(&playlist_id, lim as u32, off as u32, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_spotify(
    state: State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> Result<SearchResults, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(SearchResults::default());
    }

    let lim = limit.unwrap_or(20).clamp(1, 30);
    let cache_key = format!("search_v11:{trimmed}:{lim}");
    if let Ok(Some(cached)) = state.cache.get_cached_json::<SearchResults>(&cache_key) {
        return Ok(cached);
    }

    let mut result: Option<SearchResults> = None;

    // 1. If user connected a personal Web SDK Client ID, Web API `/v1/search` has zero 429
    //    and returns full tracks, artists with photos, albums, AND public playlists!
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(web_res) = state.spotify.search(trimmed, lim).await {
            if !web_res.tracks.is_empty()
                || !web_res.playlists.is_empty()
                || !web_res.artists.is_empty()
                || !web_res.albums.is_empty()
            {
                result = Some(web_res);
            }
        }
    }

    // 2. Fallback to internal SpClient search when no personal token, Web API returned nothing,
    //    or artists/playlists came back empty.
    if state.audio.is_running().await {
        let needs_spclient = match &result {
            None => true,
            Some(r) => r.playlists.is_empty() || r.artists.is_empty(),
        };
        if needs_spclient {
            if let Ok(sp_res) = state.audio.search_spclient(trimmed, lim as usize).await {
                if let Some(ref mut base) = result {
                    if base.playlists.is_empty() && !sp_res.playlists.is_empty() {
                        base.playlists = sp_res.playlists;
                    }
                    if base.artists.is_empty() && !sp_res.artists.is_empty() {
                        base.artists = sp_res.artists;
                    }
                } else {
                    result = Some(sp_res);
                }
            }
        }
    }

    let mut final_res = match result {
        Some(r) => r,
        None => state
            .spotify
            .search(trimmed, lim)
            .await
            .map_err(|e| e.to_string())?,
    };

    // People come from `search_profiles`.
    final_res.profiles.clear();

    // 2.5 Last-resort playlist fallback: match against user's own cached library playlists
    //     so personal playlists matching the query still appear if remote search returned none.
    if final_res.playlists.is_empty() {
        let q_lower = trimmed.to_lowercase();
        let words: Vec<&str> = q_lower.split_whitespace().collect();
        for key in ["playlists_v2:40:0", "playlists_v2:50:0"] {
            if let Ok(Some(user_playlists)) = state.cache.get_cached_json::<Vec<PlaylistSummary>>(key) {
                for pl in user_playlists {
                    let hay = format!("{} {}", pl.name, pl.description).to_lowercase();
                    if hay.contains(&q_lower)
                        || (!words.is_empty() && words.iter().all(|w| hay.contains(w)))
                    {
                        final_res.playlists.push(pl);
                    }
                }
                if !final_res.playlists.is_empty() {
                    break;
                }
            }
        }
    }

    let is_empty = final_res.tracks.is_empty()
        && final_res.artists.is_empty()
        && final_res.albums.is_empty()
        && final_res.playlists.is_empty();
    let ttl = if is_empty { 60 } else { 180 };
    let _ = state.cache.set_cached_json(&cache_key, &final_res, ttl);
    Ok(final_res)
}

#[tauri::command]
pub async fn get_devices(state: State<'_, AppState>) -> Result<Vec<SpotifyDevice>, String> {
    if let Ok(devs) = state.audio.fetch_spclient_devices().await {
        if !devs.is_empty() {
            return Ok(devs);
        }
    }
    // If a personal Web SDK token is connected, query Web API devices with zero 429
    // as a secondary discovery path for mobile/desktop Connect devices.
    if let Some(sdk_tok) = state.auth.get_personal_websdk_access_token().await {
        if let Ok(resp) = state
            .http
            .get("https://api.spotify.com/v1/me/player/devices")
            .bearer_auth(&sdk_tok)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = json.get("devices").and_then(|v| v.as_array()) {
                        let out: Vec<SpotifyDevice> = arr
                            .iter()
                            .filter_map(|d| {
                                let name = d.get("name")?.as_str()?.to_string();
                                if name.eq_ignore_ascii_case("Spox") {
                                    return None;
                                }
                                Some(SpotifyDevice {
                                    id: d.get("id").and_then(|v| v.as_str()).map(ToString::to_string),
                                    name,
                                    device_type: d
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or(crate::i18n::tr("Cihaz"))
                                        .to_string(),
                                    is_active: d
                                        .get("is_active")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false),
                                    volume_percent: d
                                        .get("volume_percent")
                                        .and_then(|v| v.as_u64())
                                        .map(|v| v.min(100) as u8),
                                })
                            })
                            .collect();
                        if !out.is_empty() {
                            return Ok(out);
                        }
                    }
                }
            }
        }
    }
    Ok(Vec::new())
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
    track_uri: String,
    context_uri: Option<String>,
    position_ms: u32,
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
    play_here(&app, &state, song, shuffle).await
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
async fn play_here(
    app: &AppHandle,
    state: &AppState,
    song: ResumePoint,
    shuffle: Option<bool>,
) -> Result<(), String> {
    if !state.audio.is_running().await {
        state.audio.play_when_connected(song.clone(), shuffle).await;
        match state.audio.connect_only(&state.auth, app).await {
            Ok(()) => state.audio.forget_pending(),
            Err(AudioError::SignedOut) => {
                state.audio.forget_pending();
                return Err(AudioError::SignedOut.to_string());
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

fn play_error(message: &str) -> String {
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
        && state.audio.is_active_playback().await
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
        && state.audio.is_active_playback().await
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

/// Kept here as well, because the fade also runs while the window is closed.
#[tauri::command]
pub fn set_fade_seconds(state: State<'_, AppState>, seconds: u8) -> Result<(), String> {
    state.audio.set_fade_seconds(seconds);
    state.cache.set_setting(SETTING_FADE_SECONDS, &seconds.to_string()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_sdk_oauth_token(state: State<'_, AppState>) -> Result<String, String> {
    state
        .auth
        .get_valid_websdk_access_token()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_websdk_client(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<AuthStatus, String> {
    state
        .auth
        .start_websdk_pkce_login(&client_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.auth.status(None).await)
}

#[tauri::command]
pub async fn clear_websdk_client(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    state
        .auth
        .clear_websdk_tokens()
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.auth.status(None).await)
}

const PLAY_ON_NEW_DEVICE_RETRIES: u32 = 8;
const SESSION_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

#[tauri::command]
pub async fn play_on_device(
    state: State<'_, AppState>,
    device_id: String,
    context_uri: Option<String>,
    uris: Option<Vec<String>>,
    offset_uri: Option<String>,
    position_ms: Option<u32>,
) -> Result<(), String> {
    let pick = state.audio.new_pick();
    // The command goes through the local session, which a reconnect takes away for a few seconds.
    state.audio.wait_until_running(SESSION_WAIT).await;
    let uris = match uris.filter(|_| context_uri.is_none()) {
        Some(uris) => Some(state.audio.followed_by_radio(uris).await),
        None => None,
    };
    if !state.audio.is_last_pick(pick) {
        return Ok(());
    }
    let send = || {
        state.audio.spclient_play_on_device(
            &device_id,
            context_uri.as_deref(),
            uris.as_deref(),
            offset_uri.as_deref(),
            position_ms,
        )
    };
    let mut sent = send().await;
    // A player that has only just started is unknown to Spotify's servers (404) or not ready to
    // take a song (502) for a moment.
    for _ in 0..PLAY_ON_NEW_DEVICE_RETRIES {
        if !matches!(&sent, Err(e) if e.contains(" 404 ") || e.contains(" 502 ")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        sent = send().await;
    }
    if let Err(e) = sent {
        log::warn!("direct play on another device failed: {e}");
        let fallback_track = offset_uri
            .as_deref()
            .or_else(|| uris.as_ref().and_then(|v| v.first().map(String::as_str)));
        state
            .spotify
            .play(context_uri.as_deref(), fallback_track, Some(&device_id), position_ms)
            .await
            .map_err(|e| e.to_string())?;
    }
    state.audio.mark_remote_active().await;
    Ok(())
}

#[tauri::command]
pub async fn get_soloist_status(state: State<'_, AppState>) -> Result<SoloistStatus, String> {
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn install_soloist(state: State<'_, AppState>) -> Result<SoloistStatus, String> {
    state.soloist.install_from_downloads().await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn download_soloist(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SoloistStatus, String> {
    state.soloist.download(&app).await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn save_soloist_key(
    state: State<'_, AppState>,
    key: String,
) -> Result<SoloistStatus, String> {
    state.soloist.save_key(&key).await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn start_soloist(
    app: AppHandle,
    state: State<'_, AppState>,
    volume: u8,
) -> Result<SoloistStatus, String> {
    let settings = get_soloist_settings(state.clone());
    // Known to Spotify before Soloist asks for it. The song plays without it as well.
    if let Err(e) = send_soloist_quality(&state, &settings).await {
        log::warn!("soloist quality: {e}");
    }
    let output = get_audio_output_device(state.clone());
    state.soloist.start(&app, volume, &settings, output.as_deref()).await?;
    Ok(state.soloist.status().await)
}

async fn send_soloist_quality(state: &AppState, settings: &SoloistSettings) -> Result<(), String> {
    let data = state.soloist.data_dir();
    let sending = settings.send_quality(&data, &state.http, &state.audio);
    tokio::time::timeout(std::time::Duration::from_secs(5), sending)
        .await
        .unwrap_or_else(|_| Err("Spotify yanıt vermedi".to_string()))
}

#[tauri::command]
pub fn get_soloist_settings(state: State<'_, AppState>) -> SoloistSettings {
    let saved = state.cache.get_setting(crate::cache::SETTING_SOLOIST).ok().flatten();
    saved.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
}

/// They count from Soloist's next start. Returns why Spotify did not take the quality, if so.
#[tauri::command]
pub async fn set_soloist_settings(
    state: State<'_, AppState>,
    settings: SoloistSettings,
) -> Result<Option<String>, String> {
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    state.cache.set_setting(crate::cache::SETTING_SOLOIST, &json).map_err(|e| e.to_string())?;
    Ok(send_soloist_quality(&state, &settings).await.err())
}

#[tauri::command]
pub async fn stop_soloist(state: State<'_, AppState>) -> Result<(), String> {
    state.soloist.stop().await;
    Ok(())
}

#[tauri::command]
pub async fn soloist_command(
    state: State<'_, AppState>,
    command: String,
    fields: serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    state.soloist.send(&command, fields).await
}

#[tauri::command]
pub async fn remove_soloist(state: State<'_, AppState>) -> Result<SoloistStatus, String> {
    state.soloist.remove().await?;
    Ok(state.soloist.status().await)
}

#[tauri::command]
pub async fn transfer_playback(
    state: State<'_, AppState>,
    device_id: String,
    play: bool,
) -> Result<(), String> {
    let mut transferred = state
        .audio
        .spclient_transfer_playback(&device_id, play)
        .await
        .is_ok();

    // Zero-429 fallback using personal Web SDK token if connected.
    if !transferred {
        if let Some(sdk_tok) = state.auth.get_personal_websdk_access_token().await {
            if let Ok(resp) = state
                .http
                .put("https://api.spotify.com/v1/me/player")
                .bearer_auth(&sdk_tok)
                .json(&serde_json::json!({
                    "device_ids": [&device_id],
                    "play": play
                }))
                .send()
                .await
            {
                if resp.status().is_success() {
                    transferred = true;
                }
            }
        }
    }

    // If Spotify's transfer endpoint rejected migrating librespot's synthetic context (HTTP 500),
    // hand off seamlessly by playing the active track directly on the target device via SpClient.
    if !transferred {
        let local = state.audio.status().await;
        if let Some(track_uri) = local.current_track_uri.clone() {
            let pos_ms = u64::from(local.position_ms);
            let uris = state.audio.followed_by_radio(vec![track_uri]).await;
            if state
                .audio
                .spclient_play_on_device(&device_id, None, Some(&uris), None, None)
                .await
                .is_ok()
            {
                let _ = state.audio.pause().await;
                if pos_ms > 2000 {
                    let _ = state
                        .audio
                        .spclient_device_command(Some(&device_id), "seek", Some(pos_ms))
                        .await;
                }
                transferred = true;
            }
        }
    }

    if !transferred {
        state
            .spotify
            .transfer_playback(&device_id, play)
            .await
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("500") || msg.contains("404") {
                    "Cihaza aktarılamadı — hedef cihazda Spotify'ın açık ve aktif olduğundan emin olun.".to_string()
                } else {
                    msg
                }
            })?;
    }
    if device_id != "local-spox" {
        state.audio.mark_remote_active().await;
    }
    Ok(())
}

#[tauri::command]
pub fn get_cache_stats(state: State<'_, AppState>) -> Result<CacheStats, String> {
    state.cache.stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    state.cache.clear_responses().map_err(|e| e.to_string())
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

#[tauri::command]
pub fn set_visualizer_active(state: State<'_, AppState>, active: bool) {
    state.audio.set_visualizer_active(active);
}

#[tauri::command]
pub fn get_audio_levels(state: State<'_, AppState>) -> AudioLevels {
    state.audio.audio_levels()
}

#[tauri::command]
pub fn set_ui_zoom(app: AppHandle, scale: f64) -> Result<(), String> {
    let clamped = if scale.is_finite() {
        scale.clamp(0.85, 1.45)
    } else {
        1.10
    };
    if let Some(win) = app.get_webview_window("main") {
        win.set_zoom(clamped).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_audio_quality(state: State<'_, AppState>) -> u16 {
    state.audio.get_bitrate_kbps()
}

#[tauri::command]
pub async fn set_audio_quality(
    app: AppHandle,
    state: State<'_, AppState>,
    kbps: u16,
) -> Result<u16, String> {
    let normalized = state.audio.set_bitrate_kbps(kbps).await;
    let _ = state
        .cache
        .set_setting(SETTING_AUDIO_BITRATE, &normalized.to_string());
    state.audio.apply_quality(&state.auth, &app).await;
    Ok(normalized)
}

/// Lowers the streaming quality while Eco is on. The chosen quality stays saved.
#[tauri::command]
pub async fn set_eco_quality(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    state.audio.set_eco_quality(enabled);
    state.audio.apply_quality(&state.auth, &app).await;
    Ok(())
}

#[tauri::command]
pub async fn get_top_artists_month(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<ArtistSummary>, String> {
    let max = limit.unwrap_or(14).clamp(1, 30);
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(artists) = state.spotify.get_top_artists("short_term", max).await {
            if !artists.is_empty() {
                return Ok(artists);
            }
        }
    }

    // Fallback when Web API is rate-limited: aggregate top artists from local listening history
    // and resolve HD portraits via zero-rate-limit SpClient.
    let plays = month_of_plays(&state);
    let mut counts: std::collections::HashMap<String, (String, usize)> =
        std::collections::HashMap::new();
    for play in history::really_heard(&plays) {
        let track = &play.track;
        if let (Some(name), Some(uri)) = (track.artists.first(), track.artist_uris.first()) {
            let id = uri.rsplit(':').next().unwrap_or(uri).to_string();
            let entry = counts.entry(id).or_insert_with(|| (name.clone(), 0));
            entry.1 += 1;
        }
    }
    let mut ranked: Vec<(String, String, usize)> = counts
        .into_iter()
        .map(|(id, (name, c))| (id, name, c))
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.2));

    let mut out = Vec::new();
    for (id, name, _) in ranked.into_iter().take(max as usize) {
        if let Ok(detail) = state.audio.fetch_spclient_artist(&id).await {
            out.push(ArtistSummary {
                id: detail.id,
                uri: detail.uri,
                name: detail.name,
                image_url: detail.image_url,
            });
        } else {
            out.push(ArtistSummary {
                id: id.clone(),
                uri: format!("spotify:artist:{id}"),
                name,
                image_url: None,
            });
        }
    }
    Ok(out)
}

/// What was played here in the last 30 days, newest first.
fn month_of_plays(state: &AppState) -> Vec<Play> {
    let mut plays = state.cache.plays_since(chrono::Utc::now().timestamp() - 30 * history::DAY_SECS);
    history::estimate_missing(&mut plays);
    plays
}

#[tauri::command]
pub async fn get_listening_activity(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<ListeningActivity, String> {
    const SHOWN: usize = 150;
    const TOP: usize = 6;
    let days = i64::from(days.unwrap_or(7).clamp(1, 30));
    let mut items = state.cache.recent_plays(SHOWN);
    let mut month = month_of_plays(&state);

    // Only with a personal Developer token. The shared one is refused too often.
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(remote) = state.spotify.get_recently_played(50).await {
            history::add_from_spotify(&mut items, remote.clone());
            history::add_from_spotify(&mut month, remote);
        }
    }
    items.truncate(SHOWN);

    let now = chrono::Local::now();
    // Whole days, so that the total is what the bars of the days add up to.
    let first_day = now.date_naive() - chrono::Duration::days(days - 1);
    month.retain(|play| {
        chrono::DateTime::from_timestamp(play.played_at, 0)
            .is_some_and(|at| at.with_timezone(&chrono::Local).date_naive() >= first_day)
    });
    let summary = history::summarize(&month, TOP);
    Ok(ListeningActivity {
        total_plays: summary.plays,
        total_minutes: summary.minutes,
        artists: summary.artists,
        top_artists: summary.top_artists,
        top_tracks: summary.top_tracks,
        daily: history::by_day(&month, now.date_naive(), days),
        items: items
            .into_iter()
            .map(|play| HistoryEntry { track: play.track, played_at: play.played_at })
            .collect(),
    })
}

#[tauri::command]
pub fn clear_listening_history(state: State<'_, AppState>) -> Result<(), String> {
    state.cache.clear_history().map_err(|e| e.to_string())
}

/// The compatible player lives in the page, so the page says what it plays.
#[tauri::command]
pub fn report_web_player(
    state: State<'_, AppState>,
    track: TrackItem,
    playing: bool,
    position_ms: u64,
) {
    state.cache.song_seen(PlayedBy::WebPlayer, &track, playing, position_ms);
}

#[tauri::command]
pub fn get_resource_usage() -> ResourceUsage {
    system::get_resource_usage()
}

#[tauri::command]
pub async fn get_top_tracks_month(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<TrackItem>, String> {
    let max = limit.unwrap_or(10).clamp(1, 30);
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(tracks) = state.spotify.get_top_tracks("short_term", max).await {
            if !tracks.is_empty() {
                return Ok(tracks);
            }
        }
    }

    // Fallback: top played tracks from local SQLite listening history
    let plays = month_of_plays(&state);
    let mut counts: std::collections::HashMap<String, (TrackItem, usize)> =
        std::collections::HashMap::new();
    for play in history::really_heard(&plays) {
        let entry = counts
            .entry(play.track.uri.clone())
            .or_insert_with(|| (play.track.clone(), 0));
        entry.1 += 1;
    }
    let mut ranked: Vec<(TrackItem, usize)> = counts.into_values().collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.1));
    Ok(ranked
        .into_iter()
        .take(max as usize)
        .map(|(t, _)| t)
        .collect())
}

#[tauri::command]
pub async fn get_followed_artists(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<ArtistSummary>, String> {
    let max = limit.unwrap_or(20).clamp(1, 500) as usize;
    // Prefer zero-429 SpClient user-profile-view/v3 following list.
    if let Ok(profile) = state.audio.fetch_spclient_profile_for(None).await {
        let artists: Vec<ArtistSummary> = profile
            .following
            .into_iter()
            .filter(|p| p.is_artist)
            .take(max)
            .map(|p| {
                let id = p.uri.rsplit(':').next().unwrap_or(&p.uri).to_string();
                ArtistSummary {
                    id,
                    uri: p.uri,
                    name: p.name,
                    image_url: p.image_url,
                }
            })
            .collect();
        if !artists.is_empty() {
            return Ok(artists);
        }
    }
    Ok(state
        .spotify
        .get_followed_artists(max.min(50) as u32)
        .await
        .unwrap_or_default())
}

#[tauri::command]
pub async fn get_friend_activity(
    state: State<'_, AppState>,
) -> Result<Vec<FriendActivityItem>, String> {
    state.audio.wait_until_running(SESSION_WAIT).await;
    state.audio.fetch_friend_activity().await
}

#[tauri::command]
pub async fn get_user_profile_view(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
    user_id: Option<String>,
) -> Result<UserProfileView, String> {
    let cleaned = user_id.as_deref().and_then(crate::audio::clean_spotify_user_id);
    let target = cleaned.as_deref();
    let cache_key = match target {
        Some(uid) => format!("user_profile_view_v2:{uid}"),
        None => "user_profile_view_v1".to_string(),
    };
    if !force_refresh.unwrap_or(false) {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<UserProfileView>(&cache_key) {
            return Ok(cached);
        }
    }
    let profile = state.audio.fetch_spclient_profile_for(target).await?;
    let _ = state.cache.set_cached_json(&cache_key, &profile, 600);
    Ok(profile)
}

#[tauri::command]
pub async fn set_artist_followed(
    state: State<'_, AppState>,
    artist_id: String,
    followed: bool,
) -> Result<(), String> {
    let clean = artist_id.rsplit(':').next().unwrap_or(&artist_id);
    let uri = format!("spotify:artist:{clean}");
    state
        .audio
        .spclient_set_collection_item("artist", &uri, followed)
        .await?;
    for prefix in ["user_profile_view_v1", "notifications_v2:", "new_releases_v2"] {
        let _ = state.cache.delete_by_prefix(prefix);
    }
    Ok(())
}

#[tauri::command]
pub async fn set_user_followed(
    state: State<'_, AppState>,
    user_id: String,
    followed: bool,
) -> Result<(), String> {
    state
        .audio
        .spclient_set_user_followed(&user_id, followed)
        .await?;
    let _ = state.cache.delete_by_prefix("user_profile_view_v1");
    let id = user_id.rsplit(':').next().unwrap_or(&user_id);
    let _ = state.cache.delete_by_prefix(&format!("user_profile_view_v2:{id}"));
    Ok(())
}

#[tauri::command]
pub async fn set_show_followed(
    state: State<'_, AppState>,
    show_id: String,
    followed: bool,
) -> Result<(), String> {
    let uri = format!("spotify:show:{}", show_id.rsplit(':').next().unwrap_or(&show_id));
    // The list of shows is read under both names as well.
    if let Err(e) = state.audio.spclient_set_collection_item("show", &uri, followed).await {
        log::warn!("follow show: {e}");
        state.audio.spclient_set_collection_item("shows", &uri, followed).await?;
    }
    let _ = state.cache.delete_by_prefix("shows_v2:");
    let _ = state.cache.delete_by_prefix("notifications_v2:");
    Ok(())
}

#[tauri::command]
pub async fn set_album_saved(
    state: State<'_, AppState>,
    album_id: String,
    saved: bool,
) -> Result<(), String> {
    let clean = album_id.rsplit(':').next().unwrap_or(&album_id);
    let uri = format!("spotify:album:{clean}");
    state
        .audio
        .spclient_set_collection_item("collection", &uri, saved)
        .await?;
    let _ = state.cache.delete_by_prefix("saved_albums_v2:");
    Ok(())
}

#[tauri::command]
pub async fn get_saved_albums(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<crate::spotify::AlbumSummary>, String> {
    let lim = limit.unwrap_or(40).clamp(1, 50);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("saved_albums_v2:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state
            .cache
            .get_cached_json::<Vec<crate::spotify::AlbumSummary>>(&cache_key)
        {
            return Ok(cached);
        }
    }

    if state.audio.is_running().await {
        if let Ok(albums) = state
            .audio
            .fetch_spclient_saved_albums(lim as usize, off as usize)
            .await
        {
            let _ = state.cache.set_cached_json(&cache_key, &albums, 600);
            return Ok(albums);
        }
    }
    Ok(Vec::new())
}

#[tauri::command]
pub async fn start_radio(
    state: State<'_, AppState>,
    seed_uri: String,
    play_locally: Option<bool>,
) -> Result<Vec<TrackItem>, String> {
    state
        .audio
        .start_or_fetch_radio(&seed_uri, play_locally.unwrap_or(true))
        .await
}

/// Some of the mixes change several times a day, so they are not kept for long.
#[tauri::command]
pub async fn get_mixes(state: State<'_, AppState>) -> Result<Vec<MixGroup>, String> {
    let cache_key = "mixes_v1";
    if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<MixGroup>>(cache_key) {
        return Ok(cached);
    }
    state.audio.wait_until_running(SESSION_WAIT).await;
    let groups = state.audio.fetch_mixes().await?;
    if !groups.is_empty() {
        let _ = state.cache.set_cached_json(cache_key, &groups, 3600);
    }
    Ok(groups)
}

#[tauri::command]
pub async fn get_new_releases(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<Vec<crate::spotify::AlbumSummary>, String> {
    let cache_key = "new_releases_v2";
    if !force_refresh.unwrap_or(false) {
        if let Ok(Some(cached)) = state
            .cache
            .get_cached_json::<Vec<crate::spotify::AlbumSummary>>(cache_key)
        {
            return Ok(cached);
        }
    }
    state.audio.wait_until_running(SESSION_WAIT).await;
    let albums = state.audio.fetch_new_releases().await?;
    if !albums.is_empty() {
        let _ = state.cache.set_cached_json(cache_key, &albums, 1800);
    }
    Ok(albums)
}

#[tauri::command]
pub async fn set_playlist_followed(
    state: State<'_, AppState>,
    playlist_id: String,
    followed: bool,
) -> Result<(), String> {
    state
        .audio
        .spclient_set_playlist_followed(&playlist_id, followed)
        .await?;
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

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
    pub stopped: bool,
}

fn emit_download_progress(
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
        if done {
            result.downloaded += 1;
            finished = Some(&track.id);
        }
    }
    emit_download_progress(&app, total, total, "", finished, false);

    // With the first download, Eco no longer lowers the quality.
    state.audio.apply_quality(&state.auth, &app).await;
    Ok(result)
}

async fn download_track(
    state: &AppState,
    track: &TrackItem,
    kbps: u16,
    include_lyrics: bool,
    include_covers: bool,
    stop: tokio::sync::watch::Receiver<u64>,
) -> bool {
    let mut audio = state.audio.precache_track_audio(&track.uri, stop.clone()).await;
    if audio.is_err() && !stop.has_changed().unwrap_or(true) {
        // Most failures are a short network problem.
        audio = state.audio.precache_track_audio(&track.uri, stop).await;
    }
    let file_size_bytes = match audio {
        Ok(bytes) => bytes,
        Err(e) => {
            log::warn!("download failed: {e}");
            return false;
        }
    };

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

    let Ok(track_json) = serde_json::to_string(track) else {
        return false;
    };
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
    true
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

#[tauri::command]
pub fn trim_memory(state: State<'_, AppState>) -> u32 {
    state.cache.shrink_memory();
    crate::system::trim_process_memory()
}

#[tauri::command]
pub fn set_low_memory(window: tauri::WebviewWindow, low: bool) {
    crate::system::set_low_memory(&window, low);
}

/// The Client ID in the clipboard, if there is one. Any other content stays unread by the page.
#[tauri::command]
pub async fn read_copied_client_id() -> Option<String> {
    let text = tokio::task::spawn_blocking(|| {
        arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text())
    })
    .await
    .ok()?
    .ok()?;
    let id = text.trim();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}

#[tauri::command]
pub fn get_autostart_enabled() -> bool {
    crate::system::get_autostart_enabled()
}

#[tauri::command]
pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    crate::system::set_autostart_enabled(enabled)
}

#[tauri::command]
pub fn set_web_sdk_state(app: AppHandle, state: State<'_, AppState>, loaded: bool, playing: bool) {
    state.system.set_web_sdk_state(&app, loaded, playing);
}

#[tauri::command]
pub fn list_audio_output_devices() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut names: Vec<String> = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            let trimmed = name.trim().to_string();
            if !trimmed.is_empty() && !names.contains(&trimmed) {
                names.push(trimmed);
            }
        }
    }
    names
}

#[tauri::command]
pub fn get_audio_output_device(state: State<'_, AppState>) -> Option<String> {
    state
        .cache
        .get_setting(crate::cache::SETTING_AUDIO_OUTPUT_DEVICE)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[tauri::command]
pub async fn set_audio_output_device(
    app: AppHandle,
    state: State<'_, AppState>,
    device: Option<String>,
) -> Result<Option<String>, String> {
    let normalized = device
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    state
        .cache
        .set_setting(
            crate::cache::SETTING_AUDIO_OUTPUT_DEVICE,
            normalized.as_deref().unwrap_or(""),
        )
        .map_err(|e| e.to_string())?;

    if state.audio.is_running().await {
        state
            .audio
            .restart_keeping_playback(&state.auth, &app)
            .await;
    }
    Ok(normalized)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMusicFile {
    pub id: String,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub ext: String,
    pub size_bytes: u64,
    pub url: String,
}

pub fn resolve_local_music_folders(state: &AppState) -> Vec<String> {
    if let Ok(Some(raw)) = state
        .cache
        .get_setting(crate::cache::SETTING_LOCAL_MUSIC_FOLDERS)
    {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            return list
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    if let Some(music_dir) = dirs::audio_dir() {
        return vec![music_dir.to_string_lossy().to_string()];
    }
    Vec::new()
}

#[tauri::command]
pub fn get_local_music_folders(state: State<'_, AppState>) -> Vec<String> {
    resolve_local_music_folders(&state)
}

#[tauri::command]
pub fn set_local_music_folders(
    state: State<'_, AppState>,
    folders: Vec<String>,
) -> Result<Vec<String>, String> {
    let cleaned: Vec<String> = folders
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let json = serde_json::to_string(&cleaned).map_err(|e| e.to_string())?;
    state
        .cache
        .set_setting(crate::cache::SETTING_LOCAL_MUSIC_FOLDERS, &json)
        .map_err(|e| e.to_string())?;
    Ok(cleaned)
}

fn scan_dir_audio(
    dir: &std::path::Path,
    depth: usize,
    out: &mut Vec<LocalMusicFile>,
    max_files: usize,
) {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    if depth > 3 || out.len() >= max_files {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= max_files {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            scan_dir_audio(&path, depth + 1, out, max_files);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "mp3" | "flac" | "wav" | "ogg" | "m4a") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::tr("Bilinmeyen Parça"))
            .trim()
            .to_string();
        let (artist, title) = if let Some((a, t)) = stem.split_once(" - ") {
            (a.trim().to_string(), t.trim().to_string())
        } else {
            (crate::i18n::tr("Yerel Dosya").to_string(), stem)
        };
        let path_str = path.to_string_lossy().to_string();
        let encoded = URL_SAFE_NO_PAD.encode(path_str.as_bytes());
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        // WebView2 serves custom schemes as `http://<scheme>.localhost`, WebKit as they are.
        let origin = if cfg!(windows) {
            "http://spox-local.localhost"
        } else {
            "spox-local://localhost"
        };
        out.push(LocalMusicFile {
            id: encoded.clone(),
            path: path_str,
            title,
            artist,
            ext: ext.to_uppercase(),
            size_bytes,
            url: format!("{origin}/{encoded}"),
        });
    }
}

#[tauri::command]
pub async fn scan_local_music_files(state: State<'_, AppState>) -> Result<Vec<LocalMusicFile>, String> {
    let folders = resolve_local_music_folders(&state);
    let files = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for folder in folders {
            scan_dir_audio(std::path::Path::new(&folder), 0, &mut out, 500);
        }
        out.sort_by_key(|a| a.title.to_lowercase());
        out
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(files)
}
