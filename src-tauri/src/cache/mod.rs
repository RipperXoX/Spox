//! SQLite metadata cache, persistent app settings, and 250 MB bounded LRU album-art disk cache.

use chrono::Utc;
use reqwest::Client;
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use thiserror::Error;

pub const SETTING_SPOTIFY_CLIENT_ID: &str = "spotify_client_id";
pub const SETTING_AUDIO_CACHE_LIMIT_MB: &str = "audio_cache_limit_mb";
/// Set once every recorded download was looked up on disk, so a missing one is really missing.
pub const SETTING_DOWNLOADS_CHECKED: &str = "downloads_checked_v1";
pub const SETTING_AUDIO_OUTPUT_DEVICE: &str = "audio_output_device";
pub const SETTING_LOCAL_MUSIC_FOLDERS: &str = "local_music_folders";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedTrackRecord {
    pub track_id: String,
    pub track_uri: String,
    pub track_json: String,
    pub file_size_bytes: u64,
    pub has_lyrics: bool,
    pub has_cover: bool,
    pub downloaded_at: i64,
    /// `None` for downloads made before the quality was recorded.
    pub bitrate_kbps: Option<u16>,
}
const COVER_CACHE_MAX_BYTES: u64 = 250 * 1024 * 1024; // 250 MB hard cap
const COVER_CACHE_TARGET_BYTES: u64 = 220 * 1024 * 1024; // Evict down to 220 MB to avoid thrashing

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("Veritabanı hatası: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Dosya sistemi hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serileştirme hatası: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Ağ hatası: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Önbellek kilidi alınamadı")]
    LockPoisoned,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub db_path: String,
    pub cached_entries: i64,
    pub db_size_bytes: u64,
    pub cover_count: i64,
    pub cover_size_bytes: u64,
}

pub struct CacheStore {
    conn: Mutex<Connection>,
    db_path: PathBuf,
    covers_dir: PathBuf,
    clear_epoch: AtomicU64,
    tmp_seq: AtomicU64,
}

impl CacheStore {
    pub fn open_default() -> Result<Self, CacheError> {
        Self::open(
            &dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Spox"),
        )
    }

    fn open(base_dir: &Path) -> Result<Self, CacheError> {
        let covers_dir = base_dir.join("covers");
        fs::create_dir_all(&covers_dir)?;

        let db_path = base_dir.join("spox_cache.db");
        let conn = Connection::open(&db_path)?;

        // WAL mode + NORMAL sync keeps disk I/O fast and battery-friendly.
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;

             CREATE TABLE IF NOT EXISTS app_settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS cached_responses (
                 cache_key TEXT PRIMARY KEY,
                 payload TEXT NOT NULL,
                 updated_at INTEGER NOT NULL,
                 ttl_secs INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS cover_cache_index (
                 url_hash TEXT PRIMARY KEY,
                 file_path TEXT NOT NULL,
                 size_bytes INTEGER NOT NULL,
                 last_accessed INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS listening_history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 track_uri TEXT NOT NULL,
                 track_json TEXT NOT NULL,
                 played_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_listening_history_played_at
                 ON listening_history (played_at DESC);

             CREATE TABLE IF NOT EXISTS downloaded_tracks (
                 track_id TEXT PRIMARY KEY,
                 track_uri TEXT NOT NULL,
                 track_json TEXT NOT NULL,
                 file_size_bytes INTEGER NOT NULL DEFAULT 0,
                 has_lyrics INTEGER NOT NULL DEFAULT 0,
                 has_cover INTEGER NOT NULL DEFAULT 0,
                 downloaded_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_downloaded_tracks_at
                 ON downloaded_tracks (downloaded_at DESC);",
        )?;

        // Fails when the column is already there.
        let _ = conn.execute("ALTER TABLE downloaded_tracks ADD COLUMN bitrate_kbps INTEGER", []);

        // Prune expired metadata rows on startup so SQLite never grows unbounded.
        let now = Utc::now().timestamp();
        let _ = conn.execute(
            "DELETE FROM cached_responses WHERE (?1 - updated_at) > ttl_secs",
            params![now],
        );

        Ok(Self {
            conn: Mutex::new(conn),
            db_path,
            covers_dir,
            clear_epoch: AtomicU64::new(1),
            tmp_seq: AtomicU64::new(1),
        })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let value = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_cached_json<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let row: Option<(String, i64, i64)> = conn
            .query_row(
                "SELECT payload, updated_at, ttl_secs FROM cached_responses WHERE cache_key = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let Some((payload, updated_at, ttl_secs)) = row else {
            return Ok(None);
        };

        let now = Utc::now().timestamp();
        if now - updated_at > ttl_secs {
            let _ = conn.execute(
                "DELETE FROM cached_responses WHERE cache_key = ?1",
                params![key],
            );
            return Ok(None);
        }

        let parsed = serde_json::from_str(&payload)?;
        Ok(Some(parsed))
    }

    pub fn delete_by_prefix(&self, prefix: &str) -> Result<(), CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let pattern = format!("{prefix}%");
        conn.execute(
            "DELETE FROM cached_responses WHERE cache_key LIKE ?1",
            params![pattern],
        )?;
        Ok(())
    }

    pub fn set_cached_json<T: Serialize>(
        &self,
        key: &str,
        value: &T,
        ttl_secs: i64,
    ) -> Result<(), CacheError> {
        let payload = serde_json::to_string(value)?;
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO cached_responses (cache_key, payload, updated_at, ttl_secs)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(cache_key) DO UPDATE SET
                 payload = excluded.payload,
                 updated_at = excluded.updated_at,
                 ttl_secs = excluded.ttl_secs",
            params![key, payload, now, ttl_secs],
        )?;
        Ok(())
    }

    /// Reads an album cover from the bounded 250 MB LRU disk cache, or downloads & caches it on miss.
    pub async fn get_or_fetch_cover(
        &self,
        http: &Client,
        image_url: &str,
    ) -> Result<(Vec<u8>, &'static str), CacheError> {
        let url_hash = hash_url(image_url);
        let epoch_at_start = self.clear_epoch.load(Ordering::Acquire);

        // Fast path: check SQLite index + disk file.
        let cached_path = {
            let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
            conn.query_row(
                "SELECT file_path FROM cover_cache_index WHERE url_hash = ?1",
                params![&url_hash],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        };

        if let Some(path_str) = cached_path {
            match tokio::fs::read(&path_str).await {
                Ok(bytes) if !bytes.is_empty() => {
                    let now = Utc::now().timestamp();
                    if let Ok(conn) = self.conn.lock() {
                        let _ = conn.execute(
                            "UPDATE cover_cache_index SET last_accessed = ?1 WHERE url_hash = ?2",
                            params![now, &url_hash],
                        );
                    }
                    let mime = detect_image_mime(&bytes);
                    return Ok((bytes, mime));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if let Ok(conn) = self.conn.lock() {
                        let _ = conn.execute(
                            "DELETE FROM cover_cache_index WHERE url_hash = ?1",
                            params![&url_hash],
                        );
                    }
                }
                _ => {}
            }
        }

        // Cache miss: download once, save atomically to disk, index in SQLite, and enforce LRU cap.
        let bytes = http
            .get(image_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?
            .to_vec();

        if bytes.is_empty() {
            return Err(CacheError::Io(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "Boş kapak görüntüsü yanıtı",
            )));
        }

        let mime = detect_image_mime(&bytes);

        // If clear_responses() ran during download, return the bytes without re-inserting phantom cache rows.
        if self.clear_epoch.load(Ordering::Acquire) != epoch_at_start {
            return Ok((bytes, mime));
        }

        let file_path = self.covers_dir.join(format!("{url_hash}.img"));
        let seq = self.tmp_seq.fetch_add(1, Ordering::Relaxed);
        let tmp_path = self.covers_dir.join(format!("{url_hash}.{seq}.tmp"));

        if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
            // Atomic rename on same filesystem; on Windows ignore race if another task just wrote it.
            let renamed = tokio::fs::rename(&tmp_path, &file_path).await;
            if renamed.is_err() {
                let _ = tokio::fs::remove_file(&tmp_path).await;
            }

            if tokio::fs::try_exists(&file_path).await.unwrap_or(false)
                && self.clear_epoch.load(Ordering::Acquire) == epoch_at_start
            {
                let now = Utc::now().timestamp();
                let size_bytes = bytes.len() as i64;
                let path_string = file_path.to_string_lossy().to_string();

                if let Ok(conn) = self.conn.lock() {
                    if self.clear_epoch.load(Ordering::Acquire) == epoch_at_start {
                        let _ = conn.execute(
                            "INSERT INTO cover_cache_index (url_hash, file_path, size_bytes, last_accessed)
                             VALUES (?1, ?2, ?3, ?4)
                             ON CONFLICT(url_hash) DO UPDATE SET
                                 file_path = excluded.file_path,
                                 size_bytes = excluded.size_bytes,
                                 last_accessed = excluded.last_accessed",
                            params![&url_hash, &path_string, size_bytes, now],
                        );
                        evict_lru_covers_locked(&conn, &url_hash);
                    }
                }
            }
        }

        Ok((bytes, mime))
    }

    pub fn clear_responses(&self) -> Result<(), CacheError> {
        self.clear_epoch.fetch_add(1, Ordering::AcqRel);
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        conn.execute("DELETE FROM cached_responses", [])?;
        conn.execute("DELETE FROM cover_cache_index", [])?;
        if let Ok(entries) = fs::read_dir(&self.covers_dir) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(())
    }

    pub fn stats(&self) -> Result<CacheStats, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let now = Utc::now().timestamp();
        let cached_entries: i64 = conn.query_row(
            "SELECT COUNT(*) FROM cached_responses WHERE (?1 - updated_at) <= ttl_secs",
            params![now],
            |r| r.get(0),
        )?;
        let cover_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM cover_cache_index", [], |r| r.get(0))?;
        let cover_size_i64: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM cover_cache_index",
            [],
            |r| r.get(0),
        )?;
        let base_size = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);
        let wal_size = fs::metadata(format!("{}-wal", self.db_path.to_string_lossy()))
            .map(|m| m.len())
            .unwrap_or(0);
        let shm_size = fs::metadata(format!("{}-shm", self.db_path.to_string_lossy()))
            .map(|m| m.len())
            .unwrap_or(0);
        let db_size_bytes = base_size + wal_size + shm_size;

        Ok(CacheStats {
            db_path: self.db_path.to_string_lossy().to_string(),
            cached_entries,
            db_size_bytes,
            cover_count,
            cover_size_bytes: cover_size_i64.max(0) as u64,
        })
    }
}

/// The large version of a small cover, see `coverForSize` in `commands.ts`.
pub fn full_size_cover(url: &str) -> Option<String> {
    const SMALLER: [(&str, &str); 4] = [
        ("ab67616d00004851", "ab67616d0000b273"),
        ("ab67616d00001e02", "ab67616d0000b273"),
        ("ab6761610000f178", "ab6761610000e5eb"),
        ("ab67616100005174", "ab6761610000e5eb"),
    ];
    let (small, full) = SMALLER.iter().find(|(small, _)| url.contains(small))?;
    Some(url.replace(small, full))
}

fn evict_lru_covers_locked(conn: &Connection, protected_hash: &str) {
    let total_bytes: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM cover_cache_index",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    if (total_bytes.max(0) as u64) <= COVER_CACHE_MAX_BYTES {
        return;
    }

    let mut remaining = total_bytes.max(0) as u64;
    let Ok(mut stmt) = conn.prepare(
        "SELECT url_hash, file_path, size_bytes FROM cover_cache_index ORDER BY last_accessed ASC",
    ) else {
        return;
    };

    let rows: Vec<(String, String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .ok()
        .map(|iter| iter.flatten().collect())
        .unwrap_or_default();

    for (hash, path, size) in rows {
        if remaining <= COVER_CACHE_TARGET_BYTES {
            break;
        }
        if hash == protected_hash {
            continue;
        }
        let removed = match fs::remove_file(&path) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(_) => false,
        };
        if removed {
            let _ = conn.execute(
                "DELETE FROM cover_cache_index WHERE url_hash = ?1",
                params![hash],
            );
            remaining = remaining.saturating_sub(size.max(0) as u64);
        }
    }
}

fn hash_url(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

impl CacheStore {
    /// Logs a played track into local SQLite listening history (skips duplicate of same track within 90s).
    pub fn record_play_history(&self, track_uri: &str, track_json: &str) {
        let now = Utc::now().timestamp();
        let Ok(conn) = self.conn.lock() else {
            return;
        };
        let last: Option<(String, i64)> = conn
            .query_row(
                "SELECT track_uri, played_at FROM listening_history ORDER BY played_at DESC, id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();

        if let Some((last_uri, last_ts)) = last {
            if last_uri == track_uri && (now - last_ts).abs() < 90 {
                return;
            }
        }

        let _ = conn.execute(
            "INSERT INTO listening_history (track_uri, track_json, played_at) VALUES (?1, ?2, ?3)",
            params![track_uri, track_json, now],
        );
        let _ = conn.execute(
            "DELETE FROM listening_history WHERE id NOT IN (SELECT id FROM listening_history ORDER BY played_at DESC, id DESC LIMIT 500)",
            [],
        );
    }

    /// Returns up to `limit` most recent `(track_json, played_at_unix_secs)` entries.
    pub fn get_play_history(&self, limit: usize) -> Vec<(String, i64)> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_json, played_at FROM listening_history ORDER BY played_at DESC, id DESC LIMIT ?1",
        ) else {
            return Vec::new();
        };
        stmt.query_map(params![limit.min(500) as i64], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok()
            .map(|iter| iter.flatten().collect())
            .unwrap_or_default()
    }

    pub fn upsert_downloaded_track(&self, record: &DownloadedTrackRecord) {
        let Ok(conn) = self.conn.lock() else { return };
        let _ = conn.execute(
            "INSERT INTO downloaded_tracks
                (track_id, track_uri, track_json, file_size_bytes, has_lyrics, has_cover, downloaded_at, bitrate_kbps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(track_id) DO UPDATE SET
                track_json = excluded.track_json,
                file_size_bytes = excluded.file_size_bytes,
                has_lyrics = excluded.has_lyrics,
                has_cover = excluded.has_cover,
                downloaded_at = excluded.downloaded_at,
                bitrate_kbps = excluded.bitrate_kbps",
            params![
                record.track_id,
                record.track_uri,
                record.track_json,
                record.file_size_bytes as i64,
                i32::from(record.has_lyrics),
                i32::from(record.has_cover),
                record.downloaded_at,
                record.bitrate_kbps
            ],
        );
    }

    pub fn list_downloaded_tracks(&self) -> Vec<DownloadedTrackRecord> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_id, track_uri, track_json, file_size_bytes, has_lyrics, has_cover, downloaded_at, bitrate_kbps
             FROM downloaded_tracks
             ORDER BY downloaded_at DESC",
        ) else {
            return Vec::new();
        };
        stmt.query_map([], |r| {
            Ok(DownloadedTrackRecord {
                track_id: r.get(0)?,
                track_uri: r.get(1)?,
                track_json: r.get(2)?,
                file_size_bytes: r.get::<_, i64>(3)?.max(0) as u64,
                has_lyrics: r.get::<_, i32>(4)? != 0,
                has_cover: r.get::<_, i32>(5)? != 0,
                downloaded_at: r.get(6)?,
                bitrate_kbps: r.get(7)?,
            })
        })
        .ok()
        .map(|iter| iter.flatten().collect())
        .unwrap_or_default()
    }

    pub fn remove_downloaded_track(&self, track_id: &str) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "DELETE FROM downloaded_tracks WHERE track_id = ?1",
                params![track_id],
            );
        }
    }

    pub fn clear_downloaded_tracks(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM downloaded_tracks", []);
        }
    }

    /// Purge expired response cache entries and ask SQLite to release unused page cache RAM.
    pub fn shrink_memory(&self) {
        if let Ok(conn) = self.conn.lock() {
            let now = Utc::now().timestamp();
            let _ = conn.execute(
                "DELETE FROM cached_responses WHERE (updated_at + ttl_secs) < ?1",
                params![now],
            );
            let _ = conn.execute_batch("PRAGMA shrink_memory;");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_cover_leads_to_the_full_one() {
        let url = |size: &str| format!("https://i.scdn.co/image/{size}0123456789abcdef01234567");
        let full = Some(url("ab67616d0000b273"));
        assert_eq!(full_size_cover(&url("ab67616d00004851")), full);
        assert_eq!(full_size_cover(&url("ab67616d00001e02")), full);
        assert_eq!(full_size_cover(&url("ab67616d0000b273")), None);
    }

    #[test]
    fn downloads_from_an_older_database_survive() {
        let dir = std::env::temp_dir().join(format!("spox-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Connection::open(dir.join("spox_cache.db"))
            .unwrap()
            .execute_batch(
                "CREATE TABLE downloaded_tracks (
                     track_id TEXT PRIMARY KEY, track_uri TEXT NOT NULL, track_json TEXT NOT NULL,
                     file_size_bytes INTEGER NOT NULL DEFAULT 0,
                     has_lyrics INTEGER NOT NULL DEFAULT 0, has_cover INTEGER NOT NULL DEFAULT 0,
                     downloaded_at INTEGER NOT NULL);
                 INSERT INTO downloaded_tracks VALUES ('old', 'u', '{}', 5, 1, 0, 1);",
            )
            .unwrap();

        // The second start finds the new column already there.
        drop(CacheStore::open(&dir).unwrap());
        let store = CacheStore::open(&dir).unwrap();
        let mut record = store.list_downloaded_tracks().remove(0);
        assert_eq!((record.track_id.as_str(), record.bitrate_kbps), ("old", None));

        record.bitrate_kbps = Some(320);
        store.upsert_downloaded_track(&record);
        assert_eq!(store.list_downloaded_tracks()[0].bitrate_kbps, Some(320));
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }
}
