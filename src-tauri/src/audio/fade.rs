//! Fades a song out before the next one. It runs here and not in the window, which is gone while
//! Spox plays in the tray. Only the sound changes: the volume on screen and in Spotify stays.

use super::{percent_to_u16, ActiveRuntime, LocalEngineStatus, PlaybackTracking};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

pub const MAX_SECONDS: u8 = 12;
/// Below this a song would just seem to be over.
const QUIETEST: f64 = 0.08;
/// The next song is asked for this long before the end, because it takes a moment to start.
const NEXT_BEFORE_END_MS: u64 = 800;
/// Songs that are hardly longer than the fade are left alone.
const SHORTEST_BESIDES_FADE_MS: u64 = 8_000;
const STEP: Duration = Duration::from_millis(80);
/// How long the next song may take before the volume comes back anyway.
const NEXT_STEPS: u32 = 60;

#[derive(Default)]
pub struct Fade {
    seconds: AtomicU8,
    running: AtomicBool,
}

impl Fade {
    pub fn set_seconds(&self, seconds: u8) {
        self.seconds.store(seconds.min(MAX_SECONDS), Ordering::Relaxed);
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
    (left <= fade_ms).then(|| ((left as f64 / fade_ms as f64).max(QUIETEST), left))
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
    runtime: &Arc<RwLock<Option<ActiveRuntime>>>,
) {
    let Some((song, ..)) = now(fade, status, tracking).await else { return };
    if fade.running.swap(true, Ordering::AcqRel) {
        return;
    }
    let (fade, status) = (Arc::clone(fade), Arc::clone(status));
    let (tracking, runtime) = (Arc::clone(tracking), Arc::clone(runtime));
    tokio::spawn(async move {
        run(&fade, &status, &tracking, &runtime, &song).await;
        // Whatever ended the fade, the next sound is as loud as the user wants it.
        let volume = status.read().await.volume_percent;
        if let Some(rt) = runtime.read().await.as_ref() {
            rt.mixer.set_volume(percent_to_u16(volume));
        }
        fade.running.store(false, Ordering::Release);
    });
}

async fn run(
    fade: &Fade,
    status: &RwLock<LocalEngineStatus>,
    tracking: &RwLock<PlaybackTracking>,
    runtime: &RwLock<Option<ActiveRuntime>>,
    song: &str,
) {
    // Ends when the song is paused, changed or moved back.
    while let Some((current, loudness, left)) = now(fade, status, tracking).await {
        if current != song {
            return;
        }
        let volume = status.read().await.volume_percent;
        {
            let runtime = runtime.read().await;
            let Some(rt) = runtime.as_ref() else { return };
            rt.mixer.set_volume((f64::from(percent_to_u16(volume)) * loudness) as u16);
            if left <= NEXT_BEFORE_END_MS && rt.spirc.next().is_err() {
                return;
            }
        }
        if left <= NEXT_BEFORE_END_MS {
            for _ in 0..NEXT_STEPS {
                tokio::time::sleep(STEP).await;
                match now(fade, status, tracking).await {
                    Some((current, ..)) if current == song => {}
                    _ => return,
                }
            }
            return;
        }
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
        assert_eq!(loudness(&at(199_900), 0, 10_000), Some((QUIETEST, 100)));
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
