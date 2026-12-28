//! What was listened to and for how long. Every player on this computer reports here. The history
//! never leaves the computer and is kept until the user deletes it.

use super::CacheStore;
use crate::spotify::{DailyActivity, HistoryEntry, TopArtist, TopTrack, TrackItem};
use chrono::{DateTime, Local, NaiveDate, Utc};
use rusqlite::params;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Shorter than this, a song counts as skipped. Spotify draws the line at the same place.
const COUNTS_AFTER_MS: u64 = 30_000;
/// A crash loses at most this much.
const SAVE_EVERY_MS: u64 = 30_000;
/// The same song started again after this long is a new play.
const SAME_PLAY_WITHIN: Duration = Duration::from_secs(10 * 60);
pub const DAY_SECS: i64 = 86_400;

/// Only the player that started the song may say how it goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayedBy {
    Engine,
    Soloist,
    WebPlayer,
}

/// The song that is playing now.
pub(super) struct Listening {
    by: PlayedBy,
    pub(super) track: TrackItem,
    /// Not there before the song is really heard.
    pub(super) row: Option<i64>,
    heard_ms: u64,
    saved_ms: u64,
    pub(super) playing_since: Option<Instant>,
    last_report: Instant,
}

impl Listening {
    fn new(by: PlayedBy, track: TrackItem, now: Instant) -> Self {
        Self { by, track, row: None, heard_ms: 0, saved_ms: 0, playing_since: None, last_report: now }
    }

    /// Adds the time since the last report. The song's length is the most it can count, also when
    /// parts are heard twice or the computer slept.
    fn report(&mut self, playing: bool, now: Instant) {
        if let Some(since) = self.playing_since {
            let step = now.saturating_duration_since(since).as_millis() as u64;
            self.heard_ms = (self.heard_ms + step).min(self.track.duration_ms);
        }
        self.playing_since = playing.then_some(now);
        self.last_report = now;
    }

    /// Whether `track` is this song going on, such as after a reconnect.
    fn goes_on_as(&self, by: PlayedBy, track: &TrackItem, now: Instant) -> bool {
        self.by == by
            && self.track.uri == track.uri
            && now.saturating_duration_since(self.last_report) < SAME_PLAY_WITHIN
    }

    /// A player that does not announce the end of a song shows a repeat by being at the start again.
    fn starts_over(&self, position_ms: u64) -> bool {
        position_ms < 5_000 && self.heard_ms >= self.track.duration_ms / 10 * 8
    }
}

/// One play. `heard_ms` is missing for those from before it was measured.
#[derive(Debug, Clone)]
pub struct Play {
    pub track: TrackItem,
    pub played_at: i64,
    pub heard_ms: Option<u64>,
}

impl CacheStore {
    /// A song has been loaded. It enters the history once it plays.
    pub fn song_started(&self, by: PlayedBy, track: &TrackItem) {
        self.song_started_at(by, track, Instant::now());
    }

    fn song_started_at(&self, by: PlayedBy, track: &TrackItem, now: Instant) {
        let Ok(mut current) = self.listening.lock() else { return };
        if current.as_ref().is_some_and(|song| song.goes_on_as(by, track, now)) {
            return;
        }
        if let Some(mut last) = current.take() {
            last.report(false, now);
            self.save_play(&mut last);
        }
        *current = Some(Listening::new(by, track.clone(), now));
    }

    /// Called as often as the player says something. Writes only now and then.
    pub fn song_plays(&self, by: PlayedBy, playing: bool) {
        self.song_plays_at(by, playing, Instant::now());
    }

    fn song_plays_at(&self, by: PlayedBy, playing: bool, now: Instant) {
        let Ok(mut current) = self.listening.lock() else { return };
        let Some(song) = current.as_mut().filter(|song| song.by == by) else { return };
        let was_playing = song.playing_since.is_some();
        song.report(playing, now);
        let first = playing && song.row.is_none();
        let paused = was_playing && !playing;
        if first || paused || song.heard_ms >= song.saved_ms + SAVE_EVERY_MS {
            self.save_play(song);
        }
    }

    /// The song played to its end, so the same one again is a new play.
    pub fn song_ended(&self, by: PlayedBy) {
        let Ok(mut current) = self.listening.lock() else { return };
        if let Some(mut song) = current.take_if(|song| song.by == by) {
            song.report(false, Instant::now());
            self.save_play(&mut song);
        }
    }

    /// For players that only report their whole state.
    pub fn song_seen(&self, by: PlayedBy, track: &TrackItem, playing: bool, position_ms: u64) {
        let over = self.listening.lock().is_ok_and(|mut current| {
            current.as_mut().is_some_and(|song| {
                if song.by != by || song.track.uri != track.uri {
                    return false;
                }
                song.report(song.playing_since.is_some(), Instant::now());
                song.starts_over(position_ms)
            })
        });
        if over {
            self.song_ended(by);
        }
        self.song_started(by, track);
        self.song_plays(by, playing);
    }

    /// Writes down what has been heard so far, whoever plays.
    pub fn save_listening(&self) {
        let Ok(mut current) = self.listening.lock() else { return };
        if let Some(song) = current.as_mut() {
            song.report(song.playing_since.is_some(), Instant::now());
            self.save_play(song);
        }
    }

    fn save_play(&self, song: &mut Listening) {
        let Ok(conn) = self.conn.lock() else { return };
        if let Some(row) = song.row {
            if song.heard_ms == song.saved_ms {
                return;
            }
            let _ = conn.execute(
                "UPDATE listening_history SET listened_ms = ?1 WHERE id = ?2",
                params![song.heard_ms as i64, row],
            );
        } else {
            if song.playing_since.is_none() && song.heard_ms == 0 {
                return;
            }
            let Ok(json) = serde_json::to_string(&song.track) else { return };
            let started = Utc::now().timestamp() - (song.heard_ms / 1000) as i64;
            let added = conn.execute(
                "INSERT INTO listening_history (track_uri, track_json, played_at, listened_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![song.track.uri, json, started, song.heard_ms as i64],
            );
            if added.is_err() {
                return;
            }
            song.row = Some(conn.last_insert_rowid());
        }
        song.saved_ms = song.heard_ms;
    }

    /// The newest plays, newest first.
    pub fn recent_plays(&self, limit: usize) -> Vec<Play> {
        self.plays("ORDER BY played_at DESC, id DESC LIMIT ?1", limit as i64)
    }

    /// Every play since then, newest first.
    pub fn plays_since(&self, unix_secs: i64) -> Vec<Play> {
        self.plays("WHERE played_at >= ?1 ORDER BY played_at DESC, id DESC", unix_secs)
    }

    pub fn has_plays_before(&self, unix_secs: i64) -> bool {
        let Ok(conn) = self.conn.lock() else { return false };
        let sql = "SELECT EXISTS (SELECT 1 FROM listening_history WHERE played_at < ?1)";
        conn.query_row(sql, params![unix_secs], |row| row.get(0)).unwrap_or(false)
    }

    fn plays(&self, which: &str, value: i64) -> Vec<Play> {
        self.save_listening();
        let Ok(conn) = self.conn.lock() else { return Vec::new() };
        let sql = format!("SELECT track_json, played_at, listened_ms FROM listening_history {which}");
        let Ok(mut stmt) = conn.prepare(&sql) else { return Vec::new() };
        let rows = stmt.query_map(params![value], |row| {
            Ok((row.get::<_, String>(0)?, row.get(1)?, row.get::<_, Option<i64>>(2)?))
        });
        rows.map_or_else(
            |_| Vec::new(),
            |rows| {
                rows.flatten()
                    .filter_map(|(json, played_at, heard)| {
                        let track = serde_json::from_str(&json).ok()?;
                        Some(Play { track, played_at, heard_ms: heard.map(|ms| ms.max(0) as u64) })
                    })
                    .collect()
            },
        )
    }

    /// The song that plays right now is left out as well, or it would come back at once.
    pub fn clear_history(&self) -> Result<(), super::CacheError> {
        *self.listening.lock().map_err(|_| super::CacheError::LockPoisoned)? = None;
        let conn = self.conn.lock().map_err(|_| super::CacheError::LockPoisoned)?;
        conn.execute("DELETE FROM listening_history", [])?;
        Ok(())
    }
}

/// Fills in the time for plays from before it was measured: until the next song began, at most the
/// whole song. `plays` are newest first.
pub fn estimate_missing(plays: &mut [Play]) {
    let mut next_start: Option<i64> = None;
    for play in plays {
        if play.heard_ms.is_none() {
            let gap = next_start.map_or(u64::MAX, |next| {
                ((next - play.played_at).max(0) as u64).saturating_mul(1000)
            });
            play.heard_ms = Some(gap.min(play.track.duration_ms));
        }
        next_start = Some(play.played_at);
    }
}

/// Leaves out the songs that were skipped.
pub fn really_heard(plays: &[Play]) -> impl Iterator<Item = &Play> {
    plays.iter().filter(|play| {
        play.heard_ms.unwrap_or(play.track.duration_ms)
            >= COUNTS_AFTER_MS.min(play.track.duration_ms / 2)
    })
}

/// Adds what Spotify knows from other devices. It reports a play at its end or its start, so one
/// that was measured here is recognised within the length of the song.
pub fn add_from_spotify(plays: &mut Vec<Play>, remote: Vec<HistoryEntry>) {
    let here = plays.len();
    for entry in remote {
        let within = 120 + (entry.track.duration_ms / 1000) as i64;
        let known = plays[..here].iter().any(|play| {
            play.track.uri == entry.track.uri && (play.played_at - entry.played_at).abs() < within
        });
        if !known {
            let heard_ms = Some(entry.track.duration_ms);
            plays.push(Play { track: entry.track, played_at: entry.played_at, heard_ms });
        }
    }
    plays.sort_by_key(|play| std::cmp::Reverse(play.played_at));
}

pub struct Summary {
    pub plays: usize,
    pub minutes: u64,
    pub artists: usize,
    pub top_artists: Vec<TopArtist>,
    pub top_tracks: Vec<TopTrack>,
}

fn heard_ms(play: &Play) -> u64 {
    play.heard_ms.unwrap_or(play.track.duration_ms)
}

fn minutes(ms: u64) -> u64 {
    (ms + 30_000) / 60_000
}

/// The most played artists and songs, at most `top` of each.
pub fn summarize(plays: &[Play], top: usize) -> Summary {
    // The newest play to take the picture from, and the artist's place among its artists.
    let mut artists: HashMap<&str, (&Play, usize, usize, u64)> = HashMap::new();
    let mut tracks: HashMap<&str, (&Play, usize)> = HashMap::new();
    let mut count = 0;
    for play in really_heard(plays) {
        count += 1;
        for (place, name) in play.track.artists.iter().enumerate() {
            let artist = artists.entry(name).or_insert((play, place, 0, 0));
            // The cover of an own song fits better than that of a guest appearance.
            if place < artist.1 {
                (artist.0, artist.1) = (play, place);
            }
            artist.2 += 1;
            artist.3 += heard_ms(play);
        }
        tracks.entry(&play.track.uri).or_insert((play, 0)).1 += 1;
    }
    let artist_count = artists.len();
    // The name decides between equals, so that the order does not change by itself.
    let mut artists: Vec<_> = artists.into_iter().collect();
    artists.sort_by_key(|&(name, (_, _, n, ms))| (std::cmp::Reverse((n, ms)), name));
    let mut tracks: Vec<_> = tracks.into_values().collect();
    tracks.sort_by_key(|&(play, n)| (std::cmp::Reverse(n), &play.track.name, &play.track.uri));
    Summary {
        plays: count,
        // Skipped songs were still heard for a moment.
        minutes: minutes(plays.iter().map(heard_ms).sum()),
        artists: artist_count,
        top_artists: artists
            .into_iter()
            .take(top)
            .map(|(name, (play, place, plays, ms))| TopArtist {
                name: name.to_string(),
                uri: play.track.artist_uris.get(place).filter(|uri| !uri.is_empty()).cloned(),
                image_url: play.track.album_image_url.clone(),
                plays,
                minutes: minutes(ms),
            })
            .collect(),
        top_tracks: tracks
            .into_iter()
            .take(top)
            .map(|(play, plays)| TopTrack { track: play.track.clone(), plays })
            .collect(),
    }
}

/// What was heard on each of the last days, today last.
pub fn by_day(plays: &[Play], today: NaiveDate, days: i64) -> Vec<DailyActivity> {
    let day_of = |play: &Play| {
        DateTime::from_timestamp(play.played_at, 0).map(|at| at.with_timezone(&Local).date_naive())
    };
    let mut heard: HashMap<NaiveDate, (usize, u64)> = HashMap::new();
    for play in plays {
        if let Some(day) = day_of(play) {
            heard.entry(day).or_default().1 += heard_ms(play);
        }
    }
    for day in really_heard(plays).filter_map(day_of) {
        heard.entry(day).or_default().0 += 1;
    }
    (0..days)
        .rev()
        .map(|ago| {
            let day = today - chrono::Duration::days(ago);
            let (count, ms) = heard.get(&day).copied().unwrap_or_default();
            DailyActivity { date: day.to_string(), count, minutes: minutes(ms) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use PlayedBy::{Engine, Soloist};

    fn song(name: &str, secs: u64) -> TrackItem {
        serde_json::from_value(serde_json::json!({
            "id": name, "uri": format!("spotify:track:{name}"), "name": name,
            "artists": [format!("artist of {name}")], "albumName": "", "albumImageUrl": null,
            "durationMs": secs * 1000, "explicit": false,
        }))
        .unwrap()
    }

    struct Store(CacheStore, std::path::PathBuf);

    impl Store {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("spox-history-{}", rand::random::<u64>()));
            Self(CacheStore::open(&dir).unwrap(), dir)
        }

        fn heard(&self) -> Vec<(String, u64)> {
            let plays = self.0.recent_plays(100);
            plays.into_iter().map(|p| (p.track.name, p.heard_ms.unwrap() / 1000)).collect()
        }
    }

    impl Drop for Store {
        fn drop(&mut self) {
            // Windows only deletes the file once the database is closed.
            if let Ok(mut conn) = self.0.conn.lock() {
                *conn = Connection::open_in_memory().unwrap();
            }
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    fn after(start: Instant, secs: u64) -> Instant {
        start + Duration::from_secs(secs)
    }

    #[test]
    fn counts_only_the_time_that_was_heard() {
        let store = Store::new();
        let t = Instant::now();
        store.0.song_started_at(Engine, &song("a", 200), t);
        store.0.song_plays_at(Engine, true, t);
        store.0.song_plays_at(Engine, false, after(t, 5));
        store.0.song_plays_at(Engine, true, after(t, 100));
        store.0.song_plays_at(Engine, false, after(t, 107));
        assert_eq!(store.heard(), [("a".to_string(), 12)]);
    }

    #[test]
    fn a_song_that_never_played_is_not_in_the_history() {
        let store = Store::new();
        let t = Instant::now();
        store.0.song_started_at(Engine, &song("a", 200), t);
        store.0.song_plays_at(Engine, false, after(t, 5));
        store.0.song_started_at(Engine, &song("b", 200), after(t, 6));
        assert!(store.heard().is_empty());
    }

    #[test]
    fn sleep_counts_as_the_song_at_most() {
        let store = Store::new();
        let t = Instant::now();
        store.0.song_started_at(Engine, &song("a", 200), t);
        store.0.song_plays_at(Engine, true, t);
        store.0.song_plays_at(Engine, false, after(t, 30_000));
        assert_eq!(store.heard(), [("a".to_string(), 200)]);
    }

    #[test]
    fn a_reconnect_goes_on_with_the_same_play() {
        let store = Store::new();
        let t = Instant::now();
        store.0.song_started_at(Engine, &song("a", 200), t);
        store.0.song_plays_at(Engine, true, t);
        store.0.song_plays_at(Engine, false, after(t, 50));
        store.0.song_started_at(Engine, &song("a", 200), after(t, 60));
        store.0.song_plays_at(Engine, true, after(t, 60));
        store.0.song_plays_at(Engine, false, after(t, 90));
        assert_eq!(store.heard(), [("a".to_string(), 80)]);
    }

    #[test]
    fn a_repeated_song_is_a_new_play() {
        let store = Store::new();
        let a = song("a", 200);
        store.0.song_started(Engine, &a);
        store.0.song_plays(Engine, true);
        store.0.song_ended(Engine);
        store.0.song_started(Engine, &a);
        store.0.song_plays(Engine, true);
        assert_eq!(store.heard().len(), 2);

        // Soloist only shows that it is at the start again.
        let t = Instant::now();
        store.0.song_started_at(Soloist, &a, t);
        store.0.listening.lock().unwrap().as_mut().unwrap().heard_ms = 190_000;
        store.0.song_seen(Soloist, &a, true, 1_000);
        assert_eq!(store.heard().len(), 4);
        // Going back early in a song is no repeat.
        store.0.song_seen(Soloist, &a, true, 1_000);
        assert_eq!(store.heard().len(), 4);
    }

    #[test]
    fn a_player_cannot_stop_the_song_of_another() {
        let store = Store::new();
        let t = Instant::now();
        store.0.song_started_at(Soloist, &song("a", 200), t);
        store.0.song_plays_at(Soloist, true, t);
        store.0.song_plays_at(Engine, false, after(t, 5));
        store.0.song_plays_at(Soloist, false, after(t, 40));
        assert_eq!(store.heard(), [("a".to_string(), 40)]);
    }

    #[test]
    fn keeps_and_counts_far_more_than_five_hundred() {
        let store = Store::new();
        let now = Utc::now().timestamp();
        {
            let conn = store.0.conn.lock().unwrap();
            for i in 0..1000_i64 {
                // Every fifth song is skipped after five seconds. The last 100 are too old.
                let (name, heard) = if i % 5 == 0 { ("skipped", 5_000) } else { ("liked", 180_000) };
                let at = if i < 900 { now - i * 600 } else { now - 31 * DAY_SECS - i };
                conn.execute(
                    "INSERT INTO listening_history (track_uri, track_json, played_at, listened_ms)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![name, serde_json::to_string(&song(name, 180)).unwrap(), at, heard],
                )
                .unwrap();
            }
        }
        store.0.song_started(Engine, &song("new", 180));
        store.0.song_plays(Engine, true);
        assert_eq!(store.0.recent_plays(5000).len(), 1001);

        let plays = store.0.plays_since(now - 30 * DAY_SECS);
        let summary = summarize(&plays, 5);
        assert_eq!(summary.plays, 720);
        assert_eq!(summary.minutes, 720 * 3 + 180 * 5 / 60);
        // The skipped song is in neither list.
        assert_eq!((summary.artists, summary.top_artists.len(), summary.top_tracks.len()), (1, 1, 1));
        let artist = &summary.top_artists[0];
        assert_eq!((artist.name.as_str(), artist.plays, artist.minutes), ("artist of liked", 720, 2160));
        assert_eq!((summary.top_tracks[0].track.name.as_str(), summary.top_tracks[0].plays), ("liked", 720));

        store.0.clear_history().unwrap();
        store.0.song_plays(Engine, true);
        assert!(store.heard().is_empty());
    }

    #[test]
    fn older_plays_get_the_time_until_the_next_song() {
        let play = |name, played_at, heard_ms| Play { track: song(name, 200), played_at, heard_ms };
        let mut plays = vec![
            play("last", 1_000, None),
            play("measured", 900, Some(7_000)),
            play("skipped", 890, None),
            play("whole", 100, None),
        ];
        estimate_missing(&mut plays);
        let heard: Vec<u64> = plays.iter().map(|p| p.heard_ms.unwrap() / 1000).collect();
        assert_eq!(heard, [200, 7, 10, 200]);
        let names: Vec<&str> = really_heard(&plays).map(|p| p.track.name.as_str()).collect();
        assert_eq!(names, ["last", "whole"]);
    }

    #[test]
    fn spotify_only_adds_plays_from_elsewhere() {
        let mut plays = vec![Play { track: song("a", 200), played_at: 1_000, heard_ms: Some(9_000) }];
        let entry = |name, played_at| HistoryEntry { track: song(name, 200), played_at };
        add_from_spotify(&mut plays, vec![entry("a", 1_205), entry("b", 5_000), entry("b", 4_900)]);
        let found: Vec<(&str, i64)> =
            plays.iter().map(|p| (p.track.name.as_str(), p.played_at)).collect();
        assert_eq!(found, [("b", 5_000), ("b", 4_900), ("a", 1_000)]);
    }

    #[test]
    fn the_days_end_today() {
        let now = Local::now();
        let at = |days: i64| (now - chrono::Duration::days(days)).timestamp();
        let play = |days, heard| Play { track: song("a", 200), played_at: at(days), heard_ms: Some(heard) };
        let plays = [play(0, 100_000), play(0, 20_000), play(6, 100_000), play(7, 100_000)];
        let week = by_day(&plays, now.date_naive(), 7);
        assert_eq!(week.iter().map(|d| d.count).collect::<Vec<_>>(), [1, 0, 0, 0, 0, 0, 1]);
        // The skipped song adds its time to the day all the same.
        assert_eq!(week[6].minutes, 2);
        assert_eq!(week[6].date, now.date_naive().to_string());
        assert_eq!(by_day(&plays, now.date_naive(), 30).len(), 30);
    }

    #[test]
    fn a_history_from_an_older_version_survives() {
        let dir = std::env::temp_dir().join(format!("spox-history-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = Connection::open(dir.join("spox_cache.db")).unwrap();
        old.execute_batch(
            "CREATE TABLE listening_history (id INTEGER PRIMARY KEY AUTOINCREMENT,
                 track_uri TEXT NOT NULL, track_json TEXT NOT NULL, played_at INTEGER NOT NULL);",
        )
        .unwrap();
        old.execute(
            "INSERT INTO listening_history (track_uri, track_json, played_at) VALUES ('u', ?1, 5)",
            params![serde_json::to_string(&song("old", 200)).unwrap()],
        )
        .unwrap();
        drop(old);
        let store = Store(CacheStore::open(&dir).unwrap(), dir);
        let plays = store.0.recent_plays(10);
        assert_eq!((plays.len(), plays[0].heard_ms), (1, None));
    }

    #[test]
    fn a_song_counts_for_everyone_on_it() {
        let play = |name: &str, artists: &[&str]| {
            let mut track = song(name, 200);
            track.artists = artists.iter().map(ToString::to_string).collect();
            track.artist_uris = artists.iter().map(|artist| format!("spotify:artist:{artist}")).collect();
            track.album_image_url = Some(name.to_string());
            Play { track, played_at: 0, heard_ms: None }
        };
        let plays = [play("together", &["a", "b"]), play("own", &["b"])];
        let top = summarize(&plays, 5).top_artists;
        assert_eq!((top[0].name.as_str(), top[0].plays, top[0].minutes), ("b", 2, 7));
        assert_eq!(top[0].uri.as_deref(), Some("spotify:artist:b"));
        assert_eq!(top[0].image_url.as_deref(), Some("own"));
        assert_eq!((top[1].name.as_str(), top[1].plays), ("a", 1));
    }
}
