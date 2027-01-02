//! Lists that fill themselves from the listening history. They live in Spox. The user can have one
//! written to Spotify as well, into a playlist of its own that Spox keeps up to date.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::cache::history::{self, Play};
use crate::commands::AppState;
use crate::spotify::{PlaylistSummary, TrackItem};

const SETTING_LISTS: &str = "smart_lists";
const MOST_SONGS: usize = 200;
/// So often heard before that it was a favourite.
const FAVOURITE_AFTER: usize = 3;
const WRITE_EVERY: Duration = Duration::from_secs(60 * 60);
/// A playlist that Spotify does not find this often in a row was deleted, or is of another account.
const GONE_AFTER: usize = 3;
const FIRST_WRITE_AFTER: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    /// Liked songs that were not heard in the period.
    Forgotten,
    MostPlayed,
    /// Often heard before the period, not in it.
    Rediscover,
    /// Heard for the first time in the period.
    New,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Period {
    Days7,
    Days30,
    Days90,
    Days180,
    Days365,
    ThisMonth,
    ThisYear,
    All,
}

impl Period {
    /// When it begins, in Unix seconds.
    fn start(self, now: DateTime<Local>) -> i64 {
        let days = |days: i64| now.timestamp() - days * history::DAY_SECS;
        let midnight = |day: Option<NaiveDate>| {
            day.and_then(|day| day.and_hms_opt(0, 0, 0))
                .and_then(|at| Local.from_local_datetime(&at).earliest())
                .map_or(0, |at| at.timestamp())
        };
        match self {
            Period::Days7 => days(7),
            Period::Days30 => days(30),
            Period::Days90 => days(90),
            Period::Days180 => days(180),
            Period::Days365 => days(365),
            Period::ThisMonth => midnight(now.date_naive().with_day(1)),
            Period::ThisYear => midnight(NaiveDate::from_ymd_opt(now.year(), 1, 1)),
            Period::All => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartList {
    id: String,
    /// Empty when the page names it after its rule.
    #[serde(default)]
    name: String,
    rule: Rule,
    period: Period,
    #[serde(default)]
    liked_only: bool,
    limit: usize,
    /// The playlist on Spotify it is written to.
    #[serde(default)]
    playlist_id: Option<String>,
}

fn first_lists() -> Vec<SmartList> {
    let list = |id: &str, rule, period| SmartList {
        id: id.to_string(),
        name: String::new(),
        rule,
        period,
        liked_only: false,
        limit: 50,
        playlist_id: None,
    };
    vec![
        list("forgotten", Rule::Forgotten, Period::Days90),
        list("month", Rule::MostPlayed, Period::ThisMonth),
    ]
}

#[derive(Default)]
struct Heard {
    before: usize,
    within: usize,
    within_ms: u64,
    first: i64,
    last: i64,
}

/// The songs that fit the rule, best first. `plays` are newest first, and so are `liked`.
fn choose(list: &SmartList, plays: &[Play], liked: &[String], start: i64) -> Vec<String> {
    let mut heard: HashMap<&str, Heard> = HashMap::new();
    for play in history::really_heard(plays) {
        let song = heard.entry(&play.track.uri).or_default();
        if play.played_at >= start {
            song.within += 1;
            song.within_ms += play.heard_ms.unwrap_or(play.track.duration_ms);
        } else {
            song.before += 1;
        }
        song.first = if song.first == 0 { play.played_at } else { song.first.min(play.played_at) };
        song.last = song.last.max(play.played_at);
    }

    let mut found: Vec<String> = if list.rule == Rule::Forgotten {
        let last = |uri: &str| heard.get(uri).map_or(0, |song| song.last);
        // The oldest likes first among those that were never heard.
        let mut old: Vec<&String> = liked.iter().rev().filter(|uri| last(uri) < start || last(uri) == 0).collect();
        old.sort_by_key(|uri| last(uri));
        old.into_iter().cloned().collect()
    } else {
        let is_liked: HashSet<&String> = liked.iter().collect();
        let mut songs: Vec<(&str, Heard)> = heard
            .into_iter()
            .filter(|(uri, song)| {
                let fits = match list.rule {
                    Rule::MostPlayed => song.within > 0,
                    Rule::Rediscover => song.within == 0 && song.before >= FAVOURITE_AFTER,
                    _ => song.within > 0 && song.before == 0,
                };
                fits && (!list.liked_only || is_liked.contains(&uri.to_string()))
            })
            .collect();
        songs.sort_by(|(a_uri, a), (b_uri, b)| {
            let order = match list.rule {
                Rule::MostPlayed => (b.within, b.within_ms, b.last).cmp(&(a.within, a.within_ms, a.last)),
                Rule::Rediscover => (b.before, a.last).cmp(&(a.before, b.last)),
                _ => b.first.cmp(&a.first),
            };
            order.then_with(|| a_uri.cmp(b_uri))
        });
        songs.into_iter().map(|(uri, _)| uri.to_string()).collect()
    };
    let mut seen = HashSet::new();
    found.retain(|uri| uri.starts_with("spotify:track:") && seen.insert(uri.clone()));
    found.truncate(list.limit.clamp(1, MOST_SONGS));
    found
}

/// Songs that Spotify had to be asked for, so that a list can be looked at again for free.
static ASKED: LazyLock<Mutex<HashMap<String, TrackItem>>> = LazyLock::new(Default::default);

impl AppState {
    fn smart_lists(&self) -> Vec<SmartList> {
        match self.cache.get_setting(SETTING_LISTS).ok().flatten() {
            Some(json) => serde_json::from_str(&json).unwrap_or_default(),
            None => first_lists(),
        }
    }

    fn save_smart_lists(&self, lists: &[SmartList]) -> Result<(), String> {
        let json = serde_json::to_string(lists).map_err(|e| e.to_string())?;
        self.cache.set_setting(SETTING_LISTS, &json).map_err(|e| e.to_string())
    }

    fn change_smart_list(&self, id: &str, change: impl FnOnce(&mut SmartList)) -> Result<Vec<SmartList>, String> {
        let mut lists = self.smart_lists();
        change(lists.iter_mut().find(|list| list.id == id).ok_or("Bu akıllı liste artık yok.")?);
        self.save_smart_lists(&lists)?;
        Ok(lists)
    }

    async fn songs_for(&self, list: &SmartList) -> Result<(Vec<Play>, Vec<String>), String> {
        let liked = if list.liked_only || list.rule == Rule::Forgotten {
            let ids = self.audio.fetch_spclient_liked_track_ids().await?;
            ids.into_iter().map(|id| format!("spotify:track:{id}")).collect()
        } else {
            Vec::new()
        };
        let start = list.period.start(Local::now());
        // Those two rules compare with what was before.
        let from = if list.rule == Rule::MostPlayed { start } else { 0 };
        let mut plays = self.cache.plays_since(from);
        history::estimate_missing(&mut plays);
        let uris = choose(list, &plays, &liked, start);
        Ok((plays, uris))
    }

    async fn smart_tracks(&self, list: &SmartList) -> Result<Vec<TrackItem>, String> {
        let (plays, uris) = self.songs_for(list).await?;
        let mut known: HashMap<String, TrackItem> =
            plays.into_iter().map(|play| (play.track.uri.clone(), play.track)).collect();
        if let Ok(asked) = ASKED.lock() {
            for uri in &uris {
                if let Some(track) = asked.get(uri).filter(|_| !known.contains_key(uri)) {
                    known.insert(uri.clone(), track.clone());
                }
            }
        }
        let missing: Vec<String> = uris.iter().filter(|uri| !known.contains_key(*uri)).cloned().collect();
        if !missing.is_empty() {
            let found = self.audio.tracks_of(&missing).await?;
            if let Ok(mut asked) = ASKED.lock() {
                if asked.len() > 2 * MOST_SONGS {
                    asked.clear();
                }
                asked.extend(found.iter().map(|track| (track.uri.clone(), track.clone())));
            }
            known.extend(found.into_iter().map(|track| (track.uri.clone(), track)));
        }
        Ok(uris.iter().filter_map(|uri| known.get(uri).cloned()).collect())
    }

    async fn write_smart_list(&self, list: &SmartList) -> Result<(), String> {
        let Some(playlist_id) = &list.playlist_id else { return Ok(()) };
        let (_, uris) = self.songs_for(list).await?;
        // A new month or a deleted history does not empty the playlist before there is something new.
        if uris.is_empty() {
            return Ok(());
        }
        let written = self.audio.replace_playlist_tracks(playlist_id, uris).await;
        written.map_err(|e| format!("playlist {playlist_id}: {e}"))
    }
}

fn is_gone(error: &str) -> bool {
    error.contains("404 Not Found")
}

/// Keeps the playlists on Spotify up to date for as long as Spox is open.
pub async fn keep_written(app: AppHandle) {
    tokio::time::sleep(FIRST_WRITE_AFTER).await;
    let mut not_found: HashMap<String, usize> = HashMap::new();
    loop {
        let state = app.state::<AppState>();
        for list in state.smart_lists().iter().filter(|list| list.playlist_id.is_some()) {
            if !state.audio.is_running().await {
                break;
            }
            let Err(e) = state.write_smart_list(list).await else {
                not_found.remove(&list.id);
                continue;
            };
            log::warn!("smart list {:?}: {e}", list.rule);
            if !is_gone(&e) {
                continue;
            }
            let times = not_found.entry(list.id.clone()).or_default();
            *times += 1;
            if *times >= GONE_AFTER {
                not_found.remove(&list.id);
                // Unless the user linked it to another one meanwhile.
                let unlinked = state.change_smart_list(&list.id, |now| {
                    if now.playlist_id == list.playlist_id {
                        now.playlist_id = None;
                    }
                });
                log::warn!("smart list {:?}: no longer written to Spotify ({})", list.rule, unlinked.is_ok());
            }
        }
        tokio::time::sleep(WRITE_EVERY).await;
    }
}

#[tauri::command]
pub fn get_smart_lists(state: State<'_, AppState>) -> Vec<SmartList> {
    state.smart_lists()
}

/// Also used to look at a rule before it is saved.
#[tauri::command]
pub async fn get_smart_list_tracks(
    state: State<'_, AppState>,
    list: SmartList,
) -> Result<Vec<TrackItem>, String> {
    state.smart_tracks(&list).await
}

#[tauri::command]
pub async fn save_smart_list(
    state: State<'_, AppState>,
    list: SmartList,
) -> Result<Vec<SmartList>, String> {
    let mut lists = state.smart_lists();
    let saved = match lists.iter_mut().find(|known| known.id == list.id) {
        Some(known) => {
            // Only linking changes where it is written to.
            *known = SmartList { playlist_id: known.playlist_id.clone(), ..list };
            known.clone()
        }
        None => {
            lists.push(SmartList { playlist_id: None, ..list });
            return state.save_smart_lists(&lists).map(|()| lists);
        }
    };
    state.save_smart_lists(&lists)?;
    state.write_smart_list(&saved).await?;
    Ok(lists)
}

/// A playlist it was written to stays on Spotify.
#[tauri::command]
pub fn delete_smart_list(state: State<'_, AppState>, id: String) -> Result<Vec<SmartList>, String> {
    let mut lists = state.smart_lists();
    lists.retain(|list| list.id != id);
    state.save_smart_lists(&lists)?;
    Ok(lists)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Linked {
    lists: Vec<SmartList>,
    playlist: PlaylistSummary,
}

/// Makes a playlist on Spotify and writes the songs into it from now on.
#[tauri::command]
pub async fn link_smart_list(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<Linked, String> {
    let list = state.smart_lists().into_iter().find(|list| list.id == id);
    let list = list.ok_or("Bu akıllı liste artık yok.")?;
    if state.songs_for(&list).await?.1.is_empty() {
        return Err("Bu kurala uyan şarkı henüz yok.".to_string());
    }
    let playlist = crate::commands::playlists::new_playlist(&state, &name, "", None).await?;
    let lists = state.change_smart_list(&id, |list| list.playlist_id = Some(playlist.id.clone()))?;
    state.write_smart_list(&SmartList { playlist_id: Some(playlist.id.clone()), ..list }).await?;
    Ok(Linked { lists, playlist })
}

#[tauri::command]
pub fn unlink_smart_list(state: State<'_, AppState>, id: String) -> Result<Vec<SmartList>, String> {
    state.change_smart_list(&id, |list| list.playlist_id = None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_000_000;

    fn uri(name: &str) -> String {
        format!("spotify:track:{name}")
    }

    /// "a+5" was heard five seconds into the period, "a-5" five seconds before it.
    fn plays(text: &str) -> Vec<Play> {
        let mut plays: Vec<Play> = text
            .split_whitespace()
            .map(|play| {
                let at: i64 = play[1..].parse().unwrap();
                let track = TrackItem { uri: uri(&play[..1]), duration_ms: 200_000, ..TrackItem::default() };
                Play { track, played_at: START + at, heard_ms: Some(150_000) }
            })
            .collect();
        plays.sort_by_key(|play| std::cmp::Reverse(play.played_at));
        plays
    }

    fn chosen(rule: Rule, history: &str, liked: &str, change: impl FnOnce(&mut SmartList)) -> String {
        let mut list = SmartList { rule, ..first_lists().remove(0) };
        change(&mut list);
        let liked: Vec<String> = liked.chars().map(|c| uri(&c.to_string())).collect();
        let found = choose(&list, &plays(history), &liked, START);
        found.iter().filter_map(|uri| uri.chars().last()).collect()
    }

    #[test]
    fn forgotten_likes_leave_the_list_once_heard() {
        // c was never heard, a long ago, b lately.
        assert_eq!(chosen(Rule::Forgotten, "a-50 b+10", "abc", |_| ()), "ca");
        assert_eq!(chosen(Rule::Forgotten, "a-50 b+10 c+20", "abc", |_| ()), "a");
    }

    #[test]
    fn most_played_counts_only_the_period() {
        let history = "a-1 a-2 a-3 a+1 b+2 b+3 c+4 c+5 c+6";
        assert_eq!(chosen(Rule::MostPlayed, history, "", |_| ()), "cba");
        assert_eq!(chosen(Rule::MostPlayed, history, "a", |list| list.liked_only = true), "a");
        assert_eq!(chosen(Rule::MostPlayed, history, "", |list| list.limit = 2), "cb");
    }

    #[test]
    fn old_favourites_and_new_songs() {
        let history = "a-1 a-2 a-3 b-1 c-1 c-2 c-3 c+1 d+2 e+3";
        assert_eq!(chosen(Rule::Rediscover, history, "", |_| ()), "a");
        assert_eq!(chosen(Rule::New, history, "", |_| ()), "ed");
    }

    #[test]
    fn a_skipped_song_is_not_heard() {
        let mut history = plays("a+1 b+2");
        history[0].heard_ms = Some(4_000);
        let list = first_lists().remove(1);
        assert_eq!(choose(&list, &history, &[], START), [uri("a")]);
    }

    #[test]
    fn the_month_and_the_year_begin_at_midnight() {
        let now = Local.with_ymd_and_hms(2026, 5, 31, 13, 5, 0).unwrap();
        let start = |period: Period| Local.timestamp_opt(period.start(now), 0).unwrap();
        assert_eq!(start(Period::ThisMonth), Local.with_ymd_and_hms(2026, 5, 1, 0, 0, 0).unwrap());
        assert_eq!(start(Period::ThisYear), Local.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap());
        assert_eq!(now.timestamp() - Period::Days7.start(now), 7 * 86_400);
    }

    #[test]
    fn only_a_missing_playlist_counts_as_gone() {
        let gone = "playlist x: Requested entity was not found { Response status code: 404 Not Found }";
        assert!(is_gone(gone));
        assert!(!is_gone("playlist x: Service unavailable { Response status code: 503 Service Unavailable }"));
    }

    #[test]
    fn a_list_reads_what_the_page_sends() {
        let list: SmartList = serde_json::from_str(
            r#"{"id":"x","rule":"mostPlayed","period":"days30","likedOnly":true,"limit":25,"name":""}"#,
        )
        .unwrap();
        assert_eq!((list.rule, list.period, list.liked_only), (Rule::MostPlayed, Period::Days30, true));
        assert_eq!(list.playlist_id, None);
    }
}
