//! The songs librespot keeps on this computer, and how much of them.

use super::downloads;
use crate::cache::CacheStore;
use librespot_core::cache::Cache;
use std::path::PathBuf;

pub(super) const DEFAULT_AUDIO_CACHE_LIMIT_MB: u64 = 1024; // 1 GB default bounded encrypted audio cache
pub(super) const MAX_AUDIO_CACHE_LIMIT_MB: u64 = 50 * 1024;

/// How much music may stay on the disk, from what the user chose. Downloads are kept beyond it.
pub fn audio_cache_limit_mb(chosen: Option<u64>) -> u64 {
    chosen
        .unwrap_or(DEFAULT_AUDIO_CACHE_LIMIT_MB)
        .clamp(DEFAULT_AUDIO_CACHE_LIMIT_MB, MAX_AUDIO_CACHE_LIMIT_MB)
}

pub(super) fn build_audio_cache(limit_mb: u64) -> Option<Cache> {
    let base = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Spox")
        .join("audio");
    let volume_dir = base.join("volume");
    let files_dir = base.join("files");
    // Kept out of librespot's sight while it applies the size limit.
    downloads::detach(&files_dir);
    let cache = Cache::new(
        None,
        Some(volume_dir),
        Some(files_dir.clone()),
        Some(limit_mb.saturating_mul(1024 * 1024)),
    )
    .ok();
    downloads::attach(&files_dir);
    cache
}

pub fn audio_cache_dir_size_bytes() -> u64 {
    let files_dir = audio_files_dir();
    fn walk_size(dir: &std::path::Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total = total.saturating_add(walk_size(&path));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }
    walk_size(&files_dir)
}

pub(super) fn audio_files_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Spox")
        .join("audio")
        .join("files")
}

/// Until this is true, a download without a protected file is not known to be missing.
pub fn downloads_checked(store: &CacheStore) -> bool {
    matches!(
        store.get_setting(crate::cache::SETTING_DOWNLOADS_CHECKED),
        Ok(Some(_))
    )
}

/// The downloads that play from disk in this quality.
pub fn usable_downloads(store: &CacheStore, kbps: u16) -> std::collections::HashSet<String> {
    let on_disk = downloads::protected_tracks(&audio_files_dir());
    store
        .list_downloaded_tracks()
        .into_iter()
        .filter(|rec| rec.bitrate_kbps.is_none_or(|saved| saved == kbps))
        .map(|rec| rec.track_id)
        .filter(|id| on_disk.contains(id))
        .collect()
}

pub fn forget_download(track_id: &str) {
    downloads::forget(&audio_files_dir(), track_id);
}

pub fn clear_audio_cache_files() {
    let files_dir = audio_files_dir();
    downloads::forget_all(&files_dir);
    let _ = std::fs::remove_dir_all(&files_dir);
    let _ = std::fs::create_dir_all(&files_dir);
}
