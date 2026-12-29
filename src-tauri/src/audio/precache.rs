//! Fetches songs ahead of time, for downloads and for the next song.

use super::{audio_files_dir, downloads, downloads_checked, LocalAudioEngine};
use librespot_core::{Session, SpotifyUri};
use librespot_metadata::{Metadata, Track as MetaTrack};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Songs like this stay in playlists, but nobody here can play them.
pub const NOT_OFFERED: &str = "Spotify bu şarkıyı ülkende sunmuyor ya da kaldırmış";

impl LocalAudioEngine {
    /// Pre-caches Spotify's encrypted audio file for `track_uri` into librespot's local SSD cache
    /// so subsequent plays require zero streaming bandwidth and much lower CPU/battery draw.
    /// Stops early when `stop` changes.
    pub async fn precache_track_audio(
        &self,
        track_uri: &str,
        stop: tokio::sync::watch::Receiver<u64>,
    ) -> Result<u64, String> {
        use librespot_audio::AudioFile;
        use std::io::Read;

        /// librespot allows 300 requests in 30 seconds, and the playing song needs some of them.
        const CHUNK_BYTES: usize = 1024 * 1024;
        /// librespot gives up waiting after 8 seconds, which is too short on a slow connection.
        const MAX_WAITS: u32 = 3;

        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel ses motoru (librespot) aktif değil".to_string())?;
        let file_id = self.audio_file_id(&session, track_uri).await?;
        let track_id = track_uri.rsplit(':').next().unwrap_or(track_uri);

        // Check if already present in librespot's encrypted cache on disk.
        let cached_path = session
            .cache()
            .and_then(|cache| cache.file_path(file_id))
            .ok_or_else(|| "Ses önbelleği kullanılamıyor".to_string())?;
        if let Some(size) = downloads::protect(&cached_path, track_id) {
            return Ok(size);
        }

        let mut audio_file = AudioFile::open(&session, file_id, 40 * 1024)
            .await
            .map_err(|e| format!("Ses dosyası indirilemedi: {e}"))?;

        tokio::task::spawn_blocking(move || {
            let loader = audio_file
                .get_stream_loader_controller()
                .map_err(|e| format!("Ses dosyası indirilemedi: {e}"))?;
            let mut chunk = vec![0u8; CHUNK_BYTES];
            let mut left = loader.len();
            let mut waits = 0;
            while left > 0 {
                if stop.has_changed().unwrap_or(true) {
                    return Err("İndirme durduruldu".to_string());
                }
                if let Err(e) = loader.fetch_next_and_wait(CHUNK_BYTES, CHUNK_BYTES) {
                    waits += 1;
                    if waits == MAX_WAITS {
                        return Err(format!("Ses dosyası indirilemedi: {e}"));
                    }
                    continue;
                }
                waits = 0;
                match audio_file.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => left = left.saturating_sub(read),
                    Err(e) => return Err(format!("Önbellek okuma hatası: {e}")),
                }
            }
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())??;

        // librespot stores the file from another task once it is complete.
        for _ in 0..20 {
            if let Some(size) = downloads::protect(&cached_path, track_id) {
                return Ok(size);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Err("İndirilen dosya önbelleğe kaydedilemedi".to_string())
    }

    /// Protects songs downloaded by an earlier version of the app. Downloads nothing.
    /// Needed only once: from then on every download is protected right away.
    pub async fn protect_existing_downloads(self: Arc<Self>, app: AppHandle) {
        let Some(store) = self.cache.clone() else {
            return;
        };
        if downloads_checked(&store) {
            return;
        }
        while !self.is_running().await {
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        let protected = downloads::protected_tracks(&audio_files_dir());
        for record in store.list_downloaded_tracks() {
            if protected.contains(&record.track_id) {
                continue;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            let Some(session) = self.session().await else {
                return;
            };
            let Ok(file_id) = self.audio_file_id(&session, &record.track_uri).await else {
                continue;
            };
            if let Some(path) = session.cache().and_then(|cache| cache.file_path(file_id)) {
                downloads::protect(&path, &record.track_id);
            }
        }
        // Lookups on a dead session prove nothing. The next start tries again.
        if self.session().await.is_some_and(|session| !session.is_invalid()) {
            let _ = store.set_setting(crate::cache::SETTING_DOWNLOADS_CHECKED, "1");
            let _ = app.emit("spox://download-progress", serde_json::json!({ "active": false }));
        }
    }

    /// The audio file librespot plays for a track at the chosen quality.
    pub(super) async fn audio_file_id(
        &self,
        session: &Session,
        track_uri: &str,
    ) -> Result<librespot_core::FileId, String> {
        use librespot_metadata::audio::AudioFileFormat;

        let parsed = SpotifyUri::from_uri(track_uri).map_err(|e| e.to_string())?;
        let meta = MetaTrack::get(session, &parsed)
            .await
            .map_err(|e| format!("Parça bilgisi alınamadı: {e}"))?;

        let selected_kbps = self.bitrate.load(Ordering::Acquire);
        let preferred_formats: &[AudioFileFormat] = match selected_kbps {
            96 => &[
                AudioFileFormat::OGG_VORBIS_96,
                AudioFileFormat::OGG_VORBIS_160,
                AudioFileFormat::OGG_VORBIS_320,
            ],
            160 => &[
                AudioFileFormat::OGG_VORBIS_160,
                AudioFileFormat::OGG_VORBIS_320,
                AudioFileFormat::OGG_VORBIS_96,
            ],
            _ => &[
                AudioFileFormat::OGG_VORBIS_320,
                AudioFileFormat::OGG_VORBIS_160,
                AudioFileFormat::OGG_VORBIS_96,
            ],
        };

        let pick_file_id = |files: &std::collections::HashMap<AudioFileFormat, librespot_core::FileId>| {
            preferred_formats
                .iter()
                .find_map(|fmt| files.get(fmt).copied())
                .or_else(|| files.values().next().copied())
        };

        let mut file_id = pick_file_id(&meta.files);
        if file_id.is_none() {
            for alt_uri in meta.alternatives.iter().take(5) {
                if let Ok(alt_meta) = MetaTrack::get(session, alt_uri).await {
                    if let Some(fid) = pick_file_id(&alt_meta.files) {
                        file_id = Some(fid);
                        break;
                    }
                }
            }
        }
        file_id.ok_or_else(|| NOT_OFFERED.to_string())
    }
}
