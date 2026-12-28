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
/// Spotify hears of a new song or a changed queue a moment later.
const SETTLE: Duration = Duration::from_millis(450);
const SETTLE_TRIES: usize = 5;

fn next_tracks(player: &Value) -> &[Value] {
    player.get("next_tracks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn uri(track: &Value) -> &str {
    track.get("uri").and_then(Value::as_str).unwrap_or("")
}

fn is_queued(track: &Value) -> bool {
    track.get("provider").and_then(Value::as_str) == Some("queue")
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
fn with_added(mut tracks: Vec<Value>, uris: &[String], first: bool) -> Vec<Value> {
    let at = if first { 0 } else { tracks.iter().take_while(|t| is_queued(t)).count() };
    let songs = uris.iter().map(|uri| {
        json!({ "uri": uri, "metadata": { "is_queued": "true" }, "provider": "queue" })
    });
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

impl LocalAudioEngine {
    /// The device that plays and the state of its player.
    async fn active_player(&self) -> Result<(String, Value), String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let token = session.login5().auth_token().await.map_err(|e| e.to_string())?;
        let response = self
            .http
            .get("https://spclient.wg.spotify.com/connect-state/v1/cluster")
            .bearer_auth(&token.access_token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("connect-state cluster {}", response.status()));
        }
        let mut cluster: Value = response.json().await.map_err(|e| e.to_string())?;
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
        Ok(QueueState {
            queue: self.songs_of_queue(&uris).await?,
            queued: shown.iter().take_while(|&&i| is_queued(&tracks[i])).count(),
        })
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
            let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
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
        let (device, player) = self.active_player().await?;
        let count = |player: &Value| {
            next_tracks(player).iter().filter(|t| is_queued(t) && uri(t) == track_uri).count()
        };
        let before = count(&player);
        let command = json!({
            "endpoint": "add_to_queue",
            "track": { "uri": track_uri, "metadata": { "is_queued": "true" }, "provider": "queue" },
        });
        self.send_player_command(&device, command).await?;
        for _ in 0..SETTLE_TRIES {
            tokio::time::sleep(SETTLE).await;
            if count(&self.active_player().await?.1) > before {
                return Ok(());
            }
        }
        Err("Cihaz şarkıyı sıraya almadı".to_string())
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
        let command = json!({
            "endpoint": "set_queue",
            "next_tracks": next,
            "prev_tracks": player.get("prev_tracks").cloned().unwrap_or_else(|| json!([])),
            "queue_revision": player.get("queue_revision").and_then(Value::as_str).unwrap_or(""),
        });
        self.send_player_command(device, command).await
    }

    /// One request for any number of songs. `first` puts them right after the song that plays.
    pub async fn add_all_to_play_queue(&self, uris: &[String], first: bool) -> Result<(), String> {
        self.rewrite_queue(|tracks| Ok(with_added(tracks, uris, first))).await?;
        // A device that does not know this way says nothing about it.
        let next = self.active_player().await?.1;
        if next_tracks(&next).iter().any(|t| is_queued(t) && uris.iter().any(|u| u == uri(t))) {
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

    /// Plays a song of the queue and goes on from there.
    pub async fn jump_in_queue(&self, index: usize, track_uri: &str) -> Result<(), String> {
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
        assert_eq!(names(&with_added(queue.clone(), &new, false)), "axydbcb");
        let first = with_added(queue, &new, true);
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
