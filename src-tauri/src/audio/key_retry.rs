//! Handles songs Spotify gives no decryption key for.
//!
//! librespot only reports that a song is "unavailable"; the reason is in its log. A refused key is
//! often temporary, so the song is tried again a few times before the app falls back to Spotify's
//! own DRM player.

use super::reconnect::ResumePoint;
use std::time::Duration;

const RETRY_DELAYS_SECS: [u64; 3] = [3, 5, 10];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadFailure {
    KeyRefused,
    KeyTimeout,
    /// Not licensed for this country or account.
    NotAvailable,
    Network,
}

impl LoadFailure {
    /// Recognises the reason in a log line of the pinned librespot 0.8. Lines about its
    /// consequences ("Unable to read audio file" after a refused key) return `None`.
    pub fn from_log(line: &str) -> Option<Self> {
        if line.starts_with("error audio key") {
            Some(Self::KeyRefused)
        } else if line.starts_with("Audio key response timeout") {
            Some(Self::KeyTimeout)
        } else if line.starts_with("Track is unavailable")
            || line.starts_with("Track should be available, but no alternatives")
            || line.contains("is not available in any supported format")
        {
            Some(Self::NotAvailable)
        } else if line.starts_with("Unable to load audio item")
            || line.starts_with("Unable to load encrypted file")
        {
            Some(Self::Network)
        } else {
            None
        }
    }

    pub fn is_key_problem(self) -> bool {
        matches!(self, Self::KeyRefused | Self::KeyTimeout)
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::KeyRefused => "Spotify bu parça için ses anahtarı vermedi.",
            Self::KeyTimeout => "Spotify ses anahtarı isteğine zamanında yanıt vermedi.",
            Self::NotAvailable => "Bu parça bölgenizde veya hesabınızda çalınamıyor.",
            Self::Network => "Parça bağlantı sorunu nedeniyle yüklenemedi.",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum KeyStep {
    /// Try the song again after this long. librespot may play the next song meanwhile.
    RetryAfter(Duration),
    /// The next song failed too: stop skipping through the list until the retry.
    StopSkipping(ResumePoint),
    GiveUp(ResumePoint),
}

#[derive(Debug, Default)]
pub(super) struct KeyRetry {
    attempts: usize,
    waiting: Option<ResumePoint>,
}

impl KeyRetry {
    pub fn failed(&mut self, song: ResumePoint) -> KeyStep {
        if let Some(first) = &self.waiting {
            return KeyStep::StopSkipping(first.clone());
        }
        match RETRY_DELAYS_SECS.get(self.attempts) {
            Some(secs) => {
                self.attempts += 1;
                self.waiting = Some(song);
                KeyStep::RetryAfter(Duration::from_secs(*secs))
            }
            None => {
                self.attempts = 0;
                KeyStep::GiveUp(song)
            }
        }
    }

    pub fn waiting(&self) -> Option<ResumePoint> {
        self.waiting.clone()
    }

    /// Ends the wait and returns the song to try again, if it was not cancelled meanwhile.
    pub fn take(&mut self) -> Option<ResumePoint> {
        self.waiting.take()
    }

    /// A song plays, or the user chose something else.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> ResumePoint {
        ResumePoint {
            context_uri: Some("spotify:playlist:p".to_string()),
            uris: Vec::new(),
            track_uri: Some(format!("spotify:track:{id}")),
            position_ms: 0,
            playing: true,
        }
    }

    #[test]
    fn reads_the_reason_and_ignores_its_consequences() {
        let reason = LoadFailure::from_log;
        assert_eq!(reason("error audio key 0 1"), Some(LoadFailure::KeyRefused));
        assert_eq!(reason("Audio key response timeout"), Some(LoadFailure::KeyTimeout));
        assert_eq!(
            reason("Track is unavailable: country is not whitelisted"),
            Some(LoadFailure::NotAvailable)
        );
        assert_eq!(reason("Unable to load encrypted file: x"), Some(LoadFailure::Network));
        assert_eq!(reason("Unable to read audio file: Symphonia Decoder Error"), None);
        assert_eq!(reason("Unable to load key, continuing without decryption: x"), None);
        assert_eq!(reason("Skipping to next track, unable to load track <x>: ()"), None);
    }

    #[test]
    fn retries_three_times_then_gives_up() {
        let mut keys = KeyRetry::default();
        for secs in [3, 5, 10] {
            assert_eq!(
                keys.failed(song("a")),
                KeyStep::RetryAfter(Duration::from_secs(secs))
            );
            assert_eq!(keys.take(), Some(song("a")));
        }
        assert_eq!(keys.failed(song("a")), KeyStep::GiveUp(song("a")));
        assert_eq!(
            keys.failed(song("a")),
            KeyStep::RetryAfter(Duration::from_secs(3))
        );
    }

    #[test]
    fn failing_neighbours_stop_the_skipping_and_keep_the_first_song() {
        let mut keys = KeyRetry::default();
        keys.failed(song("a"));
        assert_eq!(keys.failed(song("b")), KeyStep::StopSkipping(song("a")));
        assert_eq!(keys.failed(song("c")), KeyStep::StopSkipping(song("a")));
        assert_eq!(keys.take(), Some(song("a")));
    }

    #[test]
    fn playing_anything_starts_over() {
        let mut keys = KeyRetry::default();
        keys.failed(song("a"));
        keys.reset();
        assert_eq!(keys.waiting(), None);
        assert_eq!(
            keys.failed(song("b")),
            KeyStep::RetryAfter(Duration::from_secs(3))
        );
    }
}
