//! What Spox does with whole playlists: copies of them, cleaning up, and lists that fill themselves.

pub mod backup;
pub mod cleanup;
pub mod smart;

/// The songs of a list that has just been made. Spotify takes them in parts.
const SONGS_AT_ONCE: usize = 400;

use crate::audio::LocalAudioEngine;

/// Returns how many got in before one of the parts failed, with the reason.
pub async fn fill(audio: &LocalAudioEngine, id: &str, uris: &[String]) -> Result<(), (usize, String)> {
    let mut done = 0;
    for part in uris.chunks(SONGS_AT_ONCE) {
        audio.add_playlist_tracks(id, part.to_vec(), true).await.map_err(|e| (done, e))?;
        done += part.len();
    }
    Ok(())
}
