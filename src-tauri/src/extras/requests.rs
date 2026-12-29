//! Songs that viewers ask for, on Twitch or on Kick. They wait here until the user lets them in.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::AppState;
use crate::spotify::TrackItem;

const REQUESTS_EVENT: &str = "spox://song-requests";
/// A song got into the queue without the page, which has to load the queue again.
const QUEUED_EVENT: &str = "spox://song-request-queued";
const PER: Duration = Duration::from_secs(60 * 60);
const MOST_WAITING: usize = 50;
const LONGEST_REQUEST: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Twitch,
    Kick,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SongRequest {
    id: u64,
    user: String,
    source: Source,
    track: TrackItem,
    /// Paid with channel points on Kick, which has to hear what became of it.
    #[serde(skip)]
    redemption: Option<String>,
}

#[derive(Default)]
struct Waiting {
    list: Vec<SongRequest>,
    /// When each person asked.
    asked: HashMap<String, Vec<Instant>>,
    last_id: u64,
}

impl Waiting {
    fn may_ask(&mut self, user_id: &str, limit: usize, now: Instant) -> bool {
        self.asked.retain(|_, times| {
            times.retain(|&at| now.saturating_duration_since(at) < PER);
            !times.is_empty()
        });
        self.list.len() < MOST_WAITING && self.asked.get(user_id).map_or(0, Vec::len) < limit
    }

    fn push(&mut self, user: &str, source: Source, track: TrackItem, redemption: Option<String>) {
        self.last_id += 1;
        self.list.push(SongRequest { id: self.last_id, user: user.to_string(), source, track, redemption });
    }

    /// `false` when it is over the limit or the song waits already.
    fn add(&mut self, user_id: &str, user: &str, track: TrackItem, limit: usize, now: Instant) -> bool {
        if !self.may_ask(user_id, limit, now) || self.list.iter().any(|r| r.track.uri == track.uri) {
            return false;
        }
        self.asked.entry(user_id.to_string()).or_default().push(now);
        self.push(user, Source::Twitch, track, None);
        true
    }
}

#[derive(Default)]
pub struct SongRequests {
    waiting: Mutex<Waiting>,
}

impl SongRequests {
    fn list(&self) -> Vec<SongRequest> {
        self.waiting.lock().map(|w| w.list.clone()).unwrap_or_default()
    }

    fn change<T>(&self, app: &AppHandle, change: impl FnOnce(&mut Waiting) -> (bool, T)) -> Option<T> {
        let (changed, result) = change(&mut *self.waiting.lock().ok()?);
        if changed {
            let _ = app.emit(REQUESTS_EVENT, self.list());
        }
        Some(result)
    }

    pub fn may_ask(&self, user_id: &str, limit: usize) -> bool {
        self.waiting.lock().is_ok_and(|mut w| w.may_ask(user_id, limit, Instant::now()))
    }

    pub fn add_from_chat(&self, app: &AppHandle, user_id: &str, user: &str, track: TrackItem, limit: usize) {
        self.change(app, |w| (w.add(user_id, user, track, limit, Instant::now()), ()));
    }

    pub fn has_room(&self) -> bool {
        self.waiting.lock().is_ok_and(|w| w.list.len() < MOST_WAITING)
    }

    pub fn has_redemption(&self, redemption: &str) -> bool {
        self.list().iter().any(|r| r.redemption.as_deref() == Some(redemption))
    }

    pub fn add_redemption(&self, app: &AppHandle, redemption: String, user: &str, track: TrackItem) {
        self.change(app, |w| {
            w.push(user, Source::Kick, track, Some(redemption));
            (true, ())
        });
    }

    /// Takes away those that were decided on Kick itself.
    pub fn keep_redemptions(&self, app: &AppHandle, open: impl Fn(&str) -> bool) {
        self.change(app, |w| {
            let before = w.list.len();
            w.list.retain(|r| r.redemption.as_deref().is_none_or(&open));
            (w.list.len() != before, ())
        });
    }
}

pub fn announce_queued(app: &AppHandle, user: &str, track: &TrackItem) {
    let _ = app.emit(QUEUED_EVENT, serde_json::json!({ "user": user, "name": track.name }));
}

/// `None` when there is no such song.
pub async fn find_song(app: &AppHandle, wanted: &str) -> Result<Option<TrackItem>, String> {
    let state = app.state::<AppState>();
    if crate::audio::links::is_link(wanted) {
        let uri = state.audio.playable_uri(wanted).await?;
        if !uri.starts_with("spotify:track:") {
            return Ok(None);
        }
        return Ok(state.audio.tracks_of(&[uri]).await?.into_iter().next());
    }
    let words: String = wanted.chars().take(LONGEST_REQUEST).collect();
    Ok(crate::commands::discover::search_spotify(state, words, Some(5)).await?.tracks.into_iter().next())
}

#[tauri::command]
pub fn get_song_requests(state: State<'_, AppState>) -> Vec<SongRequest> {
    state.requests.list()
}

/// Takes requests off the list, `accepted` ones are in the queue by now. Without an id all go.
#[tauri::command]
pub fn close_song_requests(app: AppHandle, state: State<'_, AppState>, id: Option<u64>, accepted: bool) {
    let closed = state.requests.change(&app, |w| {
        let (closed, left) = std::mem::take(&mut w.list).into_iter().partition(|r| id.is_none_or(|id| r.id == id));
        w.list = left;
        (true, closed)
    });
    let paid: Vec<String> = closed.unwrap_or_default().into_iter().filter_map(|r| r.redemption).collect();
    super::kick::answer(&app, paid, accepted);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(uri: &str) -> TrackItem {
        TrackItem { uri: uri.into(), ..TrackItem::default() }
    }

    #[test]
    fn a_request_over_the_limit_does_not_get_in() {
        let mut waiting = Waiting::default();
        let start = Instant::now();
        assert!(waiting.add("1", "Ada", song("a"), 2, start));
        assert!(!waiting.add("2", "Ece", song("a"), 2, start), "waits already");
        assert!(waiting.add("1", "Ada", song("b"), 2, start));
        assert!(!waiting.add("1", "Ada", song("c"), 2, start));
        assert!(waiting.add("2", "Ece", song("c"), 2, start));
        // Letting a song in does not make room for another one, the next hour does.
        waiting.list.clear();
        assert!(!waiting.add("1", "Ada", song("d"), 2, start));
        assert!(waiting.add("1", "Ada", song("d"), 2, start + PER));
        assert_eq!(waiting.list[0].id, 4);
    }
}
