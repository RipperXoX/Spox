//! What the followed people listen to. Spotify answers with addresses only, so the names, pictures
//! and songs behind them are looked up here.

use super::{
    encode_path_segment, fetch_episodes_batch, LocalAudioEngine, normalize_spotify_image_url,
    resolve_tracks_batch,
};
use super::ask::access_token;
use super::links::playlist_address;
use crate::spotify::{FriendActivityItem, TrackItem};
use futures_util::future::join_all;
use librespot_core::{Session, SpotifyUri};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// Spotify sends a message with this address when a watched person plays something else.
pub(super) const PUSH_ADDRESS: &str = "hm://listening-activity/";
const URL: &str = "https://spclient.wg.spotify.com/listening-activity/v1";
const MAX_FRIENDS: usize = 100;
/// People change their picture, playlists their name.
const NAME_TTL: i64 = 24 * 60 * 60;

/// The people Spotify reports changes of, on the connection they were asked for.
#[derive(Default)]
pub(super) struct WatchedFriends {
    connection: String,
    usernames: HashSet<String>,
}

#[derive(Debug, PartialEq)]
struct Listening {
    username: String,
    song: String,
    context: Option<String>,
    is_playing: bool,
    timestamp_ms: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Person {
    pub(super) name: String,
    pub(super) image_url: Option<String>,
}

fn parse_feed(root: &Value) -> Vec<Listening> {
    let entities = root.get("entities").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    entities
        .iter()
        .filter_map(|entity| {
            let person = entity.get("userEntity").or_else(|| entity.get("followEntity"))?;
            let activity = person.get("activity")?;
            let text = |value: &Value, key: &str| {
                value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
            };
            Some(Listening {
                username: text(person, "uri")?.strip_prefix("spotify:user:")?.to_string(),
                song: text(activity, "entityUri")?,
                context: text(activity, "contextUri").map(|uri| playlist_address(&uri)),
                is_playing: activity.get("isPlaying").and_then(Value::as_bool).unwrap_or(false),
                timestamp_ms: text(activity, "timestamp")
                    .and_then(|time| chrono::DateTime::parse_from_rfc3339(&time).ok())
                    .map_or(0, |time| time.timestamp_millis()),
            })
        })
        .collect()
}

/// Where the song is played from, as far as the song itself tells. The album is meant when
/// Spotify does not say.
fn context_of(song: &TrackItem, context: Option<&str>) -> (Option<String>, Option<String>) {
    if let Some(uri) = context {
        if uri.ends_with(":collection") {
            return (Some(crate::i18n::tr("Beğenilen Şarkılar").to_string()), Some(uri.to_string()));
        }
        if let Some(i) = song.artist_uris.iter().position(|artist| artist == uri) {
            return (song.artists.get(i).cloned(), Some(uri.to_string()));
        }
        // One whose name could not be read, for example because it is private.
        if uri.starts_with("spotify:playlist:") {
            return (Some(crate::i18n::tr("Bir çalma listesi").to_string()), Some(uri.to_string()));
        }
    }
    (Some(song.album_name.clone()).filter(|name| !name.is_empty()), song.album_uri.clone())
}

impl LocalAudioEngine {
    pub async fn fetch_friend_activity(&self) -> Result<Vec<FriendActivityItem>, String> {
        let session = self.open_session().await?;
        let answer: Value = self
            .listening_activity(&session, "feed", json!({ "unused": true, "resultLimit": MAX_FRIENDS }))
            .await
            .inspect_err(|e| log::warn!("friend activity: {e}"))?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        let feed = parse_feed(&answer);

        let usernames: HashSet<String> = feed.iter().map(|f| f.username.clone()).collect();
        let playlists: HashSet<String> = feed
            .iter()
            .filter_map(|f| f.context.as_deref()?.strip_prefix("spotify:playlist:"))
            .map(str::to_string)
            .collect();
        let (songs, people, playlists, ()) = tokio::join!(
            songs_of(&session, &feed),
            join_all(usernames.iter().map(|name| self.person(&session, name))),
            join_all(playlists.iter().map(|id| self.playlist_name(&session, id))),
            self.watch_friends(&session, &usernames),
        );
        let songs = songs?;
        let people: HashMap<&String, Person> =
            usernames.iter().zip(people).filter_map(|(name, person)| Some((name, person?))).collect();
        let playlists: HashMap<String, String> = playlists.into_iter().flatten().collect();

        let mut items: Vec<FriendActivityItem> = feed
            .iter()
            .filter_map(|listening| {
                let song = songs.get(&listening.song)?.clone();
                let person = people.get(&listening.username).cloned();
                let playlist = listening.context.as_ref().and_then(|uri| playlists.get(uri));
                let (context_name, context_uri) = match playlist {
                    Some(name) => (Some(name.clone()), listening.context.clone()),
                    None => context_of(&song, listening.context.as_deref()),
                };
                Some(FriendActivityItem {
                    timestamp_ms: listening.timestamp_ms,
                    is_playing: listening.is_playing,
                    user_name: person
                        .as_ref()
                        .map_or_else(|| listening.username.clone(), |p| p.name.clone()),
                    user_uri: format!("spotify:user:{}", listening.username),
                    user_image_url: person.and_then(|p| p.image_url),
                    track_name: song.name,
                    track_uri: song.uri,
                    track_image_url: song.album_image_url,
                    artist_name: song.artists.join(", "),
                    artist_uri: song.artist_uris.first().cloned(),
                    album_name: song.album_name,
                    album_uri: song.album_uri,
                    context_name,
                    context_uri,
                })
            })
            .collect();
        items.sort_by_key(|item| std::cmp::Reverse((item.is_playing, item.timestamp_ms)));
        Ok(items)
    }

    /// The servers librespot picks do not know this service, so it is asked for by its own address.
    async fn listening_activity(
        &self,
        session: &Session,
        action: &str,
        body: Value,
    ) -> Result<reqwest::Response, String> {
        let token = access_token(session).await?;
        self.http
            .post(format!("{URL}/{action}"))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.to_string())
    }

    /// Asks Spotify to tell this connection when one of these people plays something else.
    async fn watch_friends(&self, session: &Session, usernames: &HashSet<String>) {
        let connection = session.connection_id();
        if connection.is_empty() {
            return;
        }
        let mut watched = self.watched_friends.lock().await;
        if watched.connection != connection {
            *watched = WatchedFriends { connection: connection.clone(), ..Default::default() };
        }
        let new: Vec<&String> = usernames.difference(&watched.usernames).collect();
        if new.is_empty() {
            return;
        }
        let subscriptions: Vec<Value> = new
            .iter()
            .map(|name| json!({ "username": name, "pusher": { "connectionId": connection } }))
            .collect();
        let body = json!({ "subscriptions": subscriptions });
        match self.listening_activity(session, "subscribe", body).await {
            Ok(_) => watched.usernames.extend(usernames.iter().cloned()),
            Err(e) => log::warn!("friend activity changes: {e}"),
        }
    }

    pub(super) async fn person(&self, session: &Session, username: &str) -> Option<Person> {
        let key = format!("person_v1:{username}");
        if let Some(Ok(Some(person))) = self.cache.as_ref().map(|c| c.get_cached_json::<Person>(&key)) {
            return Some(person);
        }
        let endpoint = format!(
            "/user-profile-view/v3/profile/{}?playlist_limit=0&artist_limit=0&episode_limit=0",
            encode_path_segment(username)
        );
        let bytes =
            session.spclient().request_as_json(&http::Method::GET, &endpoint, None, None).await.ok()?;
        let profile: Value = serde_json::from_slice(&bytes).ok()?;
        let person = Person {
            name: profile.get("name")?.as_str()?.to_string(),
            image_url: profile
                .get("image_url")
                .and_then(Value::as_str)
                .and_then(normalize_spotify_image_url),
        };
        if let Some(cache) = &self.cache {
            let _ = cache.set_cached_json(&key, &person, NAME_TTL);
        }
        Some(person)
    }

    /// The address and the name of a playlist.
    async fn playlist_name(&self, session: &Session, id: &str) -> Option<(String, String)> {
        let uri = format!("spotify:playlist:{id}");
        let key = format!("playlist_name:{id}");
        if let Some(Ok(Some(name))) = self.cache.as_ref().map(|c| c.get_cached_json::<String>(&key)) {
            return Some((uri, name));
        }
        let endpoint = format!("/playlist/v2/playlist/{}?from=0&length=0", encode_path_segment(id));
        let bytes = session.spclient().request(&http::Method::GET, &endpoint, None, None).await.ok()?;
        let playlist = SelectedListContent::parse_from_bytes(&bytes).ok()?;
        let name = playlist.attributes.name().to_string();
        if name.is_empty() {
            return None;
        }
        if let Some(cache) = &self.cache {
            let _ = cache.set_cached_json(&key, &name, NAME_TTL);
        }
        Some((uri, name))
    }
}

async fn songs_of(session: &Session, feed: &[Listening]) -> Result<HashMap<String, TrackItem>, String> {
    let uris: HashSet<&str> = feed.iter().map(|f| f.song.as_str()).collect();
    let (episodes, tracks): (Vec<SpotifyUri>, Vec<SpotifyUri>) = uris
        .into_iter()
        .filter_map(|uri| SpotifyUri::from_uri(uri).ok())
        .partition(|uri| matches!(uri, SpotifyUri::Episode { .. }));
    let (tracks, episodes) =
        tokio::join!(resolve_tracks_batch(session, tracks), fetch_episodes_batch(session, episodes));
    let episodes = episodes.into_iter().map(TrackItem::from);
    Ok(tracks?.into_iter().chain(episodes).map(|song| (song.uri.clone(), song)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_followed_people_and_leaves_out_the_silent_ones() {
        let feed = parse_feed(&json!({ "entities": [
            { "userEntity": { "uri": "spotify:user:a", "activity": {
                "entityUri": "spotify:track:1", "isPlaying": true,
                "timestamp": "2026-12-26T02:00:00.500Z", "contextUri": "spotify:user:a:playlist:p"
            } } },
            { "followEntity": { "uri": "spotify:user:b", "activity": { "entityUri": "spotify:track:2" } } },
            { "followEntity": { "uri": "spotify:user:c" } },
            { "followEntity": { "uri": "spotify:artist:d", "activity": { "entityUri": "spotify:track:3" } } },
        ] }));
        assert_eq!(feed.len(), 2);
        assert_eq!(feed[0].username, "a");
        assert!(feed[0].is_playing);
        assert_eq!(feed[0].timestamp_ms % 1000, 500);
        assert_eq!(feed[0].context.as_deref(), Some("spotify:playlist:p"));
        assert_eq!((feed[1].is_playing, feed[1].timestamp_ms, &feed[1].context), (false, 0, &None));
    }

    #[test]
    fn a_song_tells_its_context() {
        let song = TrackItem {
            id: "1".into(),
            uri: "spotify:track:1".into(),
            name: "Song".into(),
            artists: vec!["A".into(), "B".into()],
            artist_uris: vec!["spotify:artist:a".into(), "spotify:artist:b".into()],
            album_name: "Album".into(),
            album_uri: Some("spotify:album:x".into()),
            album_image_url: None,
            duration_ms: 1,
            explicit: false,
            added_by: None,
            added_by_id: None,
            added_at: None,
        };
        let name = |context| context_of(&song, context).0.unwrap();
        assert_eq!(name(None), "Album");
        assert_eq!(name(Some("spotify:artist:b")), "B");
        assert_eq!(name(Some("spotify:user:me:collection")), "Beğenilen Şarkılar");
        assert_eq!(name(Some("spotify:playlist:private")), "Bir çalma listesi");
        assert_eq!(name(Some("spotify:album:other")), "Album");
    }
}
