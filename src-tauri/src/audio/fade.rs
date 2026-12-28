//! Fades a song out at its end and the next one in. It runs here and not in the window, which is
//! gone while Spox plays in the tray. Only the sound changes: the volume on screen and in Spotify
//! stays.

use super::{LocalEngineStatus, PlaybackTracking};
use librespot_playback::mixer::VolumeGetter;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

pub const MAX_SECONDS: u8 = 12;
/// Songs that are hardly longer than the fade are left alone.
const SHORTEST_BESIDES_FADE_MS: u64 = 8_000;
const STEP: Duration = Duration::from_millis(40);
/// A song that is gone with no more than this left has come to its end. The next one follows by
/// itself: asking for it as well skipped a song whenever Spotify was slow to answer.
const AT_THE_END_MS: u64 = 1_500;
/// How long the next song may take before the volume comes back anyway.
const NEXT_STEPS: u32 = 120;

pub struct Fade {
    seconds: AtomicU8,
    running: AtomicBool,
    /// Nothing is heard, whatever the fade does: the next song has begun, but the user wants to sleep.
    hushed: AtomicBool,
    /// What the samples are multiplied with, as bits.
    gain: AtomicU64,
}

impl Default for Fade {
    fn default() -> Self {
        Self {
            seconds: AtomicU8::new(0),
            running: AtomicBool::new(false),
            hushed: AtomicBool::new(false),
            gain: AtomicU64::new(1.0_f64.to_bits()),
        }
    }
}

/// Goes into the player, before the sound waits for its turn. The end of a song that is still
/// waiting when the next one begins stays quiet that way.
pub struct FadeGain(pub Arc<Fade>);

impl VolumeGetter for FadeGain {
    fn attenuation_factor(&self) -> f64 {
        if self.0.hushed.load(Ordering::Relaxed) {
            return 0.0;
        }
        f64::from_bits(self.0.gain.load(Ordering::Relaxed))
    }
}

/// The ear hears half as loud at about a quarter. This does not depend on the volume bar: moving
/// the bar's way down instead was hardly heard by someone who listens quietly.
fn gain(loudness: f64) -> f64 {
    loudness * loudness
}

impl Fade {
    pub fn set_seconds(&self, seconds: u8) {
        self.seconds.store(seconds.min(MAX_SECONDS), Ordering::Relaxed);
    }

    pub fn hush(&self, hushed: bool) {
        self.hushed.store(hushed, Ordering::Relaxed);
    }

    pub fn is_hushed(&self) -> bool {
        self.hushed.load(Ordering::Relaxed)
    }

    fn set_gain(&self, gain: f64) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    fn length_ms(&self) -> u64 {
        u64::from(self.seconds.load(Ordering::Relaxed)) * 1000
    }
}

/// How loud the song should be, from 0 to 1, or `None` when it is not time to fade.
fn loudness(status: &LocalEngineStatus, since_ms: u64, fade_ms: u64) -> Option<(f64, u64)> {
    let track = status.current_track.as_ref()?;
    // A song on repeat has no other song to go to, and neither has a podcast.
    if fade_ms == 0
        || !status.is_playing
        || status.repeat_mode == "track"
        || !track.uri.starts_with("spotify:track:")
        || track.duration_ms < fade_ms + SHORTEST_BESIDES_FADE_MS
    {
        return None;
    }
    let left = track.duration_ms.saturating_sub(u64::from(status.position_ms) + since_ms);
    (left <= fade_ms).then_some((left as f64 / fade_ms as f64, left))
}

/// How loud a song that comes in is, or `None` when it is as loud as it should be.
fn loudness_coming_in(position_ms: u64, fade_ms: u64) -> Option<f64> {
    (position_ms < fade_ms).then_some(position_ms as f64 / fade_ms as f64)
}

/// The song that plays and how far it is.
async fn playing(
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
) -> Option<(String, u64)> {
    let since = tracking.read().await.position_anchor.map_or(0, |at| at.elapsed().as_millis() as u64);
    let status = status.read().await;
    let song = status.current_track_uri.clone().filter(|_| status.is_playing)?;
    Some((song, u64::from(status.position_ms) + since))
}

/// The song, its loudness and what is left of it.
async fn now(
    fade: &Fade,
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
) -> Option<(String, f64, u64)> {
    let since = tracking.read().await.position_anchor.map_or(0, |at| at.elapsed().as_millis() as u64);
    let status = status.read().await;
    let (loudness, left) = loudness(&status, since, fade.length_ms())?;
    Some((status.current_track_uri.clone()?, loudness, left))
}

/// Called when a song starts to play and every second after that.
pub async fn start_if_due(
    fade: &Arc<Fade>,
    status: &Arc<RwLock<LocalEngineStatus>>,
    tracking: &Arc<RwLock<PlaybackTracking>>,
) {
    let Some((song, ..)) = now(fade, status, tracking).await else { return };
    if fade.running.swap(true, Ordering::AcqRel) {
        return;
    }
    let (fade, status) = (Arc::clone(fade), Arc::clone(status));
    let tracking = Arc::clone(tracking);
    tokio::spawn(async move {
        if fade_out(&fade, &status, &tracking, &song).await {
            fade_in(&fade, &status, &tracking, &song).await;
        }
        // Whatever ended the fade, the next sound is as loud as the user wants it.
        fade.set_gain(1.0);
        fade.running.store(false, Ordering::Release);
    });
}

/// Whether the song came to its end, and was not paused, changed or moved back.
async fn fade_out(
    fade: &Fade,
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
    song: &str,
) -> bool {
    let mut last_left = u64::MAX;
    while let Some((current, loudness, left)) = now(fade, status, tracking).await {
        if current != song {
            break;
        }
        last_left = left;
        fade.set_gain(gain(loudness));
        tokio::time::sleep(STEP).await;
    }
    last_left <= AT_THE_END_MS
}

async fn fade_in(
    fade: &Fade,
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
    ended: &str,
) {
    let mut next = None;
    for _ in 0..NEXT_STEPS {
        // A list of one song on repeat goes on with the same one.
        next = playing(status, tracking)
            .await
            .filter(|(song, position)| song != ended || *position < fade.length_ms());
        if next.is_some() {
            break;
        }
        tokio::time::sleep(STEP).await;
    }
    let Some((next, _)) = next else { return };
    while let Some((song, position)) = playing(status, tracking).await {
        let Some(loudness) = loudness_coming_in(position, fade.length_ms()) else { return };
        if song != next {
            return;
        }
        fade.set_gain(gain(loudness));
        tokio::time::sleep(STEP).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(position_ms: u32) -> LocalEngineStatus {
        LocalEngineStatus {
            is_playing: true,
            position_ms,
            current_track: serde_json::from_value(serde_json::json!({
                "id": "a", "uri": "spotify:track:a", "name": "", "artists": [], "albumName": "",
                "albumImageUrl": null, "durationMs": 200_000, "explicit": false,
            }))
            .unwrap(),
            ..LocalEngineStatus::default()
        }
    }

    #[test]
    fn gets_quieter_towards_the_end() {
        assert_eq!(loudness(&at(189_000), 0, 10_000), None);
        assert_eq!(loudness(&at(190_000), 0, 10_000), Some((1.0, 10_000)));
        assert_eq!(loudness(&at(194_000), 1_000, 10_000), Some((0.5, 5_000)));
        assert_eq!(loudness(&at(199_900), 0, 10_000), Some((0.01, 100)));
    }

    #[test]
    fn the_next_song_comes_up_from_quiet() {
        assert_eq!(loudness_coming_in(0, 4_000), Some(0.0));
        assert_eq!(loudness_coming_in(2_000, 4_000), Some(0.5));
        assert_eq!(loudness_coming_in(4_000, 4_000), None);
        assert_eq!(loudness_coming_in(0, 0), None);
    }

    fn song(uri: &str, position_ms: u32) -> LocalEngineStatus {
        let mut status = at(position_ms);
        status.current_track.as_mut().unwrap().uri = uri.into();
        LocalEngineStatus { current_track_uri: Some(uri.into()), ..status }
    }

    #[tokio::test]
    async fn goes_quiet_and_comes_back_with_the_next_song() {
        let fade = Arc::new(Fade::default());
        fade.set_seconds(8);
        let status = Arc::new(RwLock::new(song("spotify:track:a", 199_900)));
        // Listening quietly must not make the fade smaller.
        status.write().await.volume_percent = 9;
        let tracking = Arc::default();
        let heard = FadeGain(Arc::clone(&fade));
        let wait = || tokio::time::sleep(Duration::from_millis(200));

        start_if_due(&fade, &status, &tracking).await;
        wait().await;
        let quiet = heard.attenuation_factor();
        assert!(quiet < 0.01, "{quiet}");

        // Still quiet when the next song begins, and louder with every second of it.
        *status.write().await = song("spotify:track:b", 0);
        wait().await;
        assert!(heard.attenuation_factor() <= quiet);
        status.write().await.position_ms = 4_000;
        wait().await;
        assert_eq!(heard.attenuation_factor(), 0.25);
        status.write().await.position_ms = 8_000;
        wait().await;
        assert_eq!(heard.attenuation_factor(), 1.0);
    }

    #[tokio::test]
    async fn a_song_the_user_picks_during_the_fade_is_loud_at_once() {
        let fade = Arc::new(Fade::default());
        fade.set_seconds(8);
        let status = Arc::new(RwLock::new(song("spotify:track:a", 195_000)));
        let tracking = Arc::default();
        start_if_due(&fade, &status, &tracking).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        *status.write().await = song("spotify:track:b", 0);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(FadeGain(fade).attenuation_factor(), 1.0);
    }

    #[test]
    fn leaves_alone_what_has_no_next_song() {
        assert_eq!(loudness(&at(195_000), 0, 0), None);
        let paused = LocalEngineStatus { is_playing: false, ..at(195_000) };
        assert_eq!(loudness(&paused, 0, 10_000), None);
        let repeated = LocalEngineStatus { repeat_mode: "track".into(), ..at(195_000) };
        assert_eq!(loudness(&repeated, 0, 10_000), None);
        let mut episode = at(195_000);
        episode.current_track.as_mut().unwrap().uri = "spotify:episode:a".into();
        assert_eq!(loudness(&episode, 0, 10_000), None);
        let mut short = at(5_000);
        short.current_track.as_mut().unwrap().duration_ms = 15_000;
        assert_eq!(loudness(&short, 0, 10_000), None);
    }
}
