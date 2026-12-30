//! The texts that Spox shows itself: tray, taskbar, terminal, Discord and names in lists. They are
//! written in Turkish, which is also the key in the dictionary that the page uses for the engine.
//! Errors stay Turkish here, the page translates them when it shows them.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use tauri::{AppHandle, State};

use crate::cache::CacheStore;
use crate::commands::AppState;

const SETTING_LANGUAGE: &str = "language";

macro_rules! languages {
    ($($code:literal),+) => {
        /// The same as in `languages.ts`, with their dictionaries.
        const LANGUAGES: &[(&str, &str)] =
            &[("tr", "{}"), $(($code, include_str!(concat!("../../src/lib/i18n/", $code, "/engine.json")))),+];
    };
}
languages!("en", "zh", "hi", "es", "ar", "fr", "bn", "pt", "ru", "id", "de", "ja");

const TURKISH: usize = 0;
const ENGLISH: usize = 1;

/// Its place in `LANGUAGES`.
static LANGUAGE: AtomicUsize = AtomicUsize::new(TURKISH);
static WORDS: [OnceLock<HashMap<String, String>>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];

fn words(language: usize) -> &'static HashMap<String, String> {
    WORDS[language].get_or_init(|| serde_json::from_str(LANGUAGES[language].1).unwrap_or_default())
}

fn place_of(code: &str) -> Option<usize> {
    LANGUAGES.iter().position(|(known, _)| *known == code)
}

/// The first language of the list that Spox speaks: "pt-PT" is "pt" here.
fn first_known(tags: impl Iterator<Item = String>) -> usize {
    tags.filter_map(|tag| place_of(&tag.split(['-', '_']).next()?.to_lowercase())).next().unwrap_or(ENGLISH)
}

fn of_system() -> usize {
    first_known(sys_locale::get_locales())
}

/// The language Spox speaks now, for example "en".
pub fn code() -> &'static str {
    LANGUAGES[LANGUAGE.load(Ordering::Relaxed)].0
}

pub fn tr(text: &'static str) -> &'static str {
    match LANGUAGE.load(Ordering::Relaxed) {
        TURKISH => text,
        language => words(language).get(text).map_or(text, String::as_str),
    }
}

/// Fills `{0}`, `{1}` and so on. `{0:song|songs}` chooses by the number.
pub fn tr_with(text: &'static str, values: &[&dyn Display]) -> String {
    fill(code(), tr(text), values)
}

/// Which of the texts goes with a number, as `plurals` in `languages.ts`. None is the last one.
fn plural(language: &str, number: &str) -> Option<usize> {
    let number: u64 = number.parse().ok()?;
    let (last, last_two) = (number % 10, number % 100);
    match language {
        "ru" if last == 1 && last_two != 11 => Some(0),
        "ru" if (2..=4).contains(&last) && !(12..=14).contains(&last_two) => Some(1),
        "ru" => None,
        "ar" => (3..=10).contains(&last_two).then_some(0),
        "fr" | "pt" | "hi" => (number < 2).then_some(0),
        _ => (number == 1).then_some(0),
    }
}

fn fill(language: &str, text: &str, values: &[&dyn Display]) -> String {
    let mut rest = text;
    let mut filled = String::new();
    while let Some((before, (gap, after))) = rest.split_once('{').and_then(|(b, a)| Some((b, a.split_once('}')?))) {
        let (at, forms) = gap.split_once(':').map_or((gap, None), |(at, forms)| (at, Some(forms)));
        let value = at.parse().ok().and_then(|at: usize| values.get(at)).map(ToString::to_string).unwrap_or_default();
        filled.push_str(before);
        filled.push_str(match forms {
            Some(forms) => plural(language, &value)
                .and_then(|at| forms.split('|').nth(at))
                .or_else(|| forms.rsplit('|').next())
                .unwrap_or_default(),
            None => &value,
        });
        rest = after;
    }
    filled + rest
}

fn use_choice(saved: Option<String>) {
    let language = saved.and_then(|code| place_of(&code)).unwrap_or_else(of_system);
    LANGUAGE.store(language, Ordering::Relaxed);
}

pub fn use_saved(cache: &CacheStore) {
    use_choice(cache.get_setting(SETTING_LANGUAGE).ok().flatten());
}

/// For a command in the terminal, which is answered without the rest of Spox.
pub fn use_saved_on_disk() {
    use_choice(CacheStore::saved_setting(SETTING_LANGUAGE));
}

#[tauri::command]
pub fn get_system_language() -> &'static str {
    LANGUAGES[of_system()].0
}

/// The page tells it each time it opens, because the choice is made there.
#[tauri::command]
pub fn set_language(app: AppHandle, state: State<'_, AppState>, language: String) -> Result<(), String> {
    let next = place_of(&language).ok_or("unknown language")?;
    let saved = state.cache.get_setting(SETTING_LANGUAGE).ok().flatten();
    if saved.as_ref() != Some(&language) {
        state.cache.set_setting(SETTING_LANGUAGE, &language).map_err(|e| e.to_string())?;
    }
    if LANGUAGE.swap(next, Ordering::Relaxed) == next {
        return Ok(());
    }
    crate::system::translate_tray(&app).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_gaps_of_a_text() {
        assert_eq!(fill("tr", "{0} • {1} parça", &[&"Ada", &3]), "Ada • 3 parça");
        assert_eq!(fill("en", "{0} {0:song|songs}!", &[&1]), "1 song!");
        assert_eq!(fill("en", "{0} {0:song|songs}", &[&2]), "2 songs");
    }

    #[test]
    fn chooses_the_plural_of_the_language() {
        let of = |language, text, number: u64| fill(language, text, &[&number]);
        let songs = "{0:песня|песни|песен}";
        for (number, text) in [(1, "песня"), (3, "песни"), (5, "песен"), (11, "песен"), (12, "песен"), (21, "песня")] {
            assert_eq!(of("ru", songs, number), text, "{number}");
        }
        for (number, text) in [(1, "b"), (2, "b"), (3, "a"), (10, "a"), (11, "b"), (103, "a")] {
            assert_eq!(of("ar", "{0:a|b}", number), text, "{number}");
        }
        assert_eq!(of("fr", "{0:titre|titres}", 0), "titre");
        assert_eq!(of("en", "{0:song|songs}", 0), "songs");
    }

    #[test]
    fn takes_the_first_language_it_speaks() {
        let first = |tags: &[&str]| LANGUAGES[first_known(tags.iter().map(ToString::to_string))].0;
        assert_eq!(first(&["pt-PT", "en-US"]), "pt");
        assert_eq!(first(&["zh-Hant-TW"]), "zh");
        assert_eq!(first(&["sv-SE", "de_DE"]), "de");
        assert_eq!(first(&["sv-SE"]), "en");
    }

    #[test]
    fn every_dictionary_can_be_read() {
        for (place, (code, _)) in LANGUAGES.iter().enumerate().skip(1) {
            assert!(words(place).get("Çıkış").is_some_and(|text| !text.is_empty()), "{code}");
        }
    }
}
