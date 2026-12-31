//! The song that played last and where in it. The page keeps this too, but it is gone while Spox
//! plays on from the tray, and the next start then went back to a song from before.

use super::CacheStore;
use crate::spotify::TrackItem;
use serde::{Deserialize, Serialize};

const SETTING_LAST_SONG: &str = "last_song";
/// Positions come every second, which would be a lot of writing for a disk.
const WRITE_EVERY_MS: i64 = 5_000;

/// The same shape as the page stores.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastSong {
    pub track: TrackItem,
    pub context_uri: Option<String>,
    pub progress_ms: u64,
    /// In Unix milliseconds.
    pub saved_at: i64,
    /// Still so when Spox was closed in the middle of it.
    #[serde(default)]
    pub playing: bool,
}

impl CacheStore {
    /// While the song plays it is only written every few seconds, else at once.
    pub fn keep_song(&self, track: &TrackItem, context_uri: Option<String>, progress_ms: u64, playing: bool) {
        self.write_song(track, context_uri, progress_ms, playing, !playing);
    }

    pub fn write_song(
        &self,
        track: &TrackItem,
        context_uri: Option<String>,
        progress_ms: u64,
        playing: bool,
        now: bool,
    ) {
        let saved_at = chrono::Utc::now().timestamp_millis();
        {
            let Ok(mut written) = self.song_written.lock() else { return };
            if !now && written.0 == track.uri && saved_at - written.1 < WRITE_EVERY_MS {
                return;
            }
            *written = (track.uri.clone(), saved_at);
        }
        let song = LastSong { track: track.clone(), context_uri, progress_ms, saved_at, playing };
        let written = serde_json::to_string(&song).map(|json| self.set_setting(SETTING_LAST_SONG, &json));
        if !matches!(written, Ok(Ok(()))) {
            log::warn!("the last song was not saved");
        }
    }

    /// The music ended, or another device has it now. The song stays, but does not go on by itself.
    pub fn song_stopped(&self) {
        if let Some(LastSong { track, context_uri, progress_ms, playing: true, .. }) = self.last_song() {
            self.write_song(&track, context_uri, progress_ms, false, true);
        }
    }

    pub fn last_song(&self) -> Option<LastSong> {
        serde_json::from_str(&self.get_setting(SETTING_LAST_SONG).ok()??).ok()
    }

    /// It belongs to the account that signs out.
    pub fn forget_song(&self) {
        let _ = self.set_setting(SETTING_LAST_SONG, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_song_and_writes_seldom() {
        let dir = std::env::temp_dir().join(format!("spox-last-song-{}", std::process::id()));
        let store = CacheStore::open(&dir).unwrap();
        let song = |name: &str| TrackItem { uri: format!("spotify:track:{name}"), ..TrackItem::default() };
        let kept = || store.last_song().map(|last| (last.track.uri, last.progress_ms));

        assert_eq!(kept(), None);
        store.keep_song(&song("a"), Some("spotify:playlist:x".into()), 1_000, true);
        store.keep_song(&song("a"), None, 2_000, true);
        assert_eq!(kept(), Some(("spotify:track:a".into(), 1_000)));
        store.keep_song(&song("a"), None, 3_000, false);
        assert_eq!(kept(), Some(("spotify:track:a".into(), 3_000)));
        store.keep_song(&song("b"), None, 0, true);
        assert_eq!(kept(), Some(("spotify:track:b".into(), 0)));
        assert!(store.last_song().unwrap().playing);
        store.song_stopped();
        assert!(!store.last_song().unwrap().playing);
        store.forget_song();
        assert_eq!(kept(), None);

        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }
}
