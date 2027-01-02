//! What plays next. The device that plays holds the queue, so it is read from Spotify's view of
//! that device and changed by telling the device. This works the same for Spox and for a phone.

use super::{resolve_tracks_batch, LocalAudioEngine};
use crate::spotify::{QueueState, TrackItem};
use librespot_core::SpotifyUri;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

/// More would only cost memory. The rest moves up as songs are played.
const SHOWN: usize = 20;
/// Several people add songs there, and each of them is told about.
const SHOWN_IN_JAM: usize = 50;
/// Spotify hears of a new song or a changed queue a moment later.
const SETTLE: Duration = Duration::from_millis(450);
const SETTLE_TRIES: usize = 5;

fn next_tracks(player: &Value) -> &[Value] {
    player.get("next_tracks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn uri(track: &Value) -> &str {
    track.get("uri").and_then(Value::as_str).unwrap_or("")
}

/// How often these songs wait among those the user added.
fn times_queued(player: &Value, uris: &[String]) -> usize {
    next_tracks(player).iter().filter(|t| is_queued(t) && uris.iter().any(|u| u == uri(t))).count()
}

fn is_queued(track: &Value) -> bool {
    track.get("provider").and_then(Value::as_str) == Some("queue")
}

/// The username of who put a song into the queue of a Jam.
fn added_by(track: &Value) -> Option<String> {
    let name = track.get("metadata")?.get("queued_by")?.as_str()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// `host` is the username of the user when they have guests, who see who added a song.
fn queued_song(uri: &str, host: Option<&str>) -> Value {
    let mut song = json!({ "uri": uri, "metadata": { "is_queued": "true" }, "provider": "queue" });
    if let Some(host) = host {
        song["metadata"]["queued_by"] = host.into();
    }
    song
}

/// What plays and what follows, with who added it in a Jam.
pub(super) struct SharedQueue {
    pub track: Option<TrackItem>,
    pub track_added_by: Option<String>,
    pub is_playing: bool,
    pub next: QueueState,
}

/// Places in `next_tracks` that hold a song, without the marks between two rounds of a list.
fn song_places(tracks: &[Value]) -> Vec<usize> {
    (0..tracks.len()).filter(|&i| uri(&tracks[i]).starts_with("spotify:track:")).collect()
}

/// Finds the song the user pointed at. The queue may have moved on since it was shown.
fn place_of(tracks: &[Value], index: usize, track_uri: &str) -> Result<(usize, usize), String> {
    song_places(tracks)
        .into_iter()
        .enumerate()
        .filter(|&(_, place)| uri(&tracks[place]) == track_uri)
        .min_by_key(|&(shown, _)| shown.abs_diff(index))
        .ok_or_else(|| "Şarkı artık sırada değil".to_string())
}

/// The songs behind those the user added before, or in front of them.
fn with_added(mut tracks: Vec<Value>, uris: &[String], first: bool, host: Option<&str>) -> Vec<Value> {
    let at = if first { 0 } else { tracks.iter().take_while(|t| is_queued(t)).count() };
    let songs = uris.iter().map(|uri| queued_song(uri, host));
    tracks.splice(at..at, songs);
    tracks
}

fn without(mut tracks: Vec<Value>, index: usize, track_uri: &str) -> Result<Vec<Value>, String> {
    let (_, place) = place_of(&tracks, index, track_uri)?;
    tracks.remove(place);
    Ok(tracks)
}

fn moved(mut tracks: Vec<Value>, from: usize, to: usize, track_uri: &str) -> Result<Vec<Value>, String> {
    let (shown, place) = place_of(&tracks, from, track_uri)?;
    let places = song_places(&tracks);
    let target = (shown + to).saturating_sub(from).min(places.len() - 1);
    let mut track = tracks.remove(place);
    // Between songs the user added it is one of them. As a song of the list it would split them.
    if places[target] < tracks.iter().take_while(|t| is_queued(t)).count() {
        track["provider"] = "queue".into();
        track["metadata"]["is_queued"] = "true".into();
    }
    tracks.insert(places[target], track);
    Ok(tracks)
}

/// The song next, and of what stood before it only the songs the user added. This is not left to a
/// "skip to this song": librespot never returns from one whose song is no longer in its list.
fn jumped(mut tracks: Vec<Value>, index: usize, track_uri: &str) -> Result<Vec<Value>, String> {
    let (_, place) = place_of(&tracks, index, track_uri)?;
    let after = tracks.split_off(place + 1);
    let song = tracks.remove(place);
    let added = tracks.into_iter().filter(is_queued);
    Ok(std::iter::once(song).chain(added).chain(after).collect())
}

/// A song Spotify does not describe must not shift the names of those behind it.
fn described<'a>(tracks: impl Iterator<Item = &'a Value>, songs: &[TrackItem]) -> QueueState {
    let song = |track: &Value| songs.iter().find(|song| song.uri == uri(track)).cloned();
    let next: Vec<(TrackItem, &Value)> = tracks.filter_map(|track| Some((song(track)?, track))).collect();
    QueueState {
        queued: next.iter().take_while(|(_, track)| is_queued(track)).count(),
        added_by: next.iter().map(|(_, track)| added_by(track)).collect(),
        queue: next.into_iter().map(|(song, _)| song).collect(),
    }
}

fn set_queue(player: &Value, next: Vec<Value>) -> Value {
    json!({
        "endpoint": "set_queue",
        "next_tracks": next,
        "prev_tracks": player.get("prev_tracks").cloned().unwrap_or_else(|| json!([])),
        "queue_revision": player.get("queue_revision").and_then(Value::as_str).unwrap_or(""),
    })
}

impl LocalAudioEngine {
    /// The device that plays and the state of its player.
    pub(super) async fn active_player(&self) -> Result<(String, Value), String> {
        let mut cluster = self.cluster().await?;
        let device = cluster
            .get("active_device_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or("Önce bir şarkı çalmaya başla.")?
            .to_string();
        Ok((device, cluster["player_state"].take()))
    }

    /// `playing` is the song on screen. Spotify may still know the one before it.
    pub async fn fetch_queue(&self, playing: Option<&str>) -> Result<QueueState, String> {
        let mut player = self.active_player().await?.1;
        for _ in 1..SETTLE_TRIES {
            let known = player.get("track").map_or("", uri);
            if playing.is_none_or(|playing| known.is_empty() || known == playing) {
                break;
            }
            tokio::time::sleep(SETTLE).await;
            player = self.active_player().await?.1;
        }

        let tracks = next_tracks(&player);
        let places = song_places(tracks);
        let shown = &places[..places.len().min(SHOWN)];
        let uris: Vec<&str> = shown.iter().map(|&i| uri(&tracks[i])).collect();
        Ok(described(shown.iter().map(|&i| &tracks[i]), &self.songs_of_queue(&uris).await?))
    }

    /// Spotify shows a guest the player of the device that plays, as if it were one of their own.
    /// Nothing when this very device is all it knows of and does not play the Jam.
    pub(super) async fn shared_queue(&self, plays_here: bool) -> Result<Option<SharedQueue>, String> {
        let (device, player) = self.active_player().await?;
        if !plays_here && device == self.device_id {
            return Ok(None);
        }
        let playing = player.get("track").filter(|track| !uri(track).is_empty());
        let tracks = next_tracks(&player);
        let places = song_places(tracks);
        let shown = &places[..places.len().min(SHOWN_IN_JAM)];
        let uris: Vec<&str> = playing.into_iter().chain(shown.iter().map(|&i| &tracks[i])).map(uri).collect();
        let songs = self.songs_of_queue(&uris).await?;
        let song = |wanted: &str| songs.iter().find(|song| song.uri == wanted).cloned();
        let flag = |name| player.get(name).and_then(Value::as_bool).unwrap_or(false);
        Ok(Some(SharedQueue {
            track: playing.and_then(|track| song(uri(track))),
            track_added_by: playing.and_then(added_by),
            is_playing: flag("is_playing") && !flag("is_paused"),
            next: described(shown.iter().map(|&i| &tracks[i]), &songs),
        }))
    }

    /// Asks only for the songs the last answer did not have, which is mostly a single one.
    async fn songs_of_queue(&self, uris: &[&str]) -> Result<Vec<TrackItem>, String> {
        let mut known = self.queue_songs.lock().await;
        let missing: Vec<SpotifyUri> = uris
            .iter()
            .filter(|uri| !known.contains_key(**uri))
            .filter_map(|uri| SpotifyUri::from_uri(uri).ok())
            .collect();
        if !missing.is_empty() {
            let session = self.open_session().await?;
            for song in resolve_tracks_batch(&session, missing).await? {
                known.insert(song.uri.clone(), song);
            }
        }
        let songs: Vec<TrackItem> = uris.iter().filter_map(|uri| known.get(*uri).cloned()).collect();
        *known = songs.iter().map(|song| (song.uri.clone(), song.clone())).collect::<HashMap<_, _>>();
        Ok(songs)
    }

    /// Returns only once the song really is in the queue.
    pub async fn add_to_play_queue(&self, track_uri: &str) -> Result<(), String> {
        let song = [track_uri.to_string()];
        self.blocked.asked_for(&song);
        let (device, player) = self.active_player().await?;
        let command = json!({
            "endpoint": "add_to_queue",
            "track": queued_song(track_uri, self.host_name().await.as_deref()),
        });
        self.send_player_command(&device, command).await?;
        if self.comes_into_queue(&song, times_queued(&player, &song)).await {
            return Ok(());
        }
        Err("Cihaz şarkıyı sıraya almadı".to_string())
    }

    /// A device says nothing when it does not take a song, and Spotify may hear late of one it took.
    async fn comes_into_queue(&self, uris: &[String], before: usize) -> bool {
        for _ in 0..SETTLE_TRIES {
            tokio::time::sleep(SETTLE).await;
            if self.active_player().await.is_ok_and(|(_, player)| times_queued(&player, uris) > before) {
                return true;
            }
        }
        false
    }

    async fn rewrite_queue(
        &self,
        change: impl FnOnce(Vec<Value>) -> Result<Vec<Value>, String>,
    ) -> Result<(), String> {
        let (device, player) = self.active_player().await?;
        let next = change(next_tracks(&player).to_vec())?;
        self.send_queue(&device, &player, next).await?;
        // The list is read again right after this.
        tokio::time::sleep(SETTLE).await;
        Ok(())
    }

    async fn send_queue(&self, device: &str, player: &Value, next: Vec<Value>) -> Result<(), String> {
        self.send_player_command(device, set_queue(player, next)).await
    }

    /// One request for any number of songs. `first` puts them right after the song that plays.
    pub async fn add_all_to_play_queue(&self, uris: &[String], first: bool) -> Result<(), String> {
        self.blocked.asked_for(uris);
        let host = self.host_name().await;
        let (device, player) = self.active_player().await?;
        let next = with_added(next_tracks(&player).to_vec(), uris, first, host.as_deref());
        self.send_queue(&device, &player, next).await?;
        if self.comes_into_queue(uris, times_queued(&player, uris)).await {
            return Ok(());
        }
        Err("Cihaz şarkıları sıraya almadı".to_string())
    }

    pub async fn move_in_queue(&self, from: usize, to: usize, track_uri: &str) -> Result<(), String> {
        self.rewrite_queue(|tracks| moved(tracks, from, to, track_uri)).await
    }

    pub async fn remove_from_queue(&self, index: usize, track_uri: &str) -> Result<(), String> {
        self.rewrite_queue(|tracks| without(tracks, index, track_uri)).await
    }

    pub(super) async fn take_out_of_queue(
        &self,
        is_unwanted: impl Fn(&TrackItem) -> bool,
    ) -> Result<(), String> {
        let (device, player) = self.active_player().await?;
        let tracks = next_tracks(&player);
        let places = song_places(tracks);
        let uris: Vec<&str> = places.iter().take(SHOWN).map(|&i| uri(&tracks[i])).collect();
        let songs = self.songs_of_queue(&uris).await?;
        let unwanted: Vec<&str> =
            songs.iter().filter(|song| is_unwanted(song)).map(|song| song.uri.as_str()).collect();
        if unwanted.is_empty() {
            return Ok(());
        }
        let rest = tracks.iter().filter(|track| !unwanted.contains(&uri(track))).cloned().collect();
        self.send_queue(&device, &player, rest).await
    }

    /// Plays a song of the queue and goes on from there.
    pub async fn jump_in_queue(&self, index: usize, track_uri: &str) -> Result<(), String> {
        self.blocked.asked_for(&[track_uri.to_string()]);
        let (device, player) = self.active_player().await?;
        let tracks = next_tracks(&player);
        if place_of(tracks, index, track_uri)?.1 > 0 {
            self.send_queue(&device, &player, jumped(tracks.to_vec(), index, track_uri)?).await?;
        }
        self.send_player_command(&device, json!({ "endpoint": "skip_next" })).await?;
        if player.get("is_paused").and_then(Value::as_bool) == Some(true) {
            self.send_player_command(&device, json!({ "endpoint": "resume" })).await?;
        }
        Ok(())
    }

    /// Takes out the songs the user added. The rest of the list goes on.
    pub async fn clear_play_queue(&self) -> Result<(), String> {
        self.rewrite_queue(|tracks| Ok(tracks.into_iter().filter(|t| !is_queued(t)).collect())).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks() -> Vec<Value> {
        ["track:a", "delimiter", "track:b", "track:c", "track:b"]
            .iter()
            .map(|name| json!({ "uri": format!("spotify:{name}") }))
            .collect()
    }

    fn names(tracks: &[Value]) -> String {
        tracks.iter().map(|t| uri(t).rsplit(':').next().unwrap()[..1].to_string()).collect()
    }

    #[test]
    fn removes_the_song_that_was_pointed_at() {
        assert_eq!(names(&without(tracks(), 3, "spotify:track:b").unwrap()), "adbc");
        assert_eq!(names(&without(tracks(), 1, "spotify:track:b").unwrap()), "adcb");
        assert!(without(tracks(), 0, "spotify:track:gone").is_err());
    }

    #[test]
    fn a_song_nobody_describes_takes_its_name_with_it() {
        let song = |uri: &str| TrackItem { uri: uri.into(), ..TrackItem::default() };
        let tracks: Vec<Value> = [("x", "ada"), ("y", "can"), ("z", "eda")]
            .iter()
            .map(|(name, by)| queued_song(&format!("spotify:track:{name}"), Some(by)))
            .chain([json!({ "uri": "spotify:track:x" })])
            .collect();
        let next = described(tracks.iter(), &[song("spotify:track:z"), song("spotify:track:x")]);
        let shown: Vec<_> = next.queue.iter().map(|song| song.uri.as_str()).collect();
        assert_eq!(shown, ["spotify:track:x", "spotify:track:z", "spotify:track:x"]);
        assert_eq!(next.added_by, [Some("ada".to_string()), Some("eda".to_string()), None]);
        assert_eq!(next.queued, 2);
    }

    #[test]
    fn jumps_to_a_song_and_keeps_what_the_user_added() {
        assert_eq!(names(&jumped(tracks(), 2, "spotify:track:c").unwrap()), "cb");
        assert_eq!(names(&jumped(tracks(), 0, "spotify:track:a").unwrap()), "adbcb");
        let mut with_added = tracks();
        with_added[0]["provider"] = "queue".into();
        assert_eq!(names(&jumped(with_added, 2, "spotify:track:c").unwrap()), "cab");
        assert!(jumped(tracks(), 0, "spotify:track:gone").is_err());
    }

    #[test]
    fn adds_songs_before_or_after_those_added_earlier() {
        let mut queue = tracks();
        queue[0]["provider"] = "queue".into();
        let new = ["spotify:track:x".to_string(), "spotify:track:y".to_string()];
        assert_eq!(names(&with_added(queue.clone(), &new, false, None)), "axydbcb");
        let first = with_added(queue, &new, true, Some("ada"));
        assert_eq!((added_by(&first[0]).as_deref(), added_by(&first[2])), (Some("ada"), None));
        assert_eq!(names(&first), "xyadbcb");
        assert!(is_queued(&first[0]) && is_queued(&first[2]) && !is_queued(&first[3]));
    }

    #[test]
    fn moves_a_song_past_its_neighbour() {
        assert_eq!(names(&moved(tracks(), 1, 2, "spotify:track:b").unwrap()), "adcbb");
        assert_eq!(names(&moved(tracks(), 2, 1, "spotify:track:c").unwrap()), "adcbb");
        assert_eq!(names(&moved(tracks(), 1, 0, "spotify:track:b").unwrap()), "badcb");
    }

    #[test]
    fn a_song_moved_between_added_ones_becomes_one_of_them() {
        let queue = || {
            let mut queue = tracks();
            queue.remove(1);
            queue[0]["provider"] = "queue".into();
            queue[1]["provider"] = "queue".into();
            queue
        };
        let between = moved(queue(), 2, 1, "spotify:track:c").unwrap();
        assert_eq!(names(&between), "acbb");
        assert!(is_queued(&between[1]) && between[1]["metadata"]["is_queued"] == "true");
        let behind = moved(queue(), 3, 2, "spotify:track:b").unwrap();
        assert!(!is_queued(&behind[2]));
    }

    #[test]
    fn a_move_still_goes_one_step_when_the_queue_has_moved_on() {
        // Shown at 2 and moved to 3, but one song has been played since.
        let later = tracks()[1..].to_vec();
        assert_eq!(names(&moved(later, 2, 3, "spotify:track:c").unwrap()), "dbbc");
    }
}
