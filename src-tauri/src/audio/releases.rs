//! What is new from the artists and podcasts the user follows. Spotify keeps this list itself.
//! When it does not answer, the newest albums of the followed and most heard artists are used.

use super::pathfinder::Query;
use super::{fetch_album_summaries_batch, normalize_spotify_image_url, LocalAudioEngine};
use crate::spotify::{AlbumSummary, NotificationItem, TrackItem};
use futures_util::StreamExt;
use librespot_core::spotify_id::SpotifyId;
use librespot_core::SpotifyUri;
use librespot_metadata::{Artist as MetaArtist, Metadata};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const WHATS_NEW: Query = Query {
    operation: "queryWhatsNewFeed",
    hashes: &["d889c8c936ab192af8ced595427f5ba2acdf63478fdc0a181c8d477f8322630e"],
};
const MAX_ITEMS: usize = 50;
const MAX_ARTISTS: usize = 40;
const MAX_HEARD_ARTISTS: usize = 15;
/// Without Spotify's list, only releases of this age count as news.
const NEWS_DAYS: i64 = 120;

fn text<'a>(value: &'a Value, path: &str) -> Option<&'a str> {
    value.pointer(path).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Keeps only the part of the date Spotify really knows.
fn known_date(date: &Value) -> Option<String> {
    let day = text(date, "/isoString")?.get(..10)?;
    let length = match text(date, "/precision") {
        Some("YEAR") => 4,
        Some("MONTH") => 7,
        _ => 10,
    };
    Some(day[..length].to_string())
}

fn cover(value: &Value) -> Option<String> {
    let sources = value.pointer("/coverArt/sources")?.as_array()?;
    let widest = sources.iter().max_by_key(|s| s.get("width").and_then(Value::as_u64))?;
    normalize_spotify_image_url(text(widest, "/url")?)
}

fn album_kind(album_type: &str) -> &'static str {
    match album_type.to_ascii_uppercase().as_str() {
        "SINGLE" => "Tekli",
        "EP" => "EP",
        "COMPILATION" => "Derleme",
        _ => "Albüm",
    }
}

fn parse_item(item: &Value) -> Option<NotificationItem> {
    let data = item.pointer("/content/data")?;
    let uri = text(data, "/uri")?;
    let id = uri.rsplit(':').next()?.to_string();
    let title = text(data, "/name")?.to_string();
    let is_new = text(item, "/state/state").is_none_or(|state| state == "NEW");

    if uri.starts_with("spotify:album:") {
        let artists: Vec<&str> = data
            .pointer("/artists/items")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(|a| text(a, "/profile/name")).collect())
            .unwrap_or_default();
        return Some(NotificationItem {
            id,
            title,
            subtitle: artists.join(", "),
            kind: album_kind(text(data, "/albumType").unwrap_or("")).to_string(),
            uri: uri.to_string(),
            image_url: cover(data),
            release_date: data.get("date").and_then(known_date),
            parent_uri: None,
            is_new,
        });
    }
    if uri.starts_with("spotify:episode:") {
        let show = data.pointer("/podcastV2/data").unwrap_or(&Value::Null);
        return Some(NotificationItem {
            id,
            title,
            subtitle: text(show, "/name").unwrap_or("Podcast").to_string(),
            kind: "Podcast bölümü".to_string(),
            uri: uri.to_string(),
            image_url: cover(data).or_else(|| cover(show)),
            release_date: data.get("releaseDate").and_then(known_date),
            parent_uri: text(show, "/uri").map(ToString::to_string),
            is_new,
        });
    }
    None
}

fn parse_feed(answer: &Value) -> Result<Vec<NotificationItem>, String> {
    let items = answer
        .pointer("/data/whatsNewFeedItems/items")
        .and_then(Value::as_array)
        .ok_or("Spotify yenilikler listesini göndermedi")?;
    Ok(newest_first(items.iter().filter_map(parse_item).collect()))
}

fn newest_first(mut items: Vec<NotificationItem>) -> Vec<NotificationItem> {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.uri.clone()));
    // Stable, so the order Spotify gave stays for releases of one day.
    items.sort_by(|a, b| b.release_date.cmp(&a.release_date));
    items.truncate(MAX_ITEMS);
    items
}

/// The artists heard most, from the newest entries of the play history.
fn most_heard(history: impl IntoIterator<Item = TrackItem>) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for track in history {
        if let Some(uri) = track.artist_uris.into_iter().next() {
            *counts.entry(uri).or_default() += 1;
        }
    }
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(MAX_HEARD_ARTISTS).map(|(uri, _)| uri).collect()
}

impl LocalAudioEngine {
    pub async fn fetch_whats_new(&self) -> Result<Vec<NotificationItem>, String> {
        let variables = json!({
            "offset": 0,
            "limit": MAX_ITEMS,
            "onlyUnPlayedItems": false,
            "includedContentTypes": [],
            "includeEpisodeContentRatingsV2": false,
        });
        let answer = self.pathfinder(&WHATS_NEW, variables).await;
        match answer.and_then(|answer| parse_feed(&answer)) {
            Ok(items) if !items.is_empty() => return Ok(items),
            Ok(_) => {}
            Err(e) => log::warn!("what's new: {e}"),
        }
        self.newest_of_known_artists().await
    }

    async fn newest_of_known_artists(&self) -> Result<Vec<NotificationItem>, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let heard = self.cache.as_ref().map_or_else(Vec::new, |cache| {
            most_heard(
                cache
                    .get_play_history(300)
                    .into_iter()
                    .filter_map(|(json, _)| serde_json::from_str(&json).ok()),
            )
        });
        let followed = match self.fetch_spclient_user_profile().await {
            Ok(profile) => profile.following.into_iter().filter(|p| p.is_artist).map(|p| p.uri).collect(),
            // The heard artists are enough for a list. Without them there is nothing to show.
            Err(e) if heard.is_empty() => return Err(e),
            Err(_) => Vec::new(),
        };

        let mut seen = HashSet::new();
        let artists: Vec<SpotifyUri> = heard
            .into_iter()
            .chain(followed)
            .filter(|uri| seen.insert(uri.clone()))
            .filter_map(|uri| SpotifyId::from_base62(uri.rsplit(':').next()?).ok())
            .map(|id| SpotifyUri::Artist { id })
            .take(MAX_ARTISTS)
            .collect();
        let asked = artists.len();
        let found: Vec<(Vec<SpotifyUri>, Vec<SpotifyUri>)> = futures_util::stream::iter(artists)
            .map(|uri| {
                let session = session.clone();
                async move {
                    let artist = MetaArtist::get(&session, &uri).await.ok()?;
                    let albums = artist.albums.iter().filter_map(|g| g.first()).take(3);
                    let singles = artist.singles.iter().filter_map(|g| g.first()).take(4);
                    Some((albums.cloned().collect(), singles.cloned().collect()))
                }
            })
            .buffer_unordered(6)
            .filter_map(|found| async move { found })
            .collect()
            .await;
        if asked > 0 && found.is_empty() {
            return Err("Sanatçıların yeni çıkanları alınamadı".to_string());
        }

        let (albums, singles): (Vec<_>, Vec<_>) = found.into_iter().unzip();
        let (albums, singles) = tokio::join!(
            fetch_album_summaries_batch(&session, albums.into_iter().flatten().collect()),
            fetch_album_summaries_batch(&session, singles.into_iter().flatten().collect()),
        );
        let oldest = (chrono::Utc::now() - chrono::Duration::days(NEWS_DAYS)).format("%Y-%m-%d").to_string();
        let item = |album: AlbumSummary, kind: &str| NotificationItem {
            id: album.id,
            title: album.name,
            subtitle: album.artists.join(", "),
            kind: kind.to_string(),
            uri: album.uri,
            image_url: album.image_url,
            release_date: Some(album.release_date),
            parent_uri: None,
            is_new: true,
        };
        let items = albums
            .into_iter()
            .map(|a| item(a, "Albüm"))
            .chain(singles.into_iter().map(|a| item(a, "Tekli")))
            .filter(|i| i.release_date.as_deref().is_some_and(|date| date >= oldest.as_str()))
            .collect();
        Ok(newest_first(items))
    }

    pub async fn fetch_new_releases(&self) -> Result<Vec<AlbumSummary>, String> {
        let items = self.fetch_whats_new().await?;
        Ok(items
            .into_iter()
            .filter(|item| item.uri.starts_with("spotify:album:"))
            .take(20)
            .map(|item| AlbumSummary {
                id: item.id,
                uri: item.uri,
                name: item.title,
                artists: vec![item.subtitle],
                release_date: item.release_date.unwrap_or_default(),
                image_url: item.image_url,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(id: &str, date: &str, precision: &str) -> Value {
        json!({
            "content": { "data": {
                "uri": format!("spotify:album:{id}"), "name": id, "albumType": "SINGLE",
                "date": { "isoString": date, "precision": precision },
                "artists": { "items": [{ "profile": { "name": "Bir" } }, { "profile": { "name": "İki" } }] },
                "coverArt": { "sources": [
                    { "url": "https://i.scdn.co/image/small", "width": 64 },
                    { "url": "https://i.scdn.co/image/big", "width": 640 }
                ]}
            }},
            "state": { "state": "SEEN" }
        })
    }

    #[test]
    fn reads_albums_and_episodes_newest_first() {
        let episode = json!({
            "content": { "data": {
                "uri": "spotify:episode:e", "name": "Bölüm",
                "releaseDate": { "isoString": "2026-05-03T00:00:00Z" },
                "podcastV2": { "data": { "uri": "spotify:show:s", "name": "Program" } }
            }}
        });
        let feed = json!({ "data": { "whatsNewFeedItems": { "items": [
            album("old", "2026-04-01T00:00:00Z", "DAY"), episode, album("old", "2026-04-01T00:00:00Z", "DAY"),
            { "content": { "data": { "uri": "spotify:unknown:x", "name": "?" } } }
        ]}}});
        let items = parse_feed(&feed).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].parent_uri.as_deref(), Some("spotify:show:s"));
        assert!(items[0].is_new);
        assert_eq!(items[1].subtitle, "Bir, İki");
        assert_eq!(items[1].kind, "Tekli");
        assert_eq!(items[1].release_date.as_deref(), Some("2026-04-01"));
        assert_eq!(items[1].image_url.as_deref(), Some("https://i.scdn.co/image/big"));
        assert!(!items[1].is_new);
    }

    #[test]
    fn a_date_shows_only_what_is_known() {
        let item = parse_item(&album("a", "2026-01-01T00:00:00Z", "YEAR")).unwrap();
        assert_eq!(item.release_date.as_deref(), Some("2026"));
    }

    #[test]
    fn a_missing_list_is_a_failure_and_an_empty_one_is_not() {
        assert!(parse_feed(&json!({ "data": {} })).is_err());
        assert!(parse_feed(&json!({ "data": { "whatsNewFeedItems": { "items": [] } } })).unwrap().is_empty());
    }
}
