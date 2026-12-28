//! Optional, toggleable Discord Rich Presence integration.
//! Uses zero CPU when disabled or when Discord is not running.

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Public Discord Application ID for Spox (can be overridden via SPOX_DISCORD_APP_ID at build time).
const DEFAULT_DISCORD_APP_ID: &str = match option_env!("SPOX_DISCORD_APP_ID") {
    Some(id) => id,
    None => "1583620956705001607",
};

pub const SETTING_DISCORD_RPC: &str = "discord_rpc_enabled";

struct DiscordState {
    enabled: bool,
    client: Option<DiscordIpcClient>,
}

pub struct DiscordRpcManager {
    enabled_fast: AtomicBool,
    update_seq: AtomicU64,
    state: Mutex<DiscordState>,
}

impl DiscordRpcManager {
    pub fn new(initial_enabled: bool) -> Self {
        Self {
            enabled_fast: AtomicBool::new(initial_enabled),
            update_seq: AtomicU64::new(0),
            state: Mutex::new(DiscordState {
                enabled: initial_enabled,
                client: None,
            }),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled_fast.load(Ordering::Acquire)
    }

    pub fn next_seq(&self) -> u64 {
        self.update_seq.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled_fast.store(enabled, Ordering::Release);
        self.update_seq.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut guard) = self.state.lock() {
            guard.enabled = enabled;
            if !enabled {
                if let Some(mut c) = guard.client.take() {
                    let _ = c.clear_activity();
                    let _ = c.close();
                }
            }
        }
    }

    pub fn disconnect(&self) {
        self.update_seq.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut guard) = self.state.lock() {
            if let Some(mut c) = guard.client.take() {
                let _ = c.clear_activity();
                let _ = c.close();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_presence_ordered(
        &self,
        seq: u64,
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        cover_url: Option<&str>,
        position_ms: Option<u64>,
        duration_ms: Option<u64>,
        is_playing: bool,
    ) {
        if !self.is_enabled() || self.update_seq.load(Ordering::Acquire) != seq {
            return;
        }

        let Ok(mut guard) = self.state.lock() else {
            return;
        };

        // Re-check enabled and sequence atomically under the mutex (eliminates TOCTOU & out-of-order races).
        if !guard.enabled || self.update_seq.load(Ordering::Acquire) != seq {
            return;
        }

        if !is_playing || title.is_none() {
            if let Some(c) = guard.client.as_mut() {
                if c.clear_activity().is_err() {
                    guard.client = None;
                }
            }
            return;
        }

        let track_title = clamp_discord_field(title.unwrap_or(crate::i18n::tr("Müzik")));
        let raw_state = match (artist, album) {
            (Some(a), Some(al)) if !a.is_empty() && !al.is_empty() => format!("{a} • {al}"),
            (Some(a), _) if !a.is_empty() => a.to_string(),
            _ => crate::i18n::tr("Spox ile dinliyor").to_string(),
        };
        let state_text = clamp_discord_field(&raw_state);
        let album_tooltip = album
            .filter(|a| !a.trim().is_empty())
            .map(clamp_discord_field);

        let now_sec = chrono::Utc::now().timestamp();
        let timestamps = duration_ms.filter(|&d| d > 0).map(|dur_ms| {
            let pos_sec = (position_ms.unwrap_or(0) / 1000) as i64;
            let dur_sec = (dur_ms / 1000) as i64;
            let start = now_sec - pos_sec;
            let end = start + dur_sec;
            activity::Timestamps::new().start(start).end(end)
        });

        // Try existing connection, and on failure attempt one fresh reconnect.
        for attempt in 0..2 {
            if guard.client.is_none() {
                let mut client = DiscordIpcClient::new(DEFAULT_DISCORD_APP_ID);
                if client.connect().is_err() {
                    return;
                }
                guard.client = Some(client);
            }

            let Some(client) = guard.client.as_mut() else {
                return;
            };

            let mut payload = activity::Activity::new()
                .details(&track_title)
                .state(&state_text)
                .activity_type(activity::ActivityType::Listening);

            if let Some(url) = cover_url.filter(|u| u.starts_with("https://")) {
                let mut assets = activity::Assets::new().large_image(url);
                if let Some(ref tip) = album_tooltip {
                    assets = assets.large_text(tip);
                }
                payload = payload.assets(assets);
            }

            if let Some(ref ts) = timestamps {
                payload = payload.timestamps(ts.clone());
            }

            if client.set_activity(payload).is_ok() {
                return;
            }

            // Pipe broken (e.g. Discord restarted); drop and retry once.
            guard.client = None;
            if attempt == 1 {
                return;
            }
        }
    }
}

/// Discord IPC rejects `details`/`state` outside 2..=128 chars.
fn clamp_discord_field(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return "Spox".to_string();
    }
    let char_count = trimmed.chars().count();
    if char_count < 2 {
        return format!("{trimmed} ");
    }
    if char_count <= 128 {
        return trimmed.to_string();
    }
    let truncated: String = trimmed.chars().take(125).collect();
    format!("{truncated}...")
}
