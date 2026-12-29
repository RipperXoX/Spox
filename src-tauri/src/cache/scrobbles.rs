//! Which plays still have to go to Last.fm. The history itself is the outbox, so nothing is lost
//! while there is no internet, and a play is marked as soon as it has arrived.

use super::{CacheError, CacheStore};
use crate::spotify::TrackItem;
use rusqlite::params;

/// Last.fm's own rules: longer than half a minute, and half of it or four minutes heard.
const SHORTEST_MS: u64 = 30_000;
const ENOUGH_MS: u64 = 4 * 60_000;

const DONE: i64 = 1;
/// Skipped, or not music.
const NOT_WANTED: i64 = 2;

#[derive(Debug, Clone)]
pub struct Scrobble {
    pub row: i64,
    pub track: TrackItem,
    pub played_at: i64,
}

fn heard_enough(track: &TrackItem, heard_ms: u64) -> bool {
    track.duration_ms > SHORTEST_MS && heard_ms >= (track.duration_ms / 2).min(ENOUGH_MS)
}

fn is_music(track: &TrackItem) -> bool {
    !track.uri.starts_with("spotify:episode:") && !track.name.is_empty() && !track.artists.is_empty()
}

impl CacheStore {
    pub fn playing_now(&self) -> Option<TrackItem> {
        let current = self.listening.lock().ok()?;
        let song = current.as_ref().filter(|song| song.playing_since.is_some())?;
        is_music(&song.track).then(|| song.track.clone())
    }

    /// Plays since then that count and were not sent yet, oldest first.
    pub fn scrobbles_since(&self, unix_secs: i64, limit: usize) -> Result<Vec<Scrobble>, CacheError> {
        self.save_listening();
        let playing = self.listening.lock().map_err(|_| CacheError::LockPoisoned)?.as_ref().and_then(|s| s.row);
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, track_json, played_at, listened_ms FROM listening_history
             WHERE played_at >= ?1 AND scrobbled = 0 AND listened_ms IS NOT NULL ORDER BY played_at, id",
        )?;
        let rows = stmt.query_map(params![unix_secs], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get(2)?, row.get::<_, i64>(3)?))
        })?;
        let mut due = Vec::new();
        let mut not_wanted = Vec::new();
        for (row, json, played_at, heard) in rows.flatten() {
            let track = serde_json::from_str::<TrackItem>(&json).ok().filter(is_music);
            match track {
                Some(track) if heard_enough(&track, heard.max(0) as u64) => {
                    if due.len() < limit {
                        due.push(Scrobble { row, track, played_at });
                    }
                }
                // Only the song that plays now can still get there.
                _ if Some(row) != playing => not_wanted.push(row),
                _ => {}
            }
        }
        drop(stmt);
        for row in not_wanted {
            conn.execute("UPDATE listening_history SET scrobbled = ?1 WHERE id = ?2", params![NOT_WANTED, row])?;
        }
        Ok(due)
    }

    pub fn scrobbled(&self, sent: &[Scrobble]) -> Result<(), CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        for scrobble in sent {
            conn.execute("UPDATE listening_history SET scrobbled = ?1 WHERE id = ?2", params![DONE, scrobble.row])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::history::PlayedBy;
    use super::*;

    fn song(name: &str, seconds: u64) -> TrackItem {
        TrackItem {
            uri: format!("spotify:track:{name}"),
            name: name.to_string(),
            artists: vec!["Artist".to_string()],
            duration_ms: seconds * 1000,
            ..TrackItem::default()
        }
    }

    #[test]
    fn half_a_song_or_four_minutes() {
        assert!(heard_enough(&song("a", 200), 100_000));
        assert!(!heard_enough(&song("a", 200), 99_000));
        assert!(heard_enough(&song("long", 1_200), 240_000));
        assert!(!heard_enough(&song("short", 30), 30_000));
    }

    #[test]
    fn each_play_goes_out_once() {
        let dir = std::env::temp_dir().join(format!("spox-scrobbles-{}", rand::random::<u64>()));
        let store = CacheStore::open(&dir).unwrap();
        let add = |track: &TrackItem, played_at: i64, heard: i64| {
            let json = serde_json::to_string(track).unwrap();
            store.conn.lock().unwrap().execute(
                "INSERT INTO listening_history (track_uri, track_json, played_at, listened_ms) VALUES (?1, ?2, ?3, ?4)",
                params![track.uri, json, played_at, heard],
            ).unwrap();
        };
        add(&song("before", 200), 50, 200_000);
        add(&song("second", 200), 300, 200_000);
        add(&song("first", 200), 100, 150_000);
        add(&song("skipped", 200), 200, 5_000);
        let episode = TrackItem { uri: "spotify:episode:x".into(), ..song("episode", 2_000) };
        add(&episode, 400, 2_000_000);

        let names = |due: &[Scrobble]| due.iter().map(|s| s.track.name.clone()).collect::<Vec<_>>();
        let due = store.scrobbles_since(100, 50).unwrap();
        assert_eq!(names(&due), ["first", "second"]);
        // Offline: they stay.
        assert_eq!(names(&store.scrobbles_since(100, 1).unwrap()), ["first"]);
        store.scrobbled(&due[..1]).unwrap();
        assert_eq!(names(&store.scrobbles_since(100, 50).unwrap()), ["second"]);

        // The song on air is not given up although it has only begun.
        store.song_started(PlayedBy::Engine, &song("now", 200));
        store.song_plays(PlayedBy::Engine, true);
        assert_eq!(store.playing_now().unwrap().name, "now");
        assert_eq!(store.scrobbles_since(100, 50).unwrap().len(), 1);
        // From here on the clock adds nothing that would replace the time set below.
        store.song_plays(PlayedBy::Engine, false);
        store.save_listening();
        store.conn.lock().unwrap().execute(
            "UPDATE listening_history SET listened_ms = 150000 WHERE track_uri = 'spotify:track:now'", [],
        ).unwrap();
        assert_eq!(names(&store.scrobbles_since(100, 50).unwrap()), ["second", "now"]);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
