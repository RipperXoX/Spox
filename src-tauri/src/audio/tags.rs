//! The genres and moods of songs, for the filter over the liked songs.

use super::ask::SPCLIENT;
use super::LocalAudioEngine;
use librespot_core::Session;
use librespot_protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
use librespot_protocol::extension_kind::ExtensionKind;
use protobuf::{CodedInputStream, EnumOrUnknown};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

const SONGS_AT_ONCE: usize = 100;
/// Without Spotify's own choice: the most frequent tags, and none that only a few songs have.
const OWN_FILTERS: usize = 12;
const FEWEST_SONGS: usize = 5;

pub type TagsOfSongs = HashMap<String, Vec<String>>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagFilter {
    title: String,
    tag: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LikedTags {
    filters: Vec<TagFilter>,
    /// By the id of the song.
    songs: TagsOfSongs,
}

/// `ExtensionDescriptorData`, for which librespot has no type: a list of text, weight and kinds.
fn descriptors(bytes: &[u8]) -> protobuf::Result<Vec<String>> {
    let mut tags = Vec::new();
    let mut input = CodedInputStream::from_bytes(bytes);
    while let Some(field) = input.read_raw_tag_or_eof()? {
        if field != (1 << 3) | 2 {
            skip(&mut input, field)?;
            continue;
        }
        let entry = input.read_bytes()?;
        let mut entry = CodedInputStream::from_bytes(&entry);
        while let Some(field) = entry.read_raw_tag_or_eof()? {
            if field == (1 << 3) | 2 {
                tags.push(entry.read_string()?.trim().to_lowercase());
            } else {
                skip(&mut entry, field)?;
            }
        }
    }
    Ok(tags)
}

fn skip(input: &mut CodedInputStream, field: u32) -> protobuf::Result<()> {
    match field & 7 {
        0 => input.read_raw_varint64().map(drop),
        1 => input.skip_raw_bytes(8),
        2 => {
            let length = input.read_raw_varint32()?;
            input.skip_raw_bytes(length)
        }
        5 => input.skip_raw_bytes(4),
        _ => Err(std::io::Error::from(std::io::ErrorKind::InvalidData).into()),
    }
}

/// Spotify says what a button of the filter stands for in the words "tags contains rock".
fn parse_filters(root: &Value) -> Vec<TagFilter> {
    let filters = root["contentFilters"].as_array().map(Vec::as_slice).unwrap_or_default();
    filters
        .iter()
        .filter_map(|filter| {
            let tag = filter["query"].as_str()?.trim().strip_prefix("tags contains ")?;
            let title = filter["title"].as_str()?.trim();
            (!title.is_empty())
                .then(|| TagFilter { title: title.to_string(), tag: tag.trim().to_lowercase() })
        })
        .collect()
}

fn frequent(songs: &TagsOfSongs) -> Vec<TagFilter> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for tag in songs.values().flatten() {
        *counts.entry(tag).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().filter(|(_, songs)| *songs >= FEWEST_SONGS).collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    counts.truncate(OWN_FILTERS);
    counts
        .into_iter()
        .map(|(tag, _)| {
            let mut letters = tag.chars();
            let first = letters.next().map(|letter| letter.to_uppercase().to_string());
            TagFilter { title: first.unwrap_or_default() + letters.as_str(), tag: tag.to_string() }
        })
        .collect()
}

async fn tags_of(session: &Session, ids: &[String]) -> Result<TagsOfSongs, String> {
    let entity_request = ids
        .iter()
        .map(|id| EntityRequest {
            entity_uri: format!("spotify:track:{id}"),
            query: vec![ExtensionQuery {
                extension_kind: EnumOrUnknown::new(ExtensionKind::TRACK_DESCRIPTOR),
                ..Default::default()
            }],
            ..Default::default()
        })
        .collect();
    let request = BatchedEntityRequest { entity_request, ..Default::default() };
    let answer =
        session.spclient().get_extended_metadata(request).await.map_err(|e| e.to_string())?;
    // A song without tags is remembered too, or it would be asked for again each time.
    let mut found: TagsOfSongs = ids.iter().map(|id| (id.clone(), Vec::new())).collect();
    for data in answer.extended_metadata.into_iter().flat_map(|kind| kind.extension_data) {
        let id = data.entity_uri.rsplit(':').next().unwrap_or_default().to_string();
        let Some(content) = data.extension_data.into_option() else { continue };
        if let Ok(tags) = descriptors(&content.value) {
            found.insert(id, tags);
        }
    }
    Ok(found)
}

impl LocalAudioEngine {
    /// `known` are the tags from before, so that only new songs have to be asked for.
    pub async fn liked_tags(&self, known: TagsOfSongs) -> Result<LikedTags, String> {
        let session = self.open_session().await?;
        let liked = self.fetch_spclient_liked_track_ids().await?;
        let mut songs = TagsOfSongs::with_capacity(liked.len());
        let mut missing = Vec::new();
        for id in liked {
            match known.get(&id) {
                Some(tags) => drop(songs.insert(id, tags.clone())),
                None => missing.push(id),
            }
        }
        for ids in missing.chunks(SONGS_AT_ONCE) {
            songs.extend(tags_of(&session, ids).await?);
        }
        let address =
            format!("{SPCLIENT}/content-filter/v1/liked-songs?subjective=true&market=from_token");
        let chosen = self.ask("liked filters", reqwest::Method::GET, address, None).await;
        let mut filters = chosen.ok().as_ref().map(parse_filters).unwrap_or_default();
        filters.retain(|filter| songs.values().any(|tags| tags.contains(&filter.tag)));
        if filters.is_empty() {
            filters = frequent(&songs);
        }
        Ok(LikedTags { filters, songs })
    }
}

impl LikedTags {
    pub fn songs(&self) -> &TagsOfSongs {
        &self.songs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_tags_of_a_song() {
        // Text "Rock" with weight and kind, an unknown field, then text "chill".
        let bytes = [
            &[0x0a, 13, 0x0a, 4][..], b"Rock", &[0x15, 0, 0, 0x80, 0x3f, 0x18, 1],
            &[0x10, 7, 0x0a, 7, 0x0a, 5], b"chill",
        ]
        .concat();
        assert_eq!(descriptors(&bytes).unwrap(), ["rock", "chill"]);
        assert!(descriptors(&[0x0a, 9, 1]).is_err());
        assert!(descriptors(&[]).unwrap().is_empty());
    }

    #[test]
    fn reads_the_filters() {
        let root = json!({ "contentFilters": [
            { "title": "Hip-Hop", "query": "tags contains hip-hop" },
            { "title": "Other", "query": "artist is x" },
        ]});
        let expected = TagFilter { title: "Hip-Hop".into(), tag: "hip-hop".into() };
        assert_eq!(parse_filters(&root), [expected]);
        assert!(parse_filters(&Value::Null).is_empty());
    }

    #[test]
    fn takes_the_most_frequent_tags_on_its_own() {
        let songs = (0..8)
            .map(|n| (n.to_string(), if n < 5 { vec!["pop".into(), "türkçe".into()] } else { vec!["pop".into()] }))
            .chain([("x".into(), vec!["rare".into()])])
            .collect();
        let titles: Vec<_> = frequent(&songs).into_iter().map(|filter| filter.title).collect();
        assert_eq!(titles, ["Pop", "Türkçe"]);
    }
}
