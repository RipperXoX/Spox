//! Keeps the local librespot engine connected.
//!
//! Runs in Rust (not in the WebView) so it also works while the window is closed to the tray.
//! A dropped session is replaced with growing delays, and whatever was playing is loaded again at
//! the same position. The pure decision logic lives here too, so it can be unit tested.

use super::key_retry::KeyRetry;
use super::{AudioError, LocalAudioEngine};
use crate::auth::AuthManager;
use futures_util::FutureExt;
use librespot_core::packet::PacketType;
use librespot_core::Session;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};
use tauri::AppHandle;
use tokio::sync::Notify;

/// Seconds before each further attempt after a failed one. The last delay repeats.
const RETRY_DELAYS_SECS: [u64; 6] = [5, 15, 60, 120, 300, 600];
/// A session dropping more often than this within the window waits before it reconnects.
const DROP_LIMIT: usize = 6;
const STALL_LIMIT: usize = 3;
const LIMIT_WINDOW: Duration = Duration::from_secs(600);
/// librespot gives up on a song after 8 s without data, so this has to come just before.
const STALL_AFTER: Duration = Duration::from_secs(7);
/// Spirc waits for Spotify's servers without a time limit and ignores every command meanwhile. A
/// working one reacts well within this time, even when it has to look up a list first.
const ANSWER_AFTER: Duration = Duration::from_secs(10);
/// Rejected logins in a row before giving up (a single one can be a passing server problem).
const REJECTION_LIMIT: usize = 3;
const IDLE_TICK: Duration = Duration::from_secs(10);
const RETRY_TICK: Duration = Duration::from_secs(2);
/// Wall-clock time beyond a timer's own length that means the computer was asleep.
const SLEEP_GAP: Duration = Duration::from_secs(30);
/// How long after Spox stopped being the active device a drop still belongs to the same event.
const TAKEOVER_GRACE: Duration = Duration::from_secs(15);
/// Waits before each packet that tests a new connection.
///
/// About one in ten connections to Spotify's access point opens half a second late. Those still
/// answer at first but go dead within four seconds, which only shows when something is sent.
/// librespot sends nothing before the first song, so that song was lost.
///
/// `librespot.patch` opens another one in place of a late one. This finds what still gets through.
const TEST_DELAYS: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(5)];
const LOOK_EVERY: Duration = Duration::from_secs(2);
const LOOK_EVERY_AT_FIRST: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionPhase {
    Stopped,
    Connecting,
    Connected,
    Reconnecting,
    WaitingNetwork,
    /// Signed out, because Spotify only lets Premium accounts play.
    NotPremium,
    Failed,
}

/// Everything needed to pick playback up again on a new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumePoint {
    pub context_uri: Option<String>,
    /// Track list for playback that was not started from a context.
    pub uris: Vec<String>,
    /// `None` when a whole context was requested without choosing a track.
    pub track_uri: Option<String>,
    pub position_ms: u32,
    pub playing: bool,
}

/// What the app last asked librespot to play.
#[derive(Debug, Clone, Default)]
pub(super) struct LoadedSource {
    pub context_uri: Option<String>,
    pub uris: Vec<String>,
    /// Set once another device took playback over.
    pub inactive_since: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingTrack {
    pub uri: String,
    pub position_ms: u32,
    pub playing: bool,
}

/// A song librespot should start next but has not reacted to yet.
#[derive(Debug)]
struct Unanswered {
    since: Instant,
    /// `None` when it is simply the next one in the list.
    song: Option<ResumePoint>,
}

/// Follows player events to notice audio that silently stopped arriving.
#[derive(Debug, Default)]
pub(super) struct StallWatch {
    heard_at: Option<Instant>,
    playing: bool,
    loading: Option<PendingTrack>,
    unanswered: Option<Unanswered>,
}

impl StallWatch {
    /// A song was requested, or the last one ended and the next has to follow. Asking again does
    /// not start the wait over, so clicking through songs cannot hide a stuck session.
    pub fn ask(&mut self, song: Option<ResumePoint>, now: Instant) {
        let since = self.unanswered.as_ref().map_or(now, |waiting| waiting.since);
        self.unanswered = Some(Unanswered { since, song });
    }

    pub fn answered(&mut self) {
        self.unanswered = None;
    }

    pub fn is_unanswered(&self) -> bool {
        self.unanswered.is_some()
    }

    pub fn asked_song(&self) -> Option<&ResumePoint> {
        self.unanswered.as_ref()?.song.as_ref()
    }

    /// A requested song must not start by itself after a pause.
    pub fn pause_asked(&mut self) {
        match self.unanswered.as_mut().and_then(|waiting| waiting.song.as_mut()) {
            Some(song) => song.playing = false,
            None => self.unanswered = None,
        }
    }

    pub fn loading(&mut self, uri: String, position_ms: u32, now: Instant) {
        self.answered();
        let playing = match &self.loading {
            Some(current) if current.uri == uri => current.playing,
            _ => true,
        };
        self.expect(PendingTrack { uri, position_ms, playing }, now);
    }

    pub fn expect(&mut self, track: PendingTrack, now: Instant) {
        self.loading = Some(track);
        self.heard_at = Some(now);
    }

    pub fn settled(&mut self, playing: bool, now: Instant) {
        self.loading = None;
        self.playing = playing;
        self.heard_at = Some(now);
    }

    pub fn heard(&mut self, now: Instant) {
        self.heard_at = Some(now);
    }

    pub fn pending(&self) -> Option<&PendingTrack> {
        self.loading.as_ref()
    }

    pub fn stalled(&self, now: Instant) -> bool {
        let silent = (self.playing || self.loading.is_some())
            && self
                .heard_at
                .is_some_and(|at| now.saturating_duration_since(at) >= STALL_AFTER);
        let ignored = self
            .unanswered
            .as_ref()
            .is_some_and(|waiting| now.saturating_duration_since(waiting.since) >= ANSWER_AFTER);
        silent || ignored
    }
}

/// Allows at most `max` events per `LIMIT_WINDOW`.
#[derive(Debug)]
struct Limiter {
    max: usize,
    seen: Vec<Instant>,
}

impl Limiter {
    fn new(max: usize) -> Self {
        Self { max, seen: Vec::new() }
    }

    fn allow(&mut self, now: Instant) -> bool {
        self.seen
            .retain(|at| now.saturating_duration_since(*at) < LIMIT_WINDOW);
        if self.seen.len() >= self.max {
            return false;
        }
        self.seen.push(now);
        true
    }
}

fn retry_delay(failed_attempts: usize) -> Duration {
    let index = failed_attempts
        .saturating_sub(1)
        .min(RETRY_DELAYS_SECS.len() - 1);
    Duration::from_secs(RETRY_DELAYS_SECS[index])
}

fn slept_through(started: SystemTime, planned: Duration, now: SystemTime) -> bool {
    now.duration_since(started)
        .is_ok_and(|elapsed| elapsed > planned + SLEEP_GAP)
}

/// Builds the resume point for a session that just ended, or `None` when nothing was on.
pub(super) fn resume_point(
    source: Option<&LoadedSource>,
    pending: Option<&PendingTrack>,
    current: Option<PendingTrack>,
    now: Instant,
) -> Option<ResumePoint> {
    let track = pending.cloned().or(current)?;
    let taken_over = source
        .and_then(|s| s.inactive_since)
        .is_some_and(|at| now.saturating_duration_since(at) > TAKEOVER_GRACE);
    if taken_over {
        return None;
    }
    let context_uri = source.and_then(|s| s.context_uri.clone());
    let mut uris = source.map(|s| s.uris.clone()).unwrap_or_default();
    if context_uri.is_none() && !uris.contains(&track.uri) {
        uris = vec![track.uri.clone()];
    }
    Some(ResumePoint {
        context_uri,
        uris,
        track_uri: Some(track.uri),
        position_ms: track.position_ms,
        playing: track.playing,
    })
}

/// The song a plain "play" starts when no device is active: the one on screen, or the parked one.
/// When both are the same song, the parked one also knows the list it came from.
pub(super) fn song_to_wake(
    on_screen: Option<ResumePoint>,
    parked: Option<ResumePoint>,
) -> Option<ResumePoint> {
    let (Some(shown), Some(kept)) = (&on_screen, &parked) else {
        return on_screen.or(parked);
    };
    if shown.track_uri == kept.track_uri && shown.context_uri.is_none() {
        let position_ms = shown.position_ms;
        return parked.map(|song| ResumePoint { position_ms, ..song });
    }
    on_screen
}

/// How often a session of this age is checked for having died or gone silent. A new one is watched
/// closely while its connection is being tested.
pub(super) fn look_every(age: Duration) -> Duration {
    if age < TEST_DELAYS.iter().sum::<Duration>() + LOOK_EVERY {
        LOOK_EVERY_AT_FIRST
    } else {
        LOOK_EVERY
    }
}

/// The language packet other Spotify clients send after signing in. It gets no answer.
fn language_packet() -> Vec<u8> {
    [&[0, 0, 16, 0, 2][..], b"preferred-locale", b"en"].concat()
}

/// Sends something over a new connection, so that a dead one is reset and replaced now and not
/// when the first song is played.
pub(super) async fn test_connection(session: Session) {
    for delay in TEST_DELAYS {
        tokio::time::sleep(delay).await;
        if session.is_invalid()
            || session.send_packet(PacketType::PreferredLocale, language_packet()).is_err()
        {
            return;
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reconnect state shared between the engine, its session tasks and the supervisor.
pub(super) struct Recovery {
    /// The engine should be running but is not.
    pending: AtomicBool,
    signal: Notify,
    resume: Mutex<Option<ResumePoint>>,
    /// The last song this engine held before Spotify took the active role away from it, which also
    /// happens after a long pause. Play picks it up again.
    parked: Mutex<Option<ResumePoint>>,
    source: Mutex<Option<LoadedSource>>,
    watch: Mutex<StallWatch>,
    stalls: Mutex<Limiter>,
    keys: Mutex<KeyRetry>,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            pending: AtomicBool::new(false),
            signal: Notify::new(),
            resume: Mutex::new(None),
            parked: Mutex::new(None),
            source: Mutex::new(None),
            watch: Mutex::new(StallWatch::default()),
            stalls: Mutex::new(Limiter::new(STALL_LIMIT)),
            keys: Mutex::new(KeyRetry::default()),
        }
    }
}

impl Recovery {
    pub fn is_pending(&self) -> bool {
        self.pending.load(Ordering::Acquire)
    }

    pub fn set_pending(&self, pending: bool) {
        self.pending.store(pending, Ordering::Release);
    }

    /// Wakes the supervisor so it looks again right away.
    pub fn wake(&self) {
        self.signal.notify_one();
    }

    pub fn resume(&self) -> MutexGuard<'_, Option<ResumePoint>> {
        lock(&self.resume)
    }

    pub fn parked(&self) -> MutexGuard<'_, Option<ResumePoint>> {
        lock(&self.parked)
    }

    pub fn source(&self) -> MutexGuard<'_, Option<LoadedSource>> {
        lock(&self.source)
    }

    pub fn watch(&self) -> MutexGuard<'_, StallWatch> {
        lock(&self.watch)
    }

    pub fn keys(&self) -> MutexGuard<'_, KeyRetry> {
        lock(&self.keys)
    }

    /// True when playback stalled and its session may still be replaced for it.
    pub fn take_stall(&self, now: Instant) -> bool {
        self.watch().stalled(now) && lock(&self.stalls).allow(now)
    }

    pub fn clear(&self) {
        self.set_pending(false);
        *self.resume() = None;
        *self.parked() = None;
        *self.source() = None;
        *self.watch() = StallWatch::default();
        self.keys().reset();
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Network {
    Offline,
    Limited,
    Online,
}

/// Windows' own view of the connection. Sends nothing over the network.
/// Only "no connectivity at all" counts as offline: some networks that block Microsoft's probe
/// are reported as local-only although Spotify is reachable.
#[cfg(target_os = "windows")]
fn network() -> Network {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    #[repr(C)]
    #[derive(Default)]
    struct ConnectivityHint {
        level: i32,
        cost: i32,
        approaching_data_limit: u8,
        over_data_limit: u8,
        roaming: u8,
    }
    type GetHint = unsafe extern "system" fn(*mut ConnectivityHint) -> u32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    // Looked up at run time: the function only exists since Windows 10 2004.
    static GET_HINT: OnceLock<Option<GetHint>> = OnceLock::new();
    let get_hint = GET_HINT.get_or_init(|| {
        let name: Vec<u16> = "iphlpapi.dll\0".encode_utf16().collect();
        // SAFETY: both names are NUL-terminated, and the signature matches netioapi.h.
        unsafe {
            let module = LoadLibraryW(name.as_ptr());
            if module.is_null() {
                return None;
            }
            let address = GetProcAddress(module, c"GetNetworkConnectivityHint".as_ptr().cast());
            if address.is_null() {
                return None;
            }
            Some(std::mem::transmute::<*mut c_void, GetHint>(address))
        }
    });

    let Some(get_hint) = get_hint else {
        return Network::Online;
    };
    let mut hint = ConnectivityHint::default();
    // SAFETY: `hint` is a valid, writable NL_NETWORK_CONNECTIVITY_HINT.
    if unsafe { get_hint(&mut hint) } != 0 {
        return Network::Online;
    }
    match hint.level {
        1 => Network::Offline,
        3 | 4 => Network::Online,
        _ => Network::Limited,
    }
}

#[cfg(not(target_os = "windows"))]
fn network() -> Network {
    Network::Online
}

/// Waits before the next attempt. Ends early when asked to, when the internet comes back, or when
/// the computer wakes up; returns true then.
async fn wait_for_retry(recovery: &Recovery, delay: Duration) -> bool {
    let deadline = Instant::now() + delay;
    let mut before = network();
    while Instant::now() < deadline {
        let started = SystemTime::now();
        tokio::select! {
            () = recovery.signal.notified() => return true,
            () = tokio::time::sleep(RETRY_TICK) => {}
        }
        let current = network();
        if (current == Network::Online && before != Network::Online)
            || slept_through(started, RETRY_TICK, SystemTime::now())
        {
            return true;
        }
        before = current;
    }
    false
}

/// Runs for the whole life of the app.
pub async fn supervise(audio: Arc<LocalAudioEngine>, auth: Arc<AuthManager>, app: AppHandle) {
    let recovery = Arc::clone(&audio.recovery);
    let mut drops = Limiter::new(DROP_LIMIT);

    loop {
        if !recovery.is_pending() {
            let started = SystemTime::now();
            tokio::select! {
                () = recovery.signal.notified() => {}
                () = tokio::time::sleep(IDLE_TICK) => {
                    if slept_through(started, IDLE_TICK, SystemTime::now()) {
                        // The old connection is dead after sleep, but it takes librespot over a
                        // minute to notice.
                        audio.end_session().await;
                    }
                }
            }
            continue;
        }

        let mut failed = 0;
        let mut rejected = 0;
        if !drops.allow(Instant::now()) {
            log::warn!("session keeps dropping; waiting before reconnecting");
            audio.set_phase(ConnectionPhase::Reconnecting, Some(&app)).await;
            // The drop itself left a wake-up behind, which must not cut this wait short.
            let _ = recovery.signal.notified().now_or_never();
            wait_for_retry(&recovery, Duration::from_secs(60)).await;
        }

        while recovery.is_pending() {
            if network() == Network::Offline {
                audio.set_phase(ConnectionPhase::WaitingNetwork, Some(&app)).await;
                wait_for_retry(&recovery, RETRY_TICK).await;
                failed = 0;
                continue;
            }
            audio.set_phase(ConnectionPhase::Reconnecting, Some(&app)).await;
            match audio.connect(&auth, &app, true).await {
                Ok(()) => {
                    audio.resume_pending().await;
                    break;
                }
                Err(AudioError::NotRunning) => {
                    // Stopped on purpose while this attempt was starting.
                    if !audio.is_running().await && !recovery.is_pending() {
                        audio.set_phase(ConnectionPhase::Stopped, Some(&app)).await;
                    }
                    break;
                }
                Err(AudioError::SignedOut) => {
                    recovery.clear();
                    audio.set_phase(ConnectionPhase::Stopped, Some(&app)).await;
                    break;
                }
                Err(AudioError::NotPremium) => {
                    recovery.clear();
                    audio.set_phase(ConnectionPhase::NotPremium, Some(&app)).await;
                    break;
                }
                Err(AudioError::Rejected(reason)) => {
                    rejected += 1;
                    failed += 1;
                    if rejected >= REJECTION_LIMIT {
                        log::warn!("login keeps being rejected: {reason}");
                        recovery.set_pending(false);
                        audio.set_phase(ConnectionPhase::Failed, Some(&app)).await;
                        break;
                    }
                }
                Err(_) => {
                    rejected = 0;
                    failed += 1;
                }
            }
            if wait_for_retry(&recovery, retry_delay(failed)).await {
                failed = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(uri: &str, position_ms: u32, playing: bool) -> PendingTrack {
        PendingTrack {
            uri: uri.to_string(),
            position_ms,
            playing,
        }
    }

    #[test]
    fn language_packet_states_its_lengths() {
        let packet = language_packet();
        assert_eq!(packet.len(), 23);
        assert_eq!(usize::from(packet[2]), "preferred-locale".len());
        assert_eq!(usize::from(packet[4]), "en".len());
        assert!(packet.ends_with(b"preferred-localeen"));
    }

    #[test]
    fn new_connections_are_tested_after_they_can_have_died_and_watched_meanwhile() {
        let last_test: Duration = TEST_DELAYS.iter().sum();
        assert!(last_test > Duration::from_secs(4));
        assert_eq!(look_every(Duration::ZERO), LOOK_EVERY_AT_FIRST);
        assert_eq!(look_every(last_test), LOOK_EVERY_AT_FIRST);
        assert_eq!(look_every(last_test + LOOK_EVERY), LOOK_EVERY);
    }

    #[test]
    fn retry_delay_sequence() {
        let delays: Vec<u64> = (0..=8).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(delays, [5, 5, 15, 60, 120, 300, 600, 600, 600]);
    }

    #[test]
    fn limiter_blocks_after_max_and_allows_after_window() {
        let base = Instant::now();
        let mut limiter = Limiter::new(2);

        assert!(limiter.allow(base));
        assert!(limiter.allow(base + Duration::from_secs(1)));
        assert!(!limiter.allow(base + Duration::from_secs(2)));
        assert!(!limiter.allow(base + LIMIT_WINDOW - Duration::from_secs(1)));
        assert!(limiter.allow(base + LIMIT_WINDOW));
    }

    #[test]
    fn slept_through_normal_tick_is_false() {
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let planned = Duration::from_secs(10);

        assert!(!slept_through(base, planned, base + planned));
        assert!(!slept_through(base, planned, base + planned + SLEEP_GAP));
    }

    #[test]
    fn slept_through_long_gap_is_true() {
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let planned = Duration::from_secs(10);
        let now = base + planned + SLEEP_GAP + Duration::from_secs(1);

        assert!(slept_through(base, planned, now));
    }

    #[test]
    fn slept_through_clock_going_backwards_is_false() {
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let started = base + Duration::from_secs(60);

        assert!(!slept_through(started, Duration::from_secs(10), base));
    }

    #[test]
    fn stall_watch_idle_never_stalls() {
        let base = Instant::now();
        let watch = StallWatch::default();

        assert!(!watch.stalled(base));
        assert!(!watch.stalled(base + STALL_AFTER + Duration::from_secs(60)));
    }

    #[test]
    fn stall_watch_playing_stalls_at_threshold() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.settled(true, base);

        assert!(!watch.stalled(base + STALL_AFTER - Duration::from_millis(1)));
        assert!(watch.stalled(base + STALL_AFTER));
    }

    #[test]
    fn stall_watch_heard_resets_timer() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.settled(true, base);

        let heard_at = base + STALL_AFTER - Duration::from_secs(1);
        watch.heard(heard_at);

        assert!(!watch.stalled(base + STALL_AFTER));
        assert!(watch.stalled(heard_at + STALL_AFTER));
    }

    #[test]
    fn stall_watch_settled_false_stops_stalling() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.settled(true, base);
        assert!(watch.stalled(base + STALL_AFTER));

        watch.settled(false, base + STALL_AFTER);
        assert!(!watch.stalled(base + STALL_AFTER * 2));
    }

    #[test]
    fn stall_watch_loading_stalls() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.loading("spotify:track:1".to_string(), 0, base);

        assert!(!watch.stalled(base + STALL_AFTER - Duration::from_millis(1)));
        assert!(watch.stalled(base + STALL_AFTER));
    }

    #[test]
    fn stall_watch_notices_a_request_without_reaction() {
        let base = Instant::now();
        let wanted = song("spotify:track:1", Some("spotify:playlist:a"), 0);
        let mut watch = StallWatch::default();
        watch.ask(Some(wanted.clone()), base);

        // The previous song playing on is no reaction.
        watch.heard(base + ANSWER_AFTER - Duration::from_millis(1));
        assert!(!watch.stalled(base + ANSWER_AFTER - Duration::from_millis(1)));
        assert!(watch.stalled(base + ANSWER_AFTER));
        assert_eq!(watch.asked_song(), Some(&wanted));
    }

    #[test]
    fn stall_watch_asking_again_keeps_the_first_time_and_the_last_song() {
        let base = Instant::now();
        let last = song("spotify:track:2", None, 0);
        let mut watch = StallWatch::default();
        watch.ask(None, base);
        watch.ask(Some(last.clone()), base + ANSWER_AFTER - Duration::from_secs(1));

        assert!(watch.stalled(base + ANSWER_AFTER));
        assert_eq!(watch.asked_song(), Some(&last));
    }

    #[test]
    fn stall_watch_loading_answers_a_request() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.ask(Some(song("spotify:track:1", None, 0)), base);
        watch.loading("spotify:track:1".to_string(), 0, base + Duration::from_secs(1));
        watch.settled(false, base + Duration::from_secs(2));

        assert!(!watch.is_unanswered());
        assert!(!watch.stalled(base + ANSWER_AFTER * 2));
    }

    #[test]
    fn stall_watch_pause_keeps_the_requested_song_quiet() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.ask(Some(ResumePoint { playing: true, ..song("spotify:track:1", None, 0) }), base);
        watch.pause_asked();
        assert!(watch.asked_song().is_some_and(|song| !song.playing));

        let mut watch = StallWatch::default();
        watch.ask(None, base);
        watch.pause_asked();
        assert!(!watch.stalled(base + ANSWER_AFTER));
    }

    #[test]
    fn stall_watch_loading_same_uri_preserves_paused_expect() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.expect(track("spotify:track:1", 1_000, false), base);

        watch.loading("spotify:track:1".to_string(), 2_000, base + Duration::from_secs(1));

        assert_eq!(watch.pending(), Some(&track("spotify:track:1", 2_000, false)));
    }

    #[test]
    fn stall_watch_loading_other_uri_sets_playing() {
        let base = Instant::now();
        let mut watch = StallWatch::default();
        watch.expect(track("spotify:track:1", 1_000, false), base);

        watch.loading("spotify:track:2".to_string(), 0, base + Duration::from_secs(1));

        assert_eq!(watch.pending(), Some(&track("spotify:track:2", 0, true)));
    }

    fn song(track: &str, context: Option<&str>, position_ms: u32) -> ResumePoint {
        ResumePoint {
            context_uri: context.map(str::to_string),
            uris: Vec::new(),
            track_uri: Some(track.to_string()),
            position_ms,
            playing: false,
        }
    }

    #[test]
    fn waking_prefers_the_song_on_screen() {
        let shown = song("spotify:track:1", None, 1_000);
        let parked = song("spotify:track:2", Some("spotify:playlist:a"), 2_000);
        assert_eq!(song_to_wake(Some(shown.clone()), Some(parked)), Some(shown));
    }

    #[test]
    fn waking_the_same_song_keeps_its_list() {
        let shown = song("spotify:track:1", None, 1_000);
        let parked = song("spotify:track:1", Some("spotify:playlist:a"), 2_000);
        assert_eq!(
            song_to_wake(Some(shown), Some(parked)),
            Some(song("spotify:track:1", Some("spotify:playlist:a"), 1_000))
        );
    }

    #[test]
    fn waking_uses_whichever_song_is_known() {
        let known = song("spotify:track:1", None, 0);
        assert_eq!(song_to_wake(None, Some(known.clone())), Some(known.clone()));
        assert_eq!(song_to_wake(Some(known.clone()), None), Some(known));
        assert_eq!(song_to_wake(None, None), None);
    }

    #[test]
    fn resume_point_nothing_playing_is_none() {
        let base = Instant::now();
        assert_eq!(resume_point(None, None, None, base), None);
    }

    #[test]
    fn resume_point_pending_wins_over_current() {
        let base = Instant::now();
        let pending = track("spotify:track:pending", 1_500, false);
        let current = track("spotify:track:current", 5_000, true);

        assert_eq!(
            resume_point(None, Some(&pending), Some(current), base),
            Some(ResumePoint {
                context_uri: None,
                uris: vec!["spotify:track:pending".to_string()],
                track_uri: Some("spotify:track:pending".to_string()),
                position_ms: 1_500,
                playing: false,
            })
        );
    }

    #[test]
    fn resume_point_keeps_context() {
        let base = Instant::now();
        let source = LoadedSource {
            context_uri: Some("spotify:playlist:1".to_string()),
            uris: Vec::new(),
            inactive_since: None,
        };

        assert_eq!(
            resume_point(Some(&source), None, Some(track("spotify:track:1", 2_500, true)), base),
            Some(ResumePoint {
                context_uri: Some("spotify:playlist:1".to_string()),
                uris: Vec::new(),
                track_uri: Some("spotify:track:1".to_string()),
                position_ms: 2_500,
                playing: true,
            })
        );
    }

    #[test]
    fn resume_point_without_context_replaces_uris_when_track_missing() {
        let base = Instant::now();
        let source = LoadedSource {
            context_uri: None,
            uris: vec![
                "spotify:track:a".to_string(),
                "spotify:track:b".to_string(),
            ],
            inactive_since: None,
        };

        assert_eq!(
            resume_point(Some(&source), None, Some(track("spotify:track:c", 100, true)), base),
            Some(ResumePoint {
                context_uri: None,
                uris: vec!["spotify:track:c".to_string()],
                track_uri: Some("spotify:track:c".to_string()),
                position_ms: 100,
                playing: true,
            })
        );
    }

    #[test]
    fn resume_point_keeps_uris_when_track_present() {
        let base = Instant::now();
        let uris = vec![
            "spotify:track:a".to_string(),
            "spotify:track:b".to_string(),
        ];
        let source = LoadedSource {
            context_uri: None,
            uris: uris.clone(),
            inactive_since: None,
        };

        assert_eq!(
            resume_point(Some(&source), None, Some(track("spotify:track:b", 300, true)), base),
            Some(ResumePoint {
                context_uri: None,
                uris,
                track_uri: Some("spotify:track:b".to_string()),
                position_ms: 300,
                playing: true,
            })
        );
    }

    #[test]
    fn resume_point_respects_takeover_grace() {
        let base = Instant::now();
        let source = LoadedSource {
            context_uri: None,
            uris: Vec::new(),
            inactive_since: Some(base),
        };

        assert!(resume_point(
            Some(&source),
            None,
            Some(track("spotify:track:1", 500, true)),
            base + TAKEOVER_GRACE,
        )
        .is_some());

        assert_eq!(
            resume_point(
                Some(&source),
                None,
                Some(track("spotify:track:1", 500, true)),
                base + TAKEOVER_GRACE + Duration::from_secs(1),
            ),
            None
        );
    }

    #[test]
    fn resume_point_without_source_uses_single_track() {
        let base = Instant::now();

        assert_eq!(
            resume_point(None, None, Some(track("spotify:track:solo", 42, true)), base),
            Some(ResumePoint {
                context_uri: None,
                uris: vec!["spotify:track:solo".to_string()],
                track_uri: Some("spotify:track:solo".to_string()),
                position_ms: 42,
                playing: true,
            })
        );
    }
}
