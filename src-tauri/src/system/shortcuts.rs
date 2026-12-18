//! Customizable OS-wide global shortcuts (works even while gaming or in Eco Tray Mode).

use crate::system::{dispatch_playback_action, toggle_mini_player};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::str::FromStr;
use tauri::AppHandle;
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

fn parse_bindings(config: &GlobalShortcutsConfig) -> Result<Vec<(&'static str, String, Shortcut)>, String> {
    let raw: [(&'static str, &str); 4] = [
        ("toggle", config.play_pause.trim()),
        ("next", config.next_track.trim()),
        ("previous", config.prev_track.trim()),
        ("mini", config.mini_player.trim()),
    ];

    let mut parsed = Vec::with_capacity(4);
    let mut seen = HashSet::new();

    for (action, combo) in raw {
        if combo.is_empty() {
            continue;
        }
        let shortcut = Shortcut::from_str(combo)
            .map_err(|e| format!("Geçersiz kısayol '{combo}': {e}"))?;
        if !seen.insert(shortcut) {
            return Err(format!("Aynı kısayol birden fazla eyleme atanamaz: '{combo}'"));
        }
        parsed.push((action, combo.to_string(), shortcut));
    }
    Ok(parsed)
}

fn register_one(app: &AppHandle, action: &'static str, combo: &str, shortcut: Shortcut) -> Result<(), String> {
    let manager = app.global_shortcut();
    let action_owned = action.to_string();

    manager
        .on_shortcut(shortcut, move |app_handle, _, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            if action_owned == "mini" {
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    let _ = toggle_mini_player(&handle);
                });
                return;
            }

            let handle = app_handle.clone();
            let act = action_owned.clone();
            tauri::async_runtime::spawn(async move {
                dispatch_playback_action(&handle, &act).await;
            });
        })
        .map_err(|e| format!("Kısayol kaydedilemedi '{combo}': {e}"))
}

/// Validates all shortcuts and checks for duplicates BEFORE unregistering existing ones.
pub fn apply_global_shortcuts(
    app: &AppHandle,
    config: &GlobalShortcutsConfig,
) -> Result<(), String> {
    let manager = app.global_shortcut();
    if !config.enabled {
        let _ = manager.unregister_all();
        return Ok(());
    }

    let parsed = parse_bindings(config)?;
    let _ = manager.unregister_all();

    for (action, combo, shortcut) in parsed {
        if let Err(err) = register_one(app, action, &combo, shortcut) {
            let _ = manager.unregister_all();
            return Err(err);
        }
    }

    Ok(())
}

/// Startup / rollback variant: registers each valid shortcut independently so one occupied
/// OS shortcut never prevents the other bindings from registering.
pub fn apply_global_shortcuts_best_effort(app: &AppHandle, config: &GlobalShortcutsConfig) {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    if !config.enabled {
        return;
    }
    let raw: [(&'static str, &str); 4] = [
        ("toggle", config.play_pause.trim()),
        ("next", config.next_track.trim()),
        ("previous", config.prev_track.trim()),
        ("mini", config.mini_player.trim()),
    ];
    let mut seen = HashSet::new();
    for (action, combo) in raw {
        if combo.is_empty() {
            continue;
        }
        if let Ok(shortcut) = Shortcut::from_str(combo) {
            if seen.insert(shortcut) {
                let _ = register_one(app, action, combo, shortcut);
            }
        }
    }
}
