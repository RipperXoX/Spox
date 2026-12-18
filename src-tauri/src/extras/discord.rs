//! Optional, toggleable Discord Rich Presence integration.
//! Uses zero CPU when disabled or when Discord is not running.

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Public Discord Application ID for Spox (can be overridden via SPOX_DISCORD_APP_ID at build time).
const DEFAULT_DISCORD_APP_ID: &str = match option_env!("SPOX_DISCORD_APP_ID") {
    Some(id) => id,
    None => "1200000000000000000",
};

pub const SETTING_DISCORD_RPC: &str = "discord_rpc_enabled";

pub struct DiscordRpcManager {
    enabled: AtomicBool,
    client: Mutex<Option<DiscordIpcClient>>,
}

impl DiscordRpcManager {
    pub fn new(initial_enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(initial_enabled),
            client: Mutex::new(None),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.disconnect();
        }
    }

    pub fn disconnect(&self) {
        if let Ok(mut guard) = self.client.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.clear_activity();
                let _ = c.close();
            }
        }
    }

    pub fn update_presence(
        &self,
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        is_playing: bool,
    ) {
        if !self.is_enabled() {
            return;
        }

        let Ok(mut guard) = self.client.lock() else {
            return;
        };

        if !is_playing || title.is_none() {
            if let Some(c) = guard.as_mut() {
                let _ = c.clear_activity();
            }
            return;
        }

        if guard.is_none() {
            let mut client = DiscordIpcClient::new(DEFAULT_DISCORD_APP_ID);
            if client.connect().is_err() {
                return;
            }
            *guard = Some(client);
        }

        let Some(client) = guard.as_mut() else {
            return;
        };

        let track_title = title.unwrap_or("Müzik");
        let state_text = match (artist, album) {
            (Some(a), Some(al)) if !a.is_empty() && !al.is_empty() => format!("{a} • {al}"),
            (Some(a), _) if !a.is_empty() => a.to_string(),
            _ => "Spox ile dinliyor".to_string(),
        };

        let payload = activity::Activity::new()
            .details(track_title)
            .state(&state_text)
            .activity_type(activity::ActivityType::Listening);

        if client.set_activity(payload).is_err() {
            // Discord closed or pipe broken; drop client cleanly so next update retries lazily.
            *guard = None;
        }
    }
}
