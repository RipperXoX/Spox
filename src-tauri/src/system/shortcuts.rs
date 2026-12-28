//! Customizable OS-wide global shortcuts (works even while gaming or in Eco Tray Mode).

use crate::system::{
    change_from_anywhere, dispatch_playback_action, open_or_focus_main_window, toggle_mini_player,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::str::FromStr;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub const SETTING_GLOBAL_SHORTCUTS: &str = "global_shortcuts_v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
// Settings from before some of these were added have to stay readable.
#[serde(rename_all = "camelCase", default)]
pub struct GlobalShortcutsConfig {
    pub enabled: bool,
    pub play_pause: String,
    pub next_track: String,
    pub prev_track: String,
    pub mini_player: String,
    pub volume_up: String,
    pub volume_down: String,
    pub mute: String,
    pub like: String,
    pub show_window: String,
}

impl GlobalShortcutsConfig {
    /// What each shortcut does and its keys, without those that have none.
    fn bindings(&self) -> Vec<(&'static str, &str)> {
        [
            ("toggle", &self.play_pause),
            ("next", &self.next_track),
            ("previous", &self.prev_track),
            ("mini", &self.mini_player),
            ("volume_up", &self.volume_up),
            ("volume_down", &self.volume_down),
            ("mute", &self.mute),
            ("like", &self.like),
            ("show", &self.show_window),
        ]
        .into_iter()
        .map(|(action, combo)| (action, combo.trim()))
        .filter(|(_, combo)| !combo.is_empty())
        .collect()
    }
}

impl Default for GlobalShortcutsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            // Not the space bar and M: with Ctrl and Alt other programs often hold them already.
            play_pause: "Ctrl+Alt+P".to_string(),
            next_track: "Ctrl+Alt+Right".to_string(),
            prev_track: "Ctrl+Alt+Left".to_string(),
            mini_player: "Ctrl+Alt+O".to_string(),
            // Not set by themselves: with Ctrl and Alt many layouts type a sign.
            volume_up: String::new(),
            volume_down: String::new(),
            mute: String::new(),
            like: String::new(),
            show_window: String::new(),
        }
    }
}

/// Fails when the settings themselves are wrong.
pub fn check(config: &GlobalShortcutsConfig) -> Result<(), String> {
    let mut seen = HashSet::new();

    for (_, combo) in config.bindings() {
        let shortcut = Shortcut::from_str(combo)
            .map_err(|e| format!("Geçersiz kısayol '{combo}': {e}"))?;
        if !seen.insert(shortcut) {
            return Err(format!("Aynı kısayol birden fazla eyleme atanamaz: '{combo}'"));
        }
    }
    Ok(())
}

fn register_one(app: &AppHandle, action: &'static str, combo: &str, shortcut: Shortcut) {
    let registered = app
        .global_shortcut()
        .on_shortcut(shortcut, move |app_handle, _, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let handle = app_handle.clone();
            match action {
                "mini" => {
                    std::thread::spawn(move || {
                        let _ = toggle_mini_player(&handle);
                    });
                }
                "show" => {
                    std::thread::spawn(move || {
                        let _ = open_or_focus_main_window(&handle);
                    });
                }
                "volume_up" | "volume_down" | "mute" | "like" => {
                    tauri::async_runtime::spawn(async move {
                        change_from_anywhere(&handle, action).await;
                    });
                }
                _ => {
                    tauri::async_runtime::spawn(async move {
                        dispatch_playback_action(&handle, action).await;
                    });
                }
            }
        });
    if let Err(e) = registered {
        log::warn!("global shortcut {combo}: {e}");
    }
}

/// Registers each on its own, so one that another program holds does not take the others with it.
pub fn apply_global_shortcuts(app: &AppHandle, config: &GlobalShortcutsConfig) {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    if !config.enabled {
        return;
    }
    let mut seen = HashSet::new();
    for (action, combo) in config.bindings() {
        if let Ok(shortcut) = Shortcut::from_str(combo) {
            if seen.insert(shortcut) {
                register_one(app, action, combo, shortcut);
            }
        }
    }
}

/// The settings and which of their keys do not work, because another program holds them.
#[derive(Debug, Serialize)]
pub struct GlobalShortcutsState {
    #[serde(flatten)]
    config: GlobalShortcutsConfig,
    taken: Vec<String>,
}

impl GlobalShortcutsState {
    pub fn of(app: &AppHandle, config: GlobalShortcutsConfig) -> Self {
        let works = |combo: &str| {
            Shortcut::from_str(combo).is_ok_and(|shortcut| app.global_shortcut().is_registered(shortcut))
        };
        let taken = config
            .bindings()
            .into_iter()
            .filter(|(_, combo)| config.enabled && !works(combo))
            .map(|(_, combo)| combo.to_string())
            .collect();
        Self { config, taken }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_older_versions_stay_as_they_were() {
        let old = r#"{"enabled":true,"playPause":"Ctrl+Alt+P","nextTrack":"","prevTrack":"","miniPlayer":""}"#;
        let config: GlobalShortcutsConfig = serde_json::from_str(old).unwrap();
        assert!(config.enabled);
        assert_eq!(config.bindings(), [("toggle", "Ctrl+Alt+P")]);
    }

    #[test]
    fn the_keys_the_page_records_are_understood() {
        // As `globalComboOf` in `shortcuts.ts` writes them.
        for combo in [
            "Ctrl+Alt+Up", "Ctrl+Shift+L", "Alt+1", "Ctrl+Alt+Space", "F9", "Shift+F13",
            "Ctrl+Numpad5", "Ctrl+Minus", "Ctrl+BracketLeft", "MediaPlayPause", "Cmd+Shift+K",
        ] {
            assert!(Shortcut::from_str(combo).is_ok(), "{combo}");
        }
    }

    #[test]
    fn one_combo_cannot_do_two_things() {
        let config = GlobalShortcutsConfig {
            like: "Ctrl+Alt+O".to_string(),
            ..Default::default()
        };
        assert!(check(&config).is_err());
    }
}
