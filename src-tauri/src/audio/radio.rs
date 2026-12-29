//! What plays after a song that was started on its own, for example from the search. Such a song is
//! a list of one: with "repeat" on, the player would start it again and again.

use super::reconnect::ResumePoint;
use super::{LocalAudioEngine, RADIO_SONGS};
use librespot_core::Session;
use rand::seq::SliceRandom;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// The song only starts after the lookup.
const LOOKUP_LIMIT: Duration = Duration::from_millis(1800);
/// Nothing plays any more by then, so it may take longer.
const NEXT_LOOKUP_LIMIT: Duration = Duration::from_secs(8);

pub(super) fn is_song(uri: &str) -> bool {
    uri.starts_with("spotify:track:")
}

/// The song first, then the others in a new order each time.
fn song_first(song: &str, mut others: Vec<String>) -> Vec<String> {
    others.retain(|uri| is_song(uri) && uri != song);
    others.shuffle(&mut rand::thread_rng());
    others.truncate(RADIO_SONGS);
    others.insert(0, song.to_string());
    others
}

/// What goes on after a list that is over: nothing that was just played, unless there is nothing else.
fn songs_after(last: &str, played: &[String], others: Vec<String>) -> Vec<String> {
    let mut songs = song_first(last, others);
    songs.remove(0);
    let new: Vec<String> = songs.iter().filter(|uri| !played.contains(uri)).cloned().collect();
    if new.is_empty() { songs } else { new }
}

impl LocalAudioEngine {
    /// Runs for the whole life of the app. A radio has an end, which Spotify's players do not let
    /// the user notice.
    pub async fn go_on_after_radios(self: std::sync::Arc<Self>) {
        while let Some(last) = self.radio_over_due.lock().await.recv().await {
            // What follows in a Jam is not up to a guest.
            if !self.next_is_chosen_elsewhere() && !self.is_guest() {
                self.go_on_after(&last).await;
            }
        }
    }

    async fn go_on_after(&self, last: &str) {
        let (pick, pauses) = (self.picks.load(Ordering::Acquire), self.pauses.load(Ordering::Acquire));
        let Some(played) = self.recovery.source().as_ref().map(|source| source.uris.clone()) else {
            return;
        };
        let songs = songs_after(last, &played, self.radio_songs(last, NEXT_LOOKUP_LIMIT).await);
        let changed_mind = !self.is_last_pick(pick)
            || self.pauses.load(Ordering::Acquire) != pauses
            || self.next_is_chosen_elsewhere()
            || self.status.read().await.is_playing;
        if songs.is_empty() || changed_mind {
            return;
        }
        let point = ResumePoint {
            context_uri: None,
            track_uri: songs.first().cloned(),
            uris: songs,
            position_ms: 0,
            playing: true,
        };
        if let Err(e) = self.load_resume_point(&point).await {
            log::warn!("could not go on after the radio: {e}");
        }
    }

    pub fn new_pick(&self) -> u64 {
        self.picks.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// False once the user started something else.
    pub fn is_last_pick(&self, pick: u64) -> bool {
        self.picks.load(Ordering::Acquire) == pick
    }

    /// The playlist Spotify makes as the radio of a song or an artist.
    pub(super) async fn radio_playlist_id(&self, session: &Session, seed_uri: &str) -> Option<String> {
        let endpoint = format!("/inspiredby-mix/v2/seed_to_playlist/{seed_uri}?response-format=json");
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &endpoint, None, None)
            .await
            .ok()?;
        let answer: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let playlist = answer["mediaItems"][0]["uri"].as_str()?;
        playlist.rsplit(':').next().map(str::to_string)
    }

    /// Reads no names or covers, which would take longer than there is time.
    async fn radio_uris(&self, song: &str) -> Option<Vec<String>> {
        let session = self.session().await?;
        let playlist = self.radio_playlist_id(&session, song).await?;
        let uris = self.playlist_contents(&playlist).await.ok()?.uris;
        uris.iter().any(|uri| is_song(uri) && uri != song).then_some(uris)
    }

    async fn radio_songs(&self, song: &str, limit: Duration) -> Vec<String> {
        let lookup = async {
            match self.radio_uris(song).await {
                Some(others) => others,
                None => self.fetch_track_radio(song).await.into_iter().map(|t| t.uri).collect(),
            }
        };
        let others = tokio::time::timeout(limit, lookup).await.unwrap_or_default();
        if others.is_empty() {
            log::warn!("no radio found to play after the song");
        }
        others
    }

    /// Nothing follows this song when it is played on its own.
    pub fn play_alone(&self, song: Option<String>) {
        *self.alone.lock().unwrap_or_else(|e| e.into_inner()) = song;
    }

    /// While listening along with someone, their next song follows. It may be asked for in the very
    /// moment the last one ends, so it does not matter which song `alone` names.
    fn next_is_chosen_elsewhere(&self) -> bool {
        self.alone.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    fn stands_alone(&self, song: &str) -> bool {
        self.alone.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(song)
    }

    /// Puts the radio of a song behind it. A list of several songs, a podcast episode and a song
    /// without a radio stay as they are.
    pub async fn followed_by_radio(&self, uris: Vec<String>) -> Vec<String> {
        let [song] = uris.as_slice() else {
            return uris;
        };
        if !is_song(song) || self.stands_alone(song) {
            return uris;
        }
        song_first(song, self.radio_songs(song, LOOKUP_LIMIT).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_last_pick_counts_and_only_single_songs_get_a_radio() {
        let engine = LocalAudioEngine::default();
        let first = engine.new_pick();
        assert!(engine.is_last_pick(first));
        let second = engine.new_pick();
        assert!(!engine.is_last_pick(first) && engine.is_last_pick(second));

        for uris in [vec!["spotify:episode:x"], vec!["spotify:track:a", "spotify:track:b"], vec![]] {
            let uris: Vec<String> = uris.into_iter().map(str::to_string).collect();
            assert_eq!(engine.followed_by_radio(uris.clone()).await, uris);
        }
        // Without a connection the song still plays.
        let song = vec!["spotify:track:a".to_string()];
        assert_eq!(engine.followed_by_radio(song.clone()).await, song);
    }

    #[tokio::test]
    async fn no_radio_replaces_the_next_song_of_someone_else() {
        let engine = std::sync::Arc::new(LocalAudioEngine::default());
        assert!(!engine.next_is_chosen_elsewhere());
        engine.play_alone(Some("spotify:track:a".into()));
        // The next one was asked for just before the end of the first was noticed.
        engine.play_alone(Some("spotify:track:b".into()));
        assert!(!engine.stands_alone("spotify:track:a"));
        assert!(engine.next_is_chosen_elsewhere());
        engine.play_alone(None);
        assert!(!engine.next_is_chosen_elsewhere());
    }

    #[test]
    fn goes_on_with_songs_that_were_not_just_played() {
        let uris = |ids: &[&str]| ids.iter().map(|id| format!("spotify:track:{id}")).collect::<Vec<_>>();
        let played = uris(&["a", "b", "c"]);
        assert_eq!(songs_after("spotify:track:c", &played, uris(&["a", "c", "d"])), uris(&["d"]));
        assert_eq!(songs_after("spotify:track:c", &played, uris(&["b", "c"])), uris(&["b"]));
        assert!(songs_after("spotify:track:c", &played, Vec::new()).is_empty());
    }

    #[test]
    fn other_songs_follow_the_one_that_was_picked() {
        let uris = |ids: &[&str]| ids.iter().map(|id| format!("spotify:{id}")).collect::<Vec<_>>();
        let mut list = song_first(
            "spotify:track:a",
            uris(&["track:b", "track:a", "episode:x", "track:c"]),
        );
        assert_eq!(list.remove(0), "spotify:track:a");
        list.sort();
        assert_eq!(list, uris(&["track:b", "track:c"]));
        assert_eq!(song_first("spotify:track:a", Vec::new()), uris(&["track:a"]));
    }
}
