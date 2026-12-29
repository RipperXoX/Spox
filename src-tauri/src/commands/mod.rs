//! What the pages can ask of the engine. Each file holds the commands of one topic.

pub mod account;
pub mod devices;
pub mod discover;
pub mod downloads;
pub mod integrations;
pub mod library;
pub mod listening;
pub mod local_music;
pub mod playback;
pub mod playlists;
pub mod queue;
pub mod soloist;
pub mod sound;
pub mod window;

use crate::audio::LocalAudioEngine;
use crate::audio::eq::EqConfig;
use crate::auth::AuthManager;
use crate::cache::CacheStore;
use crate::extras::discord::DiscordRpcManager;
use crate::extras::lyrics::LyricsFinder;
use crate::extras::obs::{ObsOverlayManager, SETTING_OBS_ENABLED, SETTING_OBS_OPTIONS};
use crate::soloist::Soloist;
use crate::spotify::SpotifyClient;
use crate::system::{SETTING_ECO_TRAY, SystemManager};
use crate::system::sleep_timer::SleepTimer;
use devices::SESSION_WAIT;
use playback::SETTING_FADE_SECONDS;
use sound::{SETTING_AUDIO_BITRATE, SETTING_EQ_CONFIG};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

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
    pub along: crate::extras::along::ListenAlong,
    pub soloist: Arc<Soloist>,
    sleep_timer: SleepTimer,
    pub alarm: crate::system::alarm::AlarmClock,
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
        audio.blocked.load(&cache);
        let fade_seconds = cache.get_setting(SETTING_FADE_SECONDS).ok().flatten();
        audio.set_fade_seconds(fade_seconds.and_then(|raw| raw.parse().ok()).unwrap_or(0));
        let eco_tray_initial = cache
            .get_setting(SETTING_ECO_TRAY)
            .ok()
            .flatten()
            .map(|v| v != "false")
            .unwrap_or(true);
        let system = Arc::new(SystemManager::new(eco_tray_initial));
        let discord = Arc::new(DiscordRpcManager::default());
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
            along: Default::default(),
            soloist: Arc::new(Soloist::new(soloist_dir)),
            sleep_timer: SleepTimer::default(),
            alarm: Default::default(),
            discord_paused: AtomicBool::new(false),
            download_queue: tokio::sync::Mutex::new(()),
            download_stop: tokio::sync::watch::Sender::new(0),
        })
    }
}
