//! Listening along: Spox plays the songs of a followed person as they go from one to the next.
//! Spotify tells which song a person plays and when it began, and nothing about jumps within it.

use crate::audio::reconnect::{ConnectionPhase, ResumePoint};
use crate::audio::LocalEngineStatus;
use crate::commands::AppState;
use crate::spotify::{FriendActivityItem, TrackItem};
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Listener, Manager, State};
use tokio::sync::Notify;

const CHANGED_EVENT: &str = "spox://along";
const SONG_EVENT: &str = "spox://along-song";
const TICK: Duration = Duration::from_secs(1);
/// Spotify tells about a new song by itself. This is for when that message gets lost.
const ASK_EVERY: Duration = Duration::from_secs(30);
/// A song that is not there by then was not started.
const START_LIMIT: Duration = Duration::from_secs(25);
/// While one song gives way to the next, the engine may name another for a moment.
const OTHER_LIMIT: Duration = Duration::from_secs(4);
/// Someone who plays nothing for this long is done listening.
const QUIET_LIMIT: Duration = Duration::from_secs(45 * 60);
/// A song that stops this close to its end was heard to the end.
const END_MS: u64 = 4_000;
/// Not worth a jump into the song.
const JUST_BEGAN_MS: u64 = 3_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlongView {
    user_uri: String,
    user_name: String,
    user_image_url: Option<String>,
    track_uri: String,
    /// The song is over and the person has not gone on to another one.
    waiting: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AlongSong {
    track: TrackItem,
    position_ms: u64,
    /// The user just chose the person.
    asked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Heard {
    /// The song of the person, with what is left of it.
    Theirs { playing: bool, left_ms: u64 },
    Another,
    Nothing,
    /// The engine has no connection.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Keep,
    Play,
    Stop,
}

struct Following {
    person: FriendActivityItem,
    /// Address and start of the song that was started here.
    song: (String, i64),
    /// Its address in the player. Spotify may have the same recording under several.
    played_as: String,
    duration_ms: u64,
    started: Instant,
    began: bool,
    ended: bool,
    paused: bool,
    left: Option<(Instant, u64)>,
    quiet_since: Instant,
    /// Since when the engine plays something else.
    other_since: Option<Instant>,
}

/// Where the person is in a song now. Its beginning when that is over already.
fn position(began_ms: i64, now_ms: i64, duration_ms: u64) -> u64 {
    let passed = u64::try_from(now_ms - began_ms).unwrap_or(0);
    let fits = passed >= JUST_BEGAN_MS && passed + END_MS < duration_ms;
    if fits { passed } else { 0 }
}

fn heard(status: &LocalEngineStatus, song: [&str; 2]) -> Heard {
    if status.connection != ConnectionPhase::Connected {
        return Heard::Unknown;
    }
    match status.current_track_uri.as_deref() {
        None => Heard::Nothing,
        Some(uri) if song.contains(&uri) => {
            let duration = status.current_track.as_ref().map_or(0, |track| track.duration_ms);
            Heard::Theirs {
                playing: status.is_playing,
                left_ms: duration.saturating_sub(u64::from(status.position_ms)),
            }
        }
        Some(_) => Heard::Another,
    }
}

impl Following {
    fn new(person: FriendActivityItem, now: Instant) -> Self {
        Self {
            song: (person.track_uri.clone(), person.timestamp_ms),
            played_as: person.track_uri.clone(),
            person,
            duration_ms: 0,
            started: now,
            began: false,
            ended: false,
            paused: false,
            left: None,
            quiet_since: now,
            other_since: None,
        }
    }

    fn song_names(&self) -> [&str; 2] {
        [&self.song.0, &self.played_as]
    }

    /// The user started this song by themselves. It is fine when the person plays it as well.
    fn is_theirs(&self, uri: &str) -> bool {
        uri == self.person.track_uri || self.song_names().contains(&uri)
    }

    fn view(&self) -> AlongView {
        AlongView {
            user_uri: self.person.user_uri.clone(),
            user_name: self.person.user_name.clone(),
            user_image_url: self.person.user_image_url.clone(),
            track_uri: self.song.0.clone(),
            waiting: self.ended,
        }
    }

    fn was_near_the_end(&self, now: Instant) -> bool {
        self.left.is_some_and(|(at, left)| {
            left.saturating_sub(now.duration_since(at).as_millis() as u64) < END_MS
        })
    }

    fn step(&mut self, heard: Heard, now: Instant) -> Step {
        let other_for = (heard == Heard::Another)
            .then(|| now.duration_since(*self.other_since.get_or_insert(now)));
        if other_for.is_none() {
            self.other_since = None;
        }
        match heard {
            Heard::Theirs { playing: true, left_ms } => {
                (self.began, self.ended, self.paused) = (true, false, false);
                self.left = Some((now, left_ms));
                self.quiet_since = now;
            }
            // Loading, or stopped by the user, or over.
            Heard::Theirs { playing: false, .. } | Heard::Nothing if self.began && !self.ended && !self.paused => {
                if self.was_near_the_end(now) {
                    self.ended = true;
                } else {
                    self.paused = true;
                }
            }
            Heard::Another
                if other_for > Some(OTHER_LIMIT)
                    && (self.began || now.duration_since(self.started) > START_LIMIT) =>
            {
                return Step::Stop;
            }
            // Another player than the engine makes the music, as far as anyone knows.
            Heard::Unknown | Heard::Nothing if !self.began => {
                let over = Duration::from_millis(self.duration_ms);
                self.ended = self.duration_ms > 0 && now.duration_since(self.started) >= over;
            }
            _ => {}
        }
        if now.duration_since(self.quiet_since) > QUIET_LIMIT {
            return Step::Stop;
        }
        let (uri, began_at) = (&self.person.track_uri, self.person.timestamp_ms);
        let new = *uri != self.song.0 || (self.ended && began_at > self.song.1);
        if new && self.person.is_playing && !self.paused { Step::Play } else { Step::Keep }
    }

    fn start(&mut self, played_as: &str, duration_ms: u64, now: Instant) {
        self.song = (self.person.track_uri.clone(), self.person.timestamp_ms);
        self.played_as = played_as.to_string();
        self.duration_ms = duration_ms;
        (self.began, self.ended, self.left, self.other_since) = (false, false, None, None);
        (self.started, self.quiet_since) = (now, now);
    }
}

#[derive(Default)]
pub struct ListenAlong {
    following: Mutex<Option<Following>>,
    /// The person did something, or there is someone new.
    news: Notify,
}

impl ListenAlong {
    fn with<T>(&self, use_it: impl FnOnce(&mut Option<Following>) -> T) -> T {
        use_it(&mut self.following.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn view(&self) -> Option<AlongView> {
        self.with(|following| following.as_ref().map(Following::view))
    }

    pub fn is_on(&self) -> bool {
        self.with(|following| following.is_some())
    }

    pub fn stop(&self, app: &AppHandle) {
        let was = self.with(Option::take);
        app.state::<AppState>().audio.play_alone(None);
        if was.is_some() {
            let _ = app.emit(CHANGED_EVENT, None::<AlongView>);
        }
    }
}

/// Runs for the whole life of the app.
pub async fn keep_following(app: AppHandle) {
    let handle = app.clone();
    app.listen("spox://friend-activity", move |_| {
        handle.state::<AppState>().along.news.notify_one();
    });
    let state = app.state::<AppState>();
    let mut asked = Instant::now();
    loop {
        if state.along.view().is_none() {
            state.along.news.notified().await;
            continue;
        }
        let news = tokio::time::timeout(TICK, state.along.news.notified()).await.is_ok();
        if news || asked.elapsed() >= ASK_EVERY {
            asked = Instant::now();
            look_again(&state).await;
        }
        follow(&app, &state).await;
    }
}

/// What the person plays by now. Somebody who no longer shares it plays nothing.
async fn look_again(state: &AppState) {
    let Ok(people) = state.audio.fetch_friend_activity().await else { return };
    state.along.with(|following| {
        let Some(following) = following else { return };
        match people.into_iter().find(|person| person.user_uri == following.person.user_uri) {
            Some(person) => following.person = person,
            None => following.person.is_playing = false,
        }
    });
}

async fn follow(app: &AppHandle, state: &AppState) {
    let status = state.audio.status().await;
    let (before, step) = state.along.with(|following| {
        let Some(following) = following else { return (None, Step::Keep) };
        let before = following.view();
        (Some(before), following.step(heard(&status, following.song_names()), Instant::now()))
    });
    match step {
        Step::Stop => {
            log::warn!("listening along ended: {:?} plays", status.current_track_uri);
            return state.along.stop(app);
        }
        Step::Play => {
            if let Err(e) = play(app, state, false).await {
                log::warn!("listening along: {e}");
            }
        }
        Step::Keep => {}
    }
    let after = state.along.view();
    if after.is_some() && after != before {
        let _ = app.emit(CHANGED_EVENT, after);
    }
}

/// Starts the song of the person where they are in it.
async fn play(app: &AppHandle, state: &AppState, asked: bool) -> Result<(), String> {
    let Some(person) = state.along.with(|f| f.as_ref().map(|f| f.person.clone())) else {
        return Ok(());
    };
    let known = state.audio.tracks_of(std::slice::from_ref(&person.track_uri)).await;
    let track = known.ok().and_then(|songs| songs.into_iter().next()).unwrap_or_else(|| song_of(&person));
    let still_wanted = state.along.with(|following| match following {
        Some(f) if f.person.user_uri == person.user_uri => {
            // Something newer may have come during the lookup, which the next step sees.
            let newest = std::mem::replace(&mut f.person, person.clone());
            f.start(&track.uri, track.duration_ms, Instant::now());
            f.person = newest;
            true
        }
        _ => false,
    });
    if !still_wanted {
        return Ok(());
    }
    let now = chrono::Utc::now().timestamp_millis();
    let position_ms = position(person.timestamp_ms, now, track.duration_ms);
    // The next song is the choice of the person, so no radio follows this one.
    state.audio.play_alone(Some(track.uri.clone()));
    if app.get_webview_window("main").is_some() {
        // The page plays it with whatever engine is chosen.
        return app.emit_to("main", SONG_EVENT, AlongSong { track, position_ms, asked }).map_err(|e| e.to_string());
    }
    let song = ResumePoint {
        context_uri: None,
        uris: vec![track.uri.clone()],
        track_uri: Some(track.uri),
        position_ms: position_ms as u32,
        playing: true,
    };
    crate::commands::playback::play_here(app, state, song, None).await
}

/// For what `tracks_of` does not know, such as a podcast.
fn song_of(person: &FriendActivityItem) -> TrackItem {
    TrackItem {
        id: person.track_uri.rsplit(':').next().unwrap_or_default().to_string(),
        uri: person.track_uri.clone(),
        name: person.track_name.clone(),
        artists: vec![person.artist_name.clone()],
        artist_uris: person.artist_uri.iter().cloned().collect(),
        album_name: person.album_name.clone(),
        album_uri: person.album_uri.clone(),
        album_image_url: person.track_image_url.clone(),
        ..TrackItem::default()
    }
}

#[tauri::command]
pub fn get_listen_along(state: State<'_, AppState>) -> Option<AlongView> {
    state.along.view()
}

#[tauri::command]
pub async fn listen_along(
    app: AppHandle,
    state: State<'_, AppState>,
    user_uri: String,
) -> Result<AlongView, String> {
    if state.audio.is_guest() {
        return Err("Birine eşlik etmek için önce Jam'den ayrıl.".into());
    }
    let people = state.audio.fetch_friend_activity().await?;
    let person = people
        .into_iter()
        .find(|person| person.user_uri == user_uri && person.is_playing)
        .ok_or("Bu kişi şu an bir şey dinlemiyor.")?;
    let following = Following::new(person, Instant::now());
    let view = following.view();
    state.along.with(|current| *current = Some(following));
    if let Err(e) = play(&app, &state, true).await {
        state.along.stop(&app);
        return Err(e);
    }
    let _ = app.emit(CHANGED_EVENT, Some(&view));
    state.along.news.notify_one();
    Ok(view)
}

/// The user started a song or, without `track_uri`, a list. False when that ended listening along.
#[tauri::command]
pub fn picked_while_along(app: AppHandle, state: State<'_, AppState>, track_uri: Option<String>) -> bool {
    let stays = state.along.with(|following| {
        let Some(f) = following else { return false };
        let theirs = track_uri.as_deref().is_some_and(|uri| f.is_theirs(uri));
        if theirs && !f.song_names().contains(&track_uri.as_deref().unwrap_or_default()) {
            // The person went on to it, and the user was faster than the next look.
            let uri = f.person.track_uri.clone();
            f.start(&uri, 0, Instant::now());
        }
        theirs
    });
    if stays {
        state.audio.play_alone(track_uri);
    } else {
        state.along.stop(&app);
    }
    stays
}

#[tauri::command]
pub fn stop_listening_along(app: AppHandle, state: State<'_, AppState>) {
    state.along.stop(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(song: &str, timestamp_ms: i64, is_playing: bool) -> FriendActivityItem {
        FriendActivityItem {
            timestamp_ms,
            is_playing,
            user_name: "Ada".into(),
            user_uri: "spotify:user:ada".into(),
            user_image_url: None,
            track_name: song.into(),
            track_uri: song.into(),
            track_image_url: None,
            artist_name: String::new(),
            artist_uri: None,
            album_name: String::new(),
            album_uri: None,
            context_name: None,
            context_uri: None,
        }
    }

    const PLAYING: Heard = Heard::Theirs { playing: true, left_ms: 100_000 };
    const STOPPED: Heard = Heard::Theirs { playing: false, left_ms: 100_000 };

    #[test]
    fn begins_where_the_person_is() {
        assert_eq!(position(1_000, 61_000, 200_000), 60_000);
        assert_eq!(position(1_000, 3_000, 200_000), 0, "just began");
        assert_eq!(position(1_000, 400_000, 200_000), 0, "over by the clock");
        assert_eq!(position(9_000, 1_000, 200_000), 0, "a clock that is behind");
    }

    #[test]
    fn goes_on_to_the_next_song_of_the_person() {
        let now = Instant::now();
        let mut f = Following::new(person("a", 1, true), now);
        assert_eq!(f.step(PLAYING, now), Step::Keep);
        f.person = person("b", 2, true);
        assert_eq!(f.step(PLAYING, now), Step::Play);
        f.start("b", 1_000, now);
        assert_eq!(f.step(Heard::Another, now), Step::Keep, "the old song until the new one is there");
    }

    #[test]
    fn a_song_of_the_users_own_ends_it() {
        let now = Instant::now();
        let mut f = Following::new(person("a", 1, true), now);
        f.step(PLAYING, now);
        assert_eq!(f.step(Heard::Another, now), Step::Keep, "it may only be the change of songs");
        assert_eq!(f.step(Heard::Another, now + OTHER_LIMIT + TICK), Step::Stop);
    }

    #[test]
    fn another_song_for_a_moment_does_not_end_it() {
        let now = Instant::now();
        let mut f = Following::new(person("a", 1, true), now);
        f.step(PLAYING, now);
        f.step(Heard::Another, now + TICK);
        f.step(PLAYING, now + 2 * TICK);
        assert_eq!(f.step(Heard::Another, now + OTHER_LIMIT * 2), Step::Keep);
    }

    #[test]
    fn a_song_is_known_by_each_of_its_addresses() {
        let mut f = Following::new(person("a", 1, true), Instant::now());
        f.person = person("b", 2, true);
        assert!(f.is_theirs("b") && f.is_theirs("a") && !f.is_theirs("c"));
        f.start("b-elsewhere", 1_000, Instant::now());
        let status = |uri: &str| LocalEngineStatus {
            connection: ConnectionPhase::Connected,
            current_track_uri: Some(uri.into()),
            is_playing: true,
            ..LocalEngineStatus::default()
        };
        for uri in ["b", "b-elsewhere"] {
            assert!(matches!(heard(&status(uri), f.song_names()), Heard::Theirs { playing: true, .. }));
        }
        assert_eq!(heard(&status("a"), f.song_names()), Heard::Another);
    }

    #[test]
    fn a_pause_of_the_user_is_kept_until_they_go_on() {
        let now = Instant::now();
        let mut f = Following::new(person("a", 1, true), now);
        f.step(PLAYING, now);
        f.step(STOPPED, now);
        f.person = person("b", 2, true);
        assert_eq!(f.step(STOPPED, now), Step::Keep);
        assert!(!f.view().waiting);
        assert_eq!(f.step(PLAYING, now), Step::Play);
    }

    #[test]
    fn waits_after_the_end_and_plays_a_repeated_song_again() {
        let now = Instant::now();
        let mut f = Following::new(person("a", 1, true), now);
        f.step(Heard::Theirs { playing: true, left_ms: 2_000 }, now);
        assert_eq!(f.step(Heard::Nothing, now), Step::Keep);
        assert!(f.view().waiting);
        f.person = person("a", 200, true);
        assert_eq!(f.step(Heard::Nothing, now), Step::Play);
    }

    #[test]
    fn gives_up_on_someone_who_stays_silent() {
        let now = Instant::now();
        let mut f = Following::new(person("a", 1, false), now);
        f.step(Heard::Theirs { playing: true, left_ms: 0 }, now);
        assert_eq!(f.step(Heard::Nothing, now + QUIET_LIMIT + TICK), Step::Stop);
    }
}
