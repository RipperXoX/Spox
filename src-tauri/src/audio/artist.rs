//! What the page of an artist shows besides the music: the playlists around the artist and the songs
//! of the artist the user likes.

use super::mixes::parse_playlist;
use super::pathfinder::Query;
use super::{resolve_tracks_batch, LocalAudioEngine};
use crate::spotify::{PlaylistSummary, TrackItem};
use librespot_core::SpotifyUri;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const ARTIST_PAGE: Query = Query {
    operation: "queryArtistOverview",
    hashes: &["eafb1620d783ece118e72fbfede2b0064483e029d3c1aafafa1c2de0e25a89e7"],
};
/// Who sings a song does not change. Kept, because asking for thousands of songs takes a while.
const SINGERS_KEY: &str = "song_artists_v1";
const SINGERS_TTL: i64 = 90 * 24 * 60 * 60;

/// "This Is …" and the other lists Spotify puts the artist in, then those the artist made.
fn parse_playlists(root: &Value) -> Vec<PlaylistSummary> {
    let lists = [
        "/data/artistUnion/relatedContent/featuringV2/items",
        "/data/artistUnion/profile/playlistsV2/items",
    ];
    let mut seen = HashSet::new();
    lists
        .iter()
        .filter_map(|path| root.pointer(path)?.as_array())
        .flatten()
        .filter_map(|item| parse_playlist(item.get("data")?))
        .filter(|playlist| seen.insert(playlist.id.clone()))
        .collect()
}

impl LocalAudioEngine {
    pub async fn fetch_artist_playlists(&self, artist_id: &str) -> Result<Vec<PlaylistSummary>, String> {
        let answer = self
            .pathfinder(
                &ARTIST_PAGE,
                json!({
                    "uri": format!("spotify:artist:{artist_id}"),
                    "locale": "",
                    "includeMusicVideoPreviews": false,
                    "preReleaseV2": false,
                }),
            )
            .await
            .inspect_err(|e| log::warn!("artist playlists: {e}"))?;
        Ok(parse_playlists(&answer))
    }

    /// The liked songs the artist sings in, last liked first.
    pub async fn fetch_liked_of_artist(&self, artist_id: &str) -> Result<Vec<TrackItem>, String> {
        let liked = self.load_all_liked_uris(false).await?;
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;

        // One page after the other, or two pages would ask for the same songs.
        let _asking = self.singers.lock().await;
        let mut singers: HashMap<String, Vec<String>> = self
            .cache
            .as_ref()
            .and_then(|cache| cache.get_cached_json(SINGERS_KEY).ok().flatten())
            .unwrap_or_default();
        let missing: Vec<SpotifyUri> = liked
            .iter()
            .filter(|uri| !singers.contains_key(*uri))
            .filter_map(|uri| SpotifyUri::from_uri(uri).ok())
            .collect();
        if !missing.is_empty() {
            for song in resolve_tracks_batch(&session, missing).await? {
                singers.insert(song.uri, song.artist_uris);
            }
            let liked: HashSet<&String> = liked.iter().collect();
            singers.retain(|uri, _| liked.contains(uri));
            if let Some(cache) = &self.cache {
                let _ = cache.set_cached_json(SINGERS_KEY, &singers, SINGERS_TTL);
            }
        }

        let artist = format!("spotify:artist:{artist_id}");
        let songs = liked
            .iter()
            .filter(|uri| singers.get(*uri).is_some_and(|by| by.contains(&artist)))
            .filter_map(|uri| SpotifyUri::from_uri(uri).ok())
            .collect();
        resolve_tracks_batch(&session, songs).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(id: &str, name: &str) -> Value {
        json!({ "data": {
            "uri": format!("spotify:playlist:{id}"),
            "name": name,
            "ownerV2": { "data": { "name": "Spotify" } }
        } })
    }

    #[test]
    fn joins_the_playlists_around_an_artist() {
        let answer = json!({ "data": { "artistUnion": {
            "relatedContent": { "featuringV2": { "items": [
                playlist("a", "This Is Sıla"),
                { "data": { "__typename": "NotFound" } },
                playlist("b", "Türkçe Pop"),
            ] } },
            "profile": { "playlistsV2": { "items": [playlist("c", "Sıla'nın Seçtikleri"), playlist("a", "This Is Sıla")] } }
        } } });
        let names: Vec<String> = parse_playlists(&answer).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["This Is Sıla", "Türkçe Pop", "Sıla'nın Seçtikleri"]);
        assert!(parse_playlists(&json!({ "data": { "artistUnion": null } })).is_empty());
    }
}
