//! SQLite metadata cache, persistent app settings, and 250 MB bounded LRU album-art disk cache.

use chrono::Utc;
use reqwest::Client;
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use thiserror::Error;

pub const SETTING_SPOTIFY_CLIENT_ID: &str = "spotify_client_id";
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
}

impl CacheStore {
    pub fn open_default() -> Result<Self, CacheError> {
        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Spox");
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
             );",
        )?;

        Ok(Self {
            conn: Mutex::new(conn),
            db_path,
            covers_dir,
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
            return Ok(None);
        }

        let parsed = serde_json::from_str(&payload)?;
        Ok(Some(parsed))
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
        let now = Utc::now().timestamp();

        // Fast path: check SQLite index + disk file.
        let cached_path = {
            let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
            let found: Option<String> = conn
                .query_row(
                    "SELECT file_path FROM cover_cache_index WHERE url_hash = ?1",
                    params![&url_hash],
                    |r| r.get(0),
                )
                .optional()?;
            if found.is_some() {
                let _ = conn.execute(
                    "UPDATE cover_cache_index SET last_accessed = ?1 WHERE url_hash = ?2",
                    params![now, &url_hash],
                );
            }
            found
        };

        if let Some(path_str) = cached_path {
            if let Ok(bytes) = fs::read(&path_str) {
                if !bytes.is_empty() {
                    let mime = detect_image_mime(&bytes);
                    return Ok((bytes, mime));
                }
            }
        }

        // Cache miss: download once, save to disk, index in SQLite, and enforce LRU cap.
        let bytes = http
            .get(image_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?
            .to_vec();

        let file_path = self.covers_dir.join(format!("{url_hash}.img"));
        fs::write(&file_path, &bytes)?;

        let size_bytes = bytes.len() as i64;
        let path_string = file_path.to_string_lossy().to_string();

        {
            let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
            conn.execute(
                "INSERT INTO cover_cache_index (url_hash, file_path, size_bytes, last_accessed)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(url_hash) DO UPDATE SET
                     file_path = excluded.file_path,
                     size_bytes = excluded.size_bytes,
                     last_accessed = excluded.last_accessed",
                params![&url_hash, &path_string, size_bytes, now],
            )?;
            evict_lru_covers_locked(&conn);
        }

        let mime = detect_image_mime(&bytes);
        Ok((bytes, mime))
    }

    pub fn clear_responses(&self) -> Result<(), CacheError> {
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
        let cached_entries: i64 =
            conn.query_row("SELECT COUNT(*) FROM cached_responses", [], |r| r.get(0))?;
        let cover_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM cover_cache_index", [], |r| r.get(0))?;
        let cover_size_i64: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM cover_cache_index",
            [],
            |r| r.get(0),
        )?;
        let db_size_bytes = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);

        Ok(CacheStats {
            db_path: self.db_path.to_string_lossy().to_string(),
            cached_entries,
            db_size_bytes,
            cover_count,
            cover_size_bytes: cover_size_i64.max(0) as u64,
        })
    }
}

fn evict_lru_covers_locked(conn: &Connection) {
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
        let _ = fs::remove_file(&path);
        let _ = conn.execute(
            "DELETE FROM cover_cache_index WHERE url_hash = ?1",
            params![hash],
        );
        remaining = remaining.saturating_sub(size.max(0) as u64);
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
