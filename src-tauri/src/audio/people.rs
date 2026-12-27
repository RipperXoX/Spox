//! Finds people on Spotify. The public Web API has no search for them.

use super::pathfinder::Query;
use super::{encode_path_segment, normalize_spotify_image_url, LocalAudioEngine, USER_NAME_TTL};
use crate::spotify::ProfilePerson;
use librespot_core::Session;
use serde_json::{json, Value};
use std::collections::HashSet;

const PAGE: usize = 50;
const MAX_PEOPLE: usize = 2 * PAGE;
const SEARCH_USERS: Query = Query {
    operation: "searchUsers",
    hashes: &[
        "8f358dd82e62f61dd4ceaa9f8cd0889e644c9b707f1b724fbfb356a757cb7e5a",
        "d3f7547835dc86a4fdf3997e0f79314e7580eaf4aaf2f4cb1e71e189c5dfcb1f",
    ],
};

/// Lower case without Turkish and common Western accents, so "Eroglu" finds "Eroğlu".
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' | 'î' | 'í' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ü' | 'û' | 'ú' => 'u',
            'ö' | 'ô' | 'ó' => 'o',
            'ç' => 'c',
            'â' | 'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ê' => 'e',
            other => other,
        })
        .collect()
}

pub fn person_matches(person: &ProfilePerson, query: &str) -> bool {
    let name = fold(&format!("{} {}", person.name, person.uri.rsplit(':').next().unwrap_or("")));
    fold(query).split_whitespace().all(|word| name.contains(word))
}

/// Whether this is the person's whole name or account id, not a part of it.
pub fn is_named(person: &ProfilePerson, query: &str) -> bool {
    let query = fold(query.trim());
    fold(person.name.trim()) == query || person.uri.rsplit(':').next().map(fold) == Some(query)
}

/// Joins lists of people, best source first, without artists and repeats.
pub fn merge_people(lists: impl IntoIterator<Item = Vec<ProfilePerson>>) -> Vec<ProfilePerson> {
    let mut seen = HashSet::new();
    lists
        .into_iter()
        .flatten()
        .filter(|person| !person.is_artist && seen.insert(person.uri.clone()))
        .take(MAX_PEOPLE)
        .collect()
}

fn text<'a>(value: &'a Value, paths: &[&str]) -> Option<&'a str> {
    paths
        .iter()
        .find_map(|path| value.pointer(path).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn parse_person(item: &Value) -> Option<ProfilePerson> {
    // The person is wrapped once in the list of users and twice among the top results.
    let person = ["/item/data", "/data"]
        .iter()
        .find_map(|path| item.pointer(path))
        .unwrap_or(item);
    let uri = text(person, &["/uri"])?;
    let id = uri.strip_prefix("spotify:user:").filter(|id| !id.contains(':'))?;
    Some(ProfilePerson {
        uri: uri.to_string(),
        name: text(person, &["/displayName", "/display_name", "/name", "/username"])
            .unwrap_or(id)
            .to_string(),
        image_url: text(
            person,
            &["/avatar/sources/0/url", "/visuals/avatarImage/sources/0/url", "/image", "/image_url"],
        )
        .and_then(normalize_spotify_image_url),
        is_artist: false,
    })
}

/// The people in a search answer, best match first.
fn parse_people(root: &Value) -> Vec<ProfilePerson> {
    let lists = [
        "/data/searchV2/usersV2/items",
        "/data/searchV2/users/items",
        "/data/searchV2/topResultsV2/itemsV2",
    ];
    merge_people(lists.iter().map(|path| {
        root.pointer(path)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(parse_person).collect())
            .unwrap_or_default()
    }))
}

impl LocalAudioEngine {
    /// The first two pages of Spotify's own people search, best match first.
    pub async fn search_people(&self, query: &str) -> Result<Vec<ProfilePerson>, String> {
        let page = |offset: usize| {
            self.pathfinder(
                &SEARCH_USERS,
                json!({
                    "searchTerm": query,
                    "offset": offset,
                    "limit": PAGE,
                    "numberOfTopResults": 20,
                    "includeAudiobooks": false,
                    "includeAuthors": false,
                    "includePreReleases": false,
                }),
            )
        };
        let (first, second) = tokio::join!(page(0), page(PAGE));
        let first = first.inspect_err(|e| log::warn!("people search: {e}"))?;
        let second = second.map(|answer| parse_people(&answer)).unwrap_or_default();
        Ok(merge_people([parse_people(&first), second]))
    }

    /// The name a user shows instead of the account id. Known names are kept, so they are there
    /// offline and cost no request.
    pub(super) async fn display_name(&self, session: &Session, username: &str) -> Option<String> {
        let key = format!("user_name:{username}");
        if let Some(Ok(Some(name))) = self.cache.as_ref().map(|c| c.get_cached_json::<String>(&key)) {
            return Some(name);
        }
        let endpoint = format!(
            "/user-profile-view/v3/profile/{}?playlist_limit=0&artist_limit=0&episode_limit=0",
            encode_path_segment(username)
        );
        let bytes = session
            .spclient()
            .request_as_json(&http::Method::GET, &endpoint, None, None)
            .await
            .ok()?;
        let json: Value = serde_json::from_slice(&bytes).ok()?;
        let name = text(&json, &["/name"])?.to_string();
        if let Some(cache) = &self.cache {
            let _ = cache.set_cached_json(&key, &name, USER_NAME_TTL);
        }
        Some(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, name: &str, is_artist: bool) -> ProfilePerson {
        ProfilePerson {
            uri: format!("spotify:user:{id}"),
            name: name.to_string(),
            image_url: None,
            is_artist,
        }
    }

    #[test]
    fn matches_without_accents_and_by_account_id() {
        let someone = person("ripper42", "İpek Şahin", false);
        for query in ["ipek", "IPEK", "sahin", "şahin ipek", "ripper"] {
            assert!(person_matches(&someone, query), "{query}");
        }
        assert!(!person_matches(&someone, "ipek demir"));
    }

    #[test]
    fn a_whole_name_is_not_a_part_of_one() {
        assert!(is_named(&person("31xk", "mükerremece", false), "Mukerremece"));
        assert!(is_named(&person("ripper42", "İpek Şahin", false), "ripper42"));
        assert!(!is_named(&person("31xk", "mükerremece 2", false), "mükerremece"));
    }

    #[test]
    fn merging_drops_repeats_and_artists() {
        let merged = merge_people([
            vec![person("a", "A", false), person("b", "B", true)],
            vec![person("a", "A2", false), person("c", "C", false)],
        ]);
        let names: Vec<&str> = merged.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["A", "C"]);
    }

    #[test]
    fn reads_an_answer() {
        let people = parse_people(&json!({ "data": { "searchV2": {
            "usersV2": { "items": [{ "data": {
                "uri": "spotify:user:one", "displayName": "Bir",
                "avatar": { "sources": [{ "url": "https://i.scdn.co/image/x" }] }
            }}]},
            "topResultsV2": { "itemsV2": [
                { "item": { "data": { "uri": "spotify:user:two", "name": "İki" } } },
                { "item": { "data": { "uri": "spotify:artist:three", "name": "Üç" } } },
                { "item": { "data": { "uri": "spotify:user:x:playlist:y", "name": "Liste" } } }
            ]}
        }}}));
        let names: Vec<&str> = people.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Bir", "İki"]);
        assert_eq!(people[0].image_url.as_deref(), Some("https://i.scdn.co/image/x"));
    }
}
