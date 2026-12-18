//! SQLite metadata cache, persistent app settings, and bounded LRU album-art disk cache.

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use thiserror::Error;

pub const SETTING_SPOTIFY_CLIENT_ID: &str = "spotify_client_id";

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("Veritabanı hatası: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Dosya sistemi hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serileştirme hatası: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Önbellek kilidi alınamadı")]
    LockPoisoned,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub db_path: String,
    pub cached_entries: i64,
    pub db_size_bytes: u64,
}

pub struct CacheStore {
    conn: Mutex<Connection>,
    db_path: PathBuf,
}

impl CacheStore {
    pub fn open_default() -> Result<Self, CacheError> {
        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Spox");
        fs::create_dir_all(&base_dir)?;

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

    pub fn clear_responses(&self) -> Result<(), CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        conn.execute("DELETE FROM cached_responses", [])?;
        Ok(())
    }

    pub fn stats(&self) -> Result<CacheStats, CacheError> {
        let conn = self.conn.lock().map_err(|_| CacheError::LockPoisoned)?;
        let cached_entries: i64 =
            conn.query_row("SELECT COUNT(*) FROM cached_responses", [], |r| r.get(0))?;
        let db_size_bytes = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);

        Ok(CacheStats {
            db_path: self.db_path.to_string_lossy().to_string(),
            cached_entries,
            db_size_bytes,
        })
    }
}
