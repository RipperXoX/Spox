//! Customizable OS-wide global shortcuts (works even while gaming or in Eco Tray Mode).

use crate::system::{toggle_mini_player, MediaKeyPayload, MEDIA_KEY_EVENT};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub const SETTING_GLOBAL_SHORTCUTS: &str = "global_shortcuts_v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalShortcutsConfig {
    pub enabled: bool,
    pub play_pause: String,
    pub next_track: String,
    pub prev_track: String,
    pub mini_player: String,
}

impl Default for GlobalShortcutsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            play_pause: "Ctrl+Alt+Space".to_string(),
            next_track: "Ctrl+Alt+Right".to_string(),
            prev_track: "Ctrl+Alt+Left".to_string(),
            mini_player: "Ctrl+Alt+M".to_string(),
        }
    }
}

pub fn apply_global_shortcuts(
    app: &AppHandle,
    config: &GlobalShortcutsConfig,
) -> Result<(), String> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    if !config.enabled {
        return Ok(());
    }

    let bindings: [(&str, &str); 4] = [
        ("toggle", config.play_pause.trim()),
        ("next", config.next_track.trim()),
        ("previous", config.prev_track.trim()),
        ("mini", config.mini_player.trim()),
    ];

    for (action, combo) in bindings {
        if combo.is_empty() {
            continue;
        }
        let shortcut = Shortcut::from_str(combo)
            .map_err(|e| format!("Geçersiz kısayol '{combo}': {e}"))?;
        let action_owned = action.to_string();

        manager
            .on_shortcut(shortcut, move |app_handle, _, event| {
                if event.state() != ShortcutState::Pressed {
                    return;
                }
                if action_owned == "mini" {
                    let _ = toggle_mini_player(app_handle);
                    return;
                }

                let state = app_handle.state::<crate::commands::AppState>();
                let audio = Arc::clone(&state.audio);
                let act = action_owned.clone();
                tauri::async_runtime::spawn(async move {
                    if audio.is_running().await {
                        match act.as_str() {
                            "toggle" => {
                                let _ = audio.play_pause().await;
                            }
                            "next" => {
                                let _ = audio.next().await;
                            }
                            "previous" => {
                                let _ = audio.prev().await;
                            }
                            _ => {}
                        }
                    }
                });

                let _ = app_handle.emit(
                    MEDIA_KEY_EVENT,
                    MediaKeyPayload {
                        action: action_owned.clone(),
                    },
                );
            })
            .map_err(|e| format!("Kısayol kaydedilemedi '{combo}': {e}"))?;
    }

    Ok(())
}
