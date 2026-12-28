//! Everything a playlist holds, also what Spox does not show because Spotify no longer has it.

use super::playlist_edit::hex;
use super::{fetch_meta_tracks_batch, meta_track_to_item, LocalAudioEngine};
use librespot_core::{date::Date, SpotifyUri};
use librespot_metadata::Track as MetaTrack;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListedSong {
    pub uri: String,
    pub name: String,
    pub artists: Vec<String>,
    pub album: String,
    pub duration_ms: u64,
    pub added_at: Option<i64>,
    /// Names the recording, whichever album it is on.
    #[serde(skip)]
    pub isrc: Option<String>,
    /// `false` only when it surely cannot be played.
    #[serde(skip)]
    pub playable: bool,
}

pub struct ListedPlaylist {
    /// Changes with every change of the list.
    pub revision: String,
    pub songs: Vec<ListedSong>,
}

/// The same rules librespot has for a song it is about to play.
fn is_playable(track: &MetaTrack, country: &str) -> bool {
    if !track.alternatives.is_empty() {
        return true;
    }
    let out = track.availability.is_empty()
        || track.availability.iter().any(|from| Date::now_utc() >= from.start);
    let allowed = track
        .restrictions
        .iter()
        .filter(|r| r.catalogue_strs.iter().any(|catalogue| catalogue == "premium"))
        .find_map(|r| match (&r.countries_allowed, &r.countries_forbidden) {
            (Some(only), _) => Some(only.iter().any(|c| c == country)),
            (None, Some(not)) => Some(!not.iter().any(|c| c == country)),
            _ => None,
        })
        .unwrap_or(true);
    !track.files.is_empty() && out && allowed
}

impl LocalAudioEngine {
    pub async fn tracks_of(&self, uris: &[String]) -> Result<Vec<crate::spotify::TrackItem>, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let uris = uris.iter().filter_map(|uri| SpotifyUri::from_uri(uri).ok()).collect();
        Ok(fetch_meta_tracks_batch(&session, uris).await?.into_iter().map(meta_track_to_item).collect())
    }

    /// Without reading its songs.
    pub async fn playlist_revision(&self, playlist_id: &str) -> Result<String, String> {
        self.playlist_head(playlist_id).await.map(|head| hex(&head))
    }

    pub async fn listed_songs(&self, playlist_id: &str) -> Result<ListedPlaylist, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let contents = self.playlist_contents(playlist_id).await?;
        let mut songs: Vec<ListedSong> = contents
            .uris
            .iter()
            .zip(&contents.added_at)
            .map(|(uri, &added_at)| ListedSong {
                uri: uri.clone(),
                added_at: Some(added_at).filter(|&at| at > 0),
                playable: true,
                ..ListedSong::default()
            })
            .collect();

        let uris: Vec<SpotifyUri> = contents
            .uris
            .iter()
            .filter_map(|uri| SpotifyUri::from_uri(uri).ok())
            .filter(|uri| matches!(uri, SpotifyUri::Track { .. }))
            .collect();
        let asked = uris.len();
        let country = session.country();
        let mut known = std::collections::HashMap::new();
        for track in fetch_meta_tracks_batch(&session, uris).await? {
            let isrc = track.external_ids.iter().find(|id| id.external_type.eq_ignore_ascii_case("isrc"));
            let isrc = isrc.map(|id| id.id.to_ascii_uppercase());
            let playable = country.is_empty() || is_playable(&track, &country);
            let item = meta_track_to_item(track);
            known.insert(item.uri.clone(), (item, isrc, playable));
        }
        // With many of them missing the connection failed, not the songs.
        let trust_missing = known.len() * 2 > asked.min(10);
        for song in &mut songs {
            match known.get(&song.uri) {
                Some((item, isrc, playable)) => {
                    song.name = item.name.clone();
                    song.artists = item.artists.clone();
                    song.album = item.album_name.clone();
                    song.duration_ms = item.duration_ms;
                    song.isrc = isrc.clone();
                    song.playable = *playable;
                }
                None if song.uri.starts_with("spotify:track:") => song.playable = !trust_missing,
                None => {}
            }
        }
        Ok(ListedPlaylist { revision: contents.revision_text(), songs })
    }
}
