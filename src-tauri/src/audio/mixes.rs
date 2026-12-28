//! The mixes Spotify makes for the account: by genre, mood, decade and artist, and the daily ones.
//! They are ordinary playlists with songs chosen for the user, so they open and play like any other.

use super::pathfinder::Query;
use super::{normalize_spotify_image_url, LocalAudioEngine};
use crate::spotify::PlaylistSummary;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const BROWSE_PAGE: Query = Query {
    operation: "browsePage",
    hashes: &["f5c4e6d668f5716464a231c1cc8b22c1cbf6ad68b09929fd7de813a30581298b"],
};
const MADE_FOR_YOU: &str = "spotify:page:0JQ5DAt0tbjZptfcdMSKl3";
const MAX_MIXES: usize = 20;

/// The sections of the page in the order they are shown. Their titles change with the language of
/// the account, their addresses do not.
const SECTIONS: &[(&str, &str)] = &[
    ("genre", "spotify:section:0JQ5DACFo5h0jxzOyHOsI9"),
    ("mood", "spotify:section:0JQ5DACFo5h0jxzOyHOsIc"),
    ("decade", "spotify:section:0JQ5DACFo5h0jxzOyHOsIb"),
    ("artist", "spotify:section:0JQ5DACFo5h0jxzOyHOsIa"),
    ("daily", "spotify:section:0JQ5DACFo5h0jxzOyHOsIo"),
    ("discover", "spotify:section:0JQ5DACFo5h0jxzOyHOsIf"),
    ("discover", "spotify:section:0JQ5DACFo5h0jxzOyHOsIe"),
    ("friends", "spotify:section:0JQ5DACFo5h0jxzOyHOsIp"),
    ("niche", "spotify:section:0JQ5DATaxswzruE2nWp3Lr"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MixGroup {
    pub kind: String,
    pub mixes: Vec<PlaylistSummary>,
}

/// Descriptions come with links to the artists in them.
fn plain_text(html: &str) -> String {
    let mut inside_tag = false;
    let text: String = html
        .chars()
        .filter(|&c| {
            let keep = !inside_tag && c != '<';
            inside_tag = c == '<' || (inside_tag && c != '>');
            keep
        })
        .collect();
    text.replace("&#x27;", "'").replace("&#39;", "'").replace("&quot;", "\"").replace("&amp;", "&")
}

pub(super) fn parse_playlist(data: &Value) -> Option<PlaylistSummary> {
    let field = |path: &str| data.pointer(path).and_then(Value::as_str).unwrap_or("");
    let uri = field("/uri");
    let id = uri.strip_prefix("spotify:playlist:")?;
    let name = field("/name");
    if name.is_empty() {
        return None;
    }
    Some(PlaylistSummary {
        id: id.to_string(),
        uri: uri.to_string(),
        name: name.to_string(),
        description: plain_text(field("/description")),
        owner_name: field("/ownerV2/data/name").to_string(),
        track_count: 0,
        image_url: normalize_spotify_image_url(field("/images/items/0/sources/0/url")),
        mosaic_urls: Vec::new(),
        collaborative: false,
    })
}

fn parse_groups(root: &Value) -> Vec<MixGroup> {
    let sections = root
        .pointer("/data/browse/sections/items")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut groups: Vec<MixGroup> = Vec::new();
    for (kind, uri) in SECTIONS {
        let mixes: Vec<PlaylistSummary> = sections
            .iter()
            .filter(|section| section.get("uri").and_then(Value::as_str) == Some(uri))
            .filter_map(|section| section.pointer("/sectionItems/items")?.as_array())
            .flatten()
            .filter_map(|item| parse_playlist(item.pointer("/content/data")?))
            .collect();
        match groups.iter_mut().find(|group| group.kind == *kind) {
            Some(group) => group.mixes.extend(mixes),
            None if !mixes.is_empty() => groups.push(MixGroup { kind: kind.to_string(), mixes }),
            None => {}
        }
    }
    groups
}

impl LocalAudioEngine {
    pub async fn fetch_mixes(&self) -> Result<Vec<MixGroup>, String> {
        let answer = self
            .pathfinder(
                &BROWSE_PAGE,
                json!({
                    "uri": MADE_FOR_YOU,
                    "pagePagination": { "offset": 0, "limit": 20 },
                    "sectionPagination": { "offset": 0, "limit": MAX_MIXES },
                    "browseEndUserIntegration": "INTEGRATION_WEB_PLAYER",
                    "includeEpisodeContentRatingsV2": true,
                }),
            )
            .await
            .inspect_err(|e| log::warn!("mixes: {e}"))?;
        Ok(parse_groups(&answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(id: &str, name: &str) -> Value {
        json!({ "content": { "data": {
            "uri": format!("spotify:playlist:{id}"),
            "name": name,
            "description": "<a href=\"spotify:artist:1\">Duman</a>, Mor &amp; Ötesi",
            "images": { "items": [{ "sources": [{ "url": "https://seed-mix-image.spotifycdn.com/x" }] }] },
            "ownerV2": { "data": { "name": "Spotify" } }
        } } })
    }

    fn section(uri: &str, items: Vec<Value>) -> Value {
        json!({ "uri": uri, "sectionItems": { "items": items } })
    }

    #[test]
    fn sorts_the_mixes_into_known_groups() {
        let answer = json!({ "data": { "browse": { "sections": { "items": [
            section(SECTIONS[6].1, vec![json!({ "content": { "data": {} } }), playlist("d", "daylist")]),
            section("spotify:section:unknown", vec![playlist("v", "Videos For You")]),
            section(SECTIONS[0].1, vec![playlist("r", "Rock Mix")]),
            section(SECTIONS[5].1, vec![playlist("w", "Discover Weekly")]),
        ] } } } });
        let groups = parse_groups(&answer);
        let names: Vec<(&str, Vec<&str>)> = groups
            .iter()
            .map(|g| (g.kind.as_str(), g.mixes.iter().map(|m| m.name.as_str()).collect()))
            .collect();
        assert_eq!(names, [("genre", vec!["Rock Mix"]), ("discover", vec!["Discover Weekly", "daylist"])]);
        assert_eq!(groups[0].mixes[0].description, "Duman, Mor & Ötesi");
        assert!(groups[0].mixes[0].image_url.is_some());
    }

    #[test]
    fn an_empty_page_has_no_groups() {
        assert!(parse_groups(&json!({ "data": { "browse": null } })).is_empty());
    }
}
