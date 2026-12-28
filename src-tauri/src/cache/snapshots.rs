//! The copies of playlists, a few for each.

use super::{CacheError, CacheStore};
use crate::audio::playlist_songs::ListedSong;
use chrono::Utc;
use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;

/// The oldest one makes room.
const KEPT_PER_LIST: i64 = 15;

pub(super) const TABLE: &str = "
    CREATE TABLE IF NOT EXISTS playlist_snapshots (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        playlist_id TEXT NOT NULL,
        name TEXT NOT NULL,
        revision TEXT NOT NULL,
        taken_at INTEGER NOT NULL,
        songs_json TEXT NOT NULL,
        song_count INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_playlist_snapshots ON playlist_snapshots (playlist_id, id DESC);";

pub struct Snapshot {
    pub id: i64,
    pub name: String,
    pub taken_at: i64,
    pub songs: Vec<ListedSong>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackedUp {
    pub playlist_id: String,
    pub name: String,
    pub taken_at: i64,
    pub count: i64,
}

fn read(row: &Row) -> rusqlite::Result<Snapshot> {
    let songs: String = row.get(3)?;
    Ok(Snapshot {
        id: row.get(0)?,
        name: row.get(1)?,
        taken_at: row.get(2)?,
        songs: serde_json::from_str(&songs).unwrap_or_default(),
    })
}

impl CacheStore {
    pub fn newest_revision(&self, playlist_id: &str) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        let sql = "SELECT revision FROM playlist_snapshots WHERE playlist_id = ?1 ORDER BY id DESC LIMIT 1";
        conn.query_row(sql, params![playlist_id], |row| row.get(0)).optional().ok().flatten()
    }

    pub fn add_snapshot(
        &self,
        playlist_id: &str,
        name: &str,
        revision: &str,
        songs: &[ListedSong],
    ) -> Result<(), CacheError> {
        let json = serde_json::to_string(songs)?;
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO playlist_snapshots (playlist_id, name, revision, taken_at, songs_json, song_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![playlist_id, name, revision, Utc::now().timestamp(), json, songs.len() as i64],
        )?;
        conn.execute(
            "DELETE FROM playlist_snapshots WHERE playlist_id = ?1 AND id NOT IN
             (SELECT id FROM playlist_snapshots WHERE playlist_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![playlist_id, KEPT_PER_LIST],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn snapshots(&self, playlist_id: &str) -> Result<Vec<Snapshot>, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, name, taken_at, songs_json FROM playlist_snapshots
             WHERE playlist_id = ?1 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![playlist_id], read)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn snapshot(&self, id: i64) -> Result<Option<Snapshot>, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let sql = "SELECT id, name, taken_at, songs_json FROM playlist_snapshots WHERE id = ?1";
        Ok(conn.query_row(sql, params![id], read).optional()?)
    }

    pub fn backed_up(&self) -> Result<Vec<BackedUp>, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT playlist_id, name, taken_at, song_count FROM playlist_snapshots
             WHERE id IN (SELECT MAX(id) FROM playlist_snapshots GROUP BY playlist_id)
             ORDER BY taken_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(BackedUp {
                playlist_id: row.get(0)?,
                name: row.get(1)?,
                taken_at: row.get(2)?,
                count: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_copies_of_each_list() {
        let dir = std::env::temp_dir().join(format!("spox-snapshots-{}", rand::random::<u64>()));
        let store = CacheStore::open(&dir).unwrap();
        let songs = |n: usize| vec![ListedSong { uri: "u".into(), ..ListedSong::default() }; n];
        store.add_snapshot("other", "Other", "r", &songs(1)).unwrap();
        for n in 0..20 {
            store.add_snapshot("a", &format!("A{n}"), &format!("r{n}"), &songs(n)).unwrap();
        }
        let kept = store.snapshots("a").unwrap();
        assert_eq!(kept.len(), KEPT_PER_LIST as usize);
        assert_eq!((kept[0].name.as_str(), kept[0].songs.len()), ("A19", 19));
        assert_eq!(store.newest_revision("a").as_deref(), Some("r19"));
        assert_eq!(store.newest_revision("none"), None);
        assert_eq!(store.snapshot(kept[3].id).unwrap().unwrap().songs.len(), 16);
        let lists = store.backed_up().unwrap();
        assert_eq!(lists.iter().map(|l| (l.name.as_str(), l.count)).collect::<Vec<_>>(), [("A19", 19), ("Other", 1)]);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
