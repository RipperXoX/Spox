//! Songs and artists the user does not want to hear. They are taken out of what plays next, and one
//! that starts all the same is skipped. Spotify keeps the artists, so they also count on the phone;
//! what it did not take stays here and is sent again later. It has no such list for songs: its apps
//! hide a song in one playlist only. Those stay here.

use super::{LocalAudioEngine, LOCAL_PLAYER_EVENT_NAME};
use crate::cache::CacheStore;
use crate::commands::AppState;
use crate::spotify::TrackItem;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Listener, Manager, State};
use tokio::sync::mpsc;

const SETTING: &str = "blocked_music";
const CHANGED_EVENT: &str = "spox://blocked";
const SKIPPED_EVENT: &str = "spox://blocked-skipped";
const ARTISTS: &str = "artistban";
/// Spotify knows what follows a moment after a song starts.
const LOOK_AHEAD_AFTER: Duration = Duration::from_millis(1500);
/// A change this close to the end of a song could reach the next one.
const END_IS_NEAR_MS: u64 = 6000;
/// Each skipped song costs a key, and Spotify gives out only so many.
const MOST_SKIPS: u32 = 12;
const REFRESH_EVERY: Duration = Duration::from_secs(30 * 60);
/// "Back" right before a song started means that the user came to it backwards.
const BACK_COUNTS_FOR: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedItem {
    pub uri: String,
    pub name: String,
    pub image_url: Option<String>,
    /// Spotify has it as well.
    #[serde(default)]
    synced: bool,
    /// Unblocked here, and Spotify does not know yet.
    #[serde(default)]
    removed: bool,
}

#[derive(Default)]
struct Wanted {
    /// The user asked for these songs themself.
    songs: HashSet<String>,
    /// An album or an artist the user started plays in full.
    everything: bool,
    went_back: Option<Instant>,
}

#[derive(Default)]
pub struct Blocked {
    items: Mutex<Vec<BlockedItem>>,
    wanted: Mutex<Wanted>,
    look: Mutex<Option<mpsc::UnboundedSender<News>>>,
    syncing: tokio::sync::Mutex<Option<Instant>>,
}

enum News {
    Song(Song),
    /// Something was blocked.
    Changed,
    /// Going back from this song may not have led anywhere.
    StillThere(String),
    LookAhead(u64),
    Connected,
}

#[derive(Debug, Clone, PartialEq)]
struct Song {
    uri: String,
    artist_uris: Vec<String>,
    name: String,
    duration_ms: u64,
    soloist: bool,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

fn is_artist(uri: &str) -> bool {
    uri.starts_with("spotify:artist:")
}

/// What Spotify has counts, except for what it was not told yet. New ones still lack their name.
fn merge(known: Vec<BlockedItem>, remote: &[String]) -> Vec<BlockedItem> {
    let on_spotify: HashSet<&str> = remote.iter().map(String::as_str).collect();
    let mut merged: Vec<BlockedItem> = known
        .into_iter()
        .filter_map(|mut item| {
            if !is_artist(&item.uri) {
                return Some(item);
            }
            let there = on_spotify.contains(item.uri.as_str());
            // Unblocked on the phone, or the unblocking arrived.
            if (item.synced && !there && !item.removed) || (item.removed && !there) {
                return None;
            }
            item.synced = there;
            Some(item)
        })
        .collect();
    let known: HashSet<String> = merged.iter().map(|item| item.uri.clone()).collect();
    merged.extend(remote.iter().filter(|uri| !known.contains(*uri)).map(|uri| BlockedItem {
        uri: uri.clone(),
        name: String::new(),
        image_url: None,
        synced: true,
        removed: false,
    }));
    merged
}

impl Blocked {
    pub fn load(&self, cache: &CacheStore) {
        let saved = cache.get_setting(SETTING).ok().flatten();
        *held(&self.items) = saved.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
    }

    fn shown(&self) -> Vec<BlockedItem> {
        held(&self.items).iter().filter(|item| !item.removed).cloned().collect()
    }

    fn is_empty(&self) -> bool {
        held(&self.items).iter().all(|item| item.removed)
    }

    fn names(&self, uri: &str, artist_uris: &[String]) -> bool {
        held(&self.items)
            .iter()
            .any(|item| !item.removed && (item.uri == uri || artist_uris.contains(&item.uri)))
    }

    /// A blocked song that the user did not ask for.
    fn applies(&self, uri: &str, artist_uris: &[String]) -> bool {
        if !self.names(uri, artist_uris) {
            return false;
        }
        let wanted = held(&self.wanted);
        !wanted.everything && !wanted.songs.contains(uri)
    }

    pub(super) fn is_unwanted(&self, song: &TrackItem) -> bool {
        self.applies(&song.uri, &song.artist_uris)
    }

    /// Called with everything the user starts.
    pub(super) fn starts(&self, context_uri: Option<&str>, track_uri: Option<&str>) {
        let mut wanted = held(&self.wanted);
        wanted.songs = track_uri.map(str::to_string).into_iter().collect();
        wanted.everything = context_uri.is_some_and(|uri| {
            uri.starts_with("spotify:album:") || uri.starts_with("spotify:artist:")
        });
    }

    pub(super) fn asked_for<'a>(&self, uris: impl IntoIterator<Item = &'a String>) {
        held(&self.wanted).songs.extend(uris.into_iter().cloned());
    }

    pub fn went_back(&self) {
        held(&self.wanted).went_back = Some(Instant::now());
    }

    fn is_going_back(&self) -> bool {
        held(&self.wanted).went_back.is_some_and(|at| at.elapsed() < BACK_COUNTS_FOR)
    }

    fn tell(&self, news: News) {
        if let Some(look) = held(&self.look).as_ref() {
            let _ = look.send(news);
        }
    }

    fn set(&self, uri: &str, name: String, image_url: Option<String>, blocked: bool) {
        {
            let mut items = held(&self.items);
            let known = items.iter().position(|item| item.uri == uri);
            match (known, blocked) {
                (Some(at), true) => items[at].removed = false,
                (Some(at), false) if !is_artist(uri) => {
                    items.remove(at);
                }
                // It may be on its way to Spotify just now.
                (Some(at), false) => (items[at].synced, items[at].removed) = (true, true),
                (None, true) => items.insert(
                    0,
                    BlockedItem { uri: uri.to_string(), name, image_url, synced: false, removed: false },
                ),
                (None, false) => {}
            }
        }
        if blocked {
            let mut wanted = held(&self.wanted);
            wanted.songs.clear();
            wanted.everything = false;
        }
    }

    /// Spotify took these. Its list says so as well, unless it cannot be read.
    fn arrived(&self, sent: &[(String, bool)]) {
        held(&self.items).retain_mut(|item| {
            if sent.iter().any(|(uri, blocked)| *uri == item.uri && *blocked != item.removed) {
                item.synced = true;
                return !item.removed;
            }
            true
        });
    }

    fn save(&self, cache: &CacheStore) {
        let json = serde_json::to_string(&*held(&self.items)).unwrap_or_default();
        if let Err(e) = cache.set_setting(SETTING, &json) {
            log::warn!("blocked music not saved: {e}");
        }
    }
}

fn show(app: &AppHandle, state: &AppState) {
    state.audio.blocked.save(&state.cache);
    let _ = app.emit(CHANGED_EVENT, state.audio.blocked.shown());
}

/// The list belongs to the account.
pub fn forget(app: &AppHandle) {
    let state = app.state::<AppState>();
    held(&state.audio.blocked.items).clear();
    show(app, &state);
}

impl LocalAudioEngine {
    async fn name_blocked(&self, artists: Vec<String>) -> HashMap<String, (String, Option<String>)> {
        let mut named = HashMap::new();
        for uri in artists {
            if let Ok((name, image)) = self.fetch_artist_name(&uri).await {
                named.insert(uri, (name, image));
            }
        }
        named
    }

    /// Takes what the user blocked out of the songs that follow.
    async fn leave_out_blocked(&self, soloist: bool) -> Result<(), String> {
        let (device, _) = self.active_player().await?;
        if !soloist && device != self.device_id {
            return Ok(());
        }
        self.take_out_of_queue(|song| self.blocked.is_unwanted(song)).await
    }
}

/// Sends what Spotify does not know yet and reads its list.
async fn sync(app: &AppHandle, even_if_recent: bool) {
    let state = app.state::<AppState>();
    let audio = &state.audio;
    let mut last = audio.blocked.syncing.lock().await;
    if !even_if_recent && last.is_some_and(|at| at.elapsed() < REFRESH_EVERY) {
        return;
    }
    let waiting: Vec<(String, bool)> = held(&audio.blocked.items)
        .iter()
        .filter(|item| is_artist(&item.uri) && item.synced == item.removed)
        .map(|item| (item.uri.clone(), !item.removed))
        .collect();
    for (uri, blocked) in &waiting {
        if let Err(e) = audio.spclient_set_collection_item(ARTISTS, uri, *blocked).await {
            log::warn!("blocked music not sent: {e}");
            return;
        }
    }
    let remote: Vec<String> = match audio.collection_uris(ARTISTS).await {
        Ok(artists) => {
            log::warn!("blocked on Spotify: {} artists", artists.len());
            artists.into_iter().filter(|uri| is_artist(uri)).collect()
        }
        Err(e) => {
            log::warn!("blocked music not read: {e}");
            audio.blocked.arrived(&waiting);
            show(app, &state);
            return;
        }
    };
    *last = Some(Instant::now());
    let unnamed: Vec<String> = {
        let mut items = held(&audio.blocked.items);
        *items = merge(std::mem::take(&mut *items), &remote);
        items.iter().filter(|item| item.name.is_empty()).map(|item| item.uri.clone()).collect()
    };
    if !unnamed.is_empty() {
        let mut named = audio.name_blocked(unnamed).await;
        for item in held(&audio.blocked.items).iter_mut() {
            if let Some((name, image)) = named.remove(&item.uri) {
                (item.name, item.image_url) = (name, image);
            }
        }
    }
    show(app, &state);
}

#[tauri::command]
pub fn get_blocked(state: State<'_, AppState>) -> Vec<BlockedItem> {
    state.audio.blocked.shown()
}

#[tauri::command]
pub fn set_blocked(
    app: AppHandle,
    state: State<'_, AppState>,
    uri: String,
    name: String,
    image_url: Option<String>,
    blocked: bool,
) -> Result<(), String> {
    let artist = is_artist(&uri);
    if !artist && !uri.starts_with("spotify:track:") {
        return Err("Yalnızca şarkılar ve sanatçılar engellenebilir.".to_string());
    }
    state.audio.blocked.set(&uri, name, image_url, blocked);
    show(&app, &state);
    if blocked {
        state.audio.blocked.tell(News::Changed);
    }
    if artist {
        tauri::async_runtime::spawn(async move { sync(&app, true).await });
    }
    Ok(())
}

fn texts(value: &Value) -> Vec<String> {
    let all = value.as_array().map_or(&[][..], Vec::as_slice);
    all.iter().filter_map(Value::as_str).map(str::to_string).collect()
}

/// The song in a message of this computer's player.
fn engine_song(message: &Value) -> Option<Song> {
    let status = &message["status"];
    let track = &status["currentTrack"];
    let uri = track["uri"].as_str()?;
    // Between two songs the address is already the one of the next.
    if status["currentTrackUri"].as_str() != Some(uri) {
        return None;
    }
    Some(Song {
        uri: uri.to_string(),
        artist_uris: texts(&track["artistUris"]),
        name: track["name"].as_str().unwrap_or("").to_string(),
        duration_ms: track["durationMs"].as_u64().unwrap_or(0),
        soloist: false,
    })
}

fn soloist_song(message: &Value) -> Option<Song> {
    let song = crate::soloist::song_of(&message["item"])?;
    Some(Song {
        uri: song.uri,
        artist_uris: song.artist_uris,
        name: song.name,
        duration_ms: song.duration_ms,
        soloist: true,
    })
}

/// Runs for the whole life of the app, because the page is gone while Spox is in the tray.
pub async fn keep_out(app: AppHandle) {
    let (tell, mut news) = mpsc::unbounded_channel();
    let state = app.state::<AppState>();
    let audio = &state.audio;
    *held(&audio.blocked.look) = Some(tell.clone());

    let (handle, to) = (app.clone(), tell.clone());
    app.listen_any(LOCAL_PLAYER_EVENT_NAME, move |event| {
        let nothing = handle.state::<AppState>().audio.blocked.is_empty();
        let started = event.payload().contains("\"eventType\":\"started\"");
        if nothing && !started {
            return;
        }
        let Ok(message) = serde_json::from_str::<Value>(event.payload()) else { return };
        if started {
            let _ = to.send(News::Connected);
        } else if let Some(song) = engine_song(&message) {
            let _ = to.send(News::Song(song));
        }
    });
    let (handle, to) = (app.clone(), tell.clone());
    app.listen_any(crate::soloist::EVENT, move |event| {
        let state = handle.state::<AppState>();
        if state.audio.blocked.is_empty() || !state.soloist.is_active() {
            return;
        }
        let message = serde_json::from_str::<Value>(event.payload()).ok();
        if let Some(song) = message.as_ref().and_then(soloist_song) {
            let _ = to.send(News::Song(song));
        }
    });

    let mut playing: Option<(Song, Instant)> = None;
    let mut skips = 0;
    let mut looks = 0;
    let look_ahead = |number: u64| {
        let tell = tell.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(LOOK_AHEAD_AFTER).await;
            let _ = tell.send(News::LookAhead(number));
        });
    };
    while let Some(news) = news.recv().await {
        let song = match news {
            News::Connected => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { sync(&app, false).await });
                continue;
            }
            News::LookAhead(number) => {
                let Some((song, since)) = playing.as_ref().filter(|_| number == looks) else { continue };
                let heard = since.elapsed().as_millis() as u64;
                let ends_soon = heard + END_IS_NEAR_MS > song.duration_ms;
                if !ends_soon && !others_choose(&state) {
                    if let Err(e) = audio.leave_out_blocked(song.soloist).await {
                        log::warn!("blocked songs stay in the queue: {e}");
                    }
                }
                continue;
            }
            News::Song(song) if playing.as_ref().is_some_and(|(last, _)| *last == song) => continue,
            News::Song(song) => {
                playing = Some((song.clone(), Instant::now()));
                looks += 1;
                look_ahead(looks);
                song
            }
            News::Changed => {
                looks += 1;
                look_ahead(looks);
                // Nothing was looked at while the list was empty.
                let now = audio.status().await.current_track;
                match (playing.as_ref(), now) {
                    (_, Some(track)) if audio.is_active_playback().await => {
                        let song = Song {
                            uri: track.uri,
                            artist_uris: track.artist_uris,
                            name: track.name,
                            duration_ms: track.duration_ms,
                            soloist: false,
                        };
                        playing = Some((song.clone(), Instant::now()));
                        song
                    }
                    (Some((song, _)), _) => song.clone(),
                    _ => continue,
                }
            }
            News::StillThere(uri) => match playing.as_ref() {
                Some((song, _)) if song.uri == uri => {
                    held(&audio.blocked.wanted).went_back = None;
                    song.clone()
                }
                _ => continue,
            },
        };
        if !audio.blocked.applies(&song.uri, &song.artist_uris) {
            skips = 0;
            continue;
        }
        if others_choose(&state) {
            continue;
        }
        skips += 1;
        let back = audio.blocked.is_going_back();
        let done = if skips > MOST_SKIPS {
            skips = 0;
            pause(&state, song.soloist).await
        } else {
            let _ = app.emit(SKIPPED_EVENT, &song.name);
            skip(&state, song.soloist, back).await
        };
        if let Err(e) = done {
            log::warn!("a blocked song plays: {e}");
        }
        if back {
            let tell = tell.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(LOOK_AHEAD_AFTER).await;
                let _ = tell.send(News::StillThere(song.uri));
            });
        }
    }
}

/// In a Jam and next to a friend the music is not the user's alone.
fn others_choose(state: &AppState) -> bool {
    state.audio.known_jam().is_some() || state.along.is_on()
}

async fn skip(state: &AppState, soloist: bool, back: bool) -> Result<(), String> {
    if soloist {
        let command = if back { "skip_prev" } else { "skip_next" };
        return state.soloist.send(command, serde_json::Map::new()).await;
    }
    let skipped = if back { state.audio.prev().await } else { state.audio.next().await };
    skipped.map_err(|e| e.to_string())
}

async fn pause(state: &AppState, soloist: bool) -> Result<(), String> {
    if soloist {
        return state.soloist.send("pause", serde_json::Map::new()).await;
    }
    state.audio.pause().await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SONG: &str = "spotify:track:a";
    const ARTIST: &str = "spotify:artist:x";

    fn item(uri: &str, synced: bool, removed: bool) -> BlockedItem {
        BlockedItem { uri: uri.into(), name: uri.into(), image_url: None, synced, removed }
    }

    #[test]
    fn the_list_of_spotify_counts_but_not_against_what_it_was_not_told() {
        let known = vec![
            item("spotify:artist:new", false, false),
            item("spotify:artist:both", true, false),
            item("spotify:artist:unblocked_on_phone", true, false),
            item("spotify:artist:unblocked_here", true, true),
            item("spotify:artist:gone", true, true),
            item("spotify:artist:arrived", false, false),
            item("spotify:track:song", false, false),
        ];
        let remote = ["both", "unblocked_here", "arrived", "from_phone"].map(|id| format!("spotify:artist:{id}"));
        let merged = merge(known, &remote);
        let state: Vec<(&str, bool, bool)> = merged
            .iter()
            .map(|i| (i.uri.rsplit(':').next().unwrap(), i.synced, i.removed))
            .collect();
        assert_eq!(
            state,
            [
                ("new", false, false),
                ("both", true, false),
                ("unblocked_here", true, true),
                ("arrived", true, false),
                ("song", false, false),
                ("from_phone", true, false),
            ]
        );
        assert!(merged[5].name.is_empty());
    }

    #[test]
    fn what_was_sent_is_not_sent_again() {
        let blocked = Blocked::default();
        *held(&blocked.items) = vec![item("a", false, false), item("b", true, true), item("c", true, true)];
        // "c" was unblocked while its blocking was on the way.
        blocked.arrived(&[("a".into(), true), ("b".into(), false), ("c".into(), true)]);
        let left: Vec<_> = held(&blocked.items).iter().map(|i| (i.uri.clone(), i.synced, i.removed)).collect();
        assert_eq!(left, [("a".to_string(), true, false), ("c".to_string(), true, true)]);
    }

    #[test]
    fn a_song_the_user_picks_plays_until_it_is_blocked_again() {
        let blocked = Blocked::default();
        let artists = [ARTIST.to_string()];
        assert!(blocked.is_empty() && !blocked.applies(SONG, &artists));
        blocked.set(ARTIST, "X".into(), None, true);
        assert!(blocked.applies(SONG, &artists));
        assert!(!blocked.applies(SONG, &["spotify:artist:y".into()]));

        blocked.starts(Some("spotify:playlist:p"), Some(SONG));
        assert!(!blocked.applies(SONG, &artists));
        assert!(blocked.applies("spotify:track:b", &artists));
        blocked.asked_for(&["spotify:track:b".to_string()]);
        assert!(!blocked.applies("spotify:track:b", &artists));

        blocked.starts(Some("spotify:album:z"), None);
        assert!(!blocked.applies(SONG, &artists));
        blocked.set(SONG, "A".into(), None, true);
        assert!(blocked.applies(SONG, &artists));

        blocked.set(SONG, String::new(), None, false);
        blocked.set(ARTIST, String::new(), None, false);
        assert!(blocked.is_empty() && blocked.shown().is_empty());
    }

    #[test]
    fn unblocking_waits_for_spotify() {
        let blocked = Blocked::default();
        *held(&blocked.items) = vec![item(ARTIST, true, false)];
        blocked.set(ARTIST, String::new(), None, false);
        assert!(blocked.shown().is_empty() && held(&blocked.items).len() == 1);
        blocked.set(ARTIST, String::new(), None, true);
        assert_eq!(blocked.shown().len(), 1);
    }

    #[test]
    fn reads_the_song_only_once_it_is_described() {
        let message = |uri: &str| {
            json!({ "eventType": "playing", "status": { "currentTrackUri": uri, "currentTrack": {
                "uri": SONG, "name": "A", "durationMs": 1000, "artistUris": [ARTIST],
            }}})
        };
        let song = engine_song(&message(SONG)).unwrap();
        assert_eq!((song.uri.as_str(), song.artist_uris.as_slice()), (SONG, &[ARTIST.to_string()][..]));
        assert!(engine_song(&message("spotify:track:b")).is_none());
    }
}
