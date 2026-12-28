//! The texts that Spox shows itself: tray, taskbar, terminal, Discord and names in lists. They are
//! written in Turkish, which is also the key in the dictionary that the page uses for the engine.
//! Errors stay Turkish here, the page translates them when it shows them.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use tauri::{AppHandle, State};

use crate::cache::CacheStore;
use crate::commands::AppState;

const SETTING_LANGUAGE: &str = "language";

static ENGLISH: AtomicBool = AtomicBool::new(false);
static WORDS: OnceLock<HashMap<String, String>> = OnceLock::new();

fn words() -> &'static HashMap<String, String> {
    WORDS.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/lib/i18n/en-engine.json")).unwrap_or_default()
    })
}

pub fn tr(text: &'static str) -> &'static str {
    if !ENGLISH.load(Ordering::Relaxed) {
        return text;
    }
    words().get(text).map_or(text, String::as_str)
}

/// Fills `{0}`, `{1}` and so on. `{0:song|songs}` chooses by the number.
pub fn tr_with(text: &'static str, values: &[&dyn Display]) -> String {
    fill(tr(text), values)
}

fn fill(text: &str, values: &[&dyn Display]) -> String {
    let mut rest = text;
    let mut filled = String::new();
    while let Some((before, (gap, after))) = rest.split_once('{').and_then(|(b, a)| Some((b, a.split_once('}')?))) {
        let (at, forms) = gap.split_once(':').map_or((gap, None), |(at, forms)| (at, forms.split_once('|')));
        let value = at.parse().ok().and_then(|at: usize| values.get(at)).map(ToString::to_string).unwrap_or_default();
        filled.push_str(before);
        filled.push_str(match forms {
            Some((one, _)) if value == "1" => one,
            Some((_, many)) => many,
            None => &value,
        });
        rest = after;
    }
    filled + rest
}

pub fn use_saved(cache: &CacheStore) {
    let english = cache.get_setting(SETTING_LANGUAGE).ok().flatten().is_some_and(|saved| saved == "en");
    ENGLISH.store(english, Ordering::Relaxed);
}

/// For a command in the terminal, which is answered without the rest of Spox.
pub fn use_saved_on_disk() {
    let english = CacheStore::saved_setting(SETTING_LANGUAGE).is_some_and(|saved| saved == "en");
    ENGLISH.store(english, Ordering::Relaxed);
}

/// The page tells it each time it opens, because the choice is made there.
#[tauri::command]
pub fn set_language(app: AppHandle, state: State<'_, AppState>, language: String) -> Result<(), String> {
    let english = language == "en";
    if ENGLISH.swap(english, Ordering::Relaxed) == english {
        return Ok(());
    }
    let language = if english { "en" } else { "tr" };
    state.cache.set_setting(SETTING_LANGUAGE, language).map_err(|e| e.to_string())?;
    crate::system::translate_tray(&app).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_gaps_of_a_text() {
        assert_eq!(fill("{0} • {1} parça", &[&"Ada", &3]), "Ada • 3 parça");
        assert_eq!(fill("{0} {0:song|songs}!", &[&1]), "1 song!");
        assert_eq!(fill("{0} {0:song|songs}", &[&2]), "2 songs");
    }

    #[test]
    fn the_dictionary_can_be_read() {
        assert_eq!(words().get("Çıkış").map(String::as_str), Some("Quit"));
    }
}
