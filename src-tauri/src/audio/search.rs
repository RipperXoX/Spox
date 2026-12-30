//! Search, and reading the two forms in which Spotify answers it.

use super::{
    encode_path_segment, fetch_meta_tracks_batch, LocalAudioEngine, meta_track_to_item,
    normalize_spotify_image_url,
};
use crate::spotify::{
    AlbumSummary, ArtistSummary, PlaylistSummary, ProfilePerson, SearchResults, TrackItem,
};
use librespot_core::SpotifyUri;
use librespot_metadata::{ Track as MetaTrack};

impl LocalAudioEngine {
    /// Zero-429 internal SpClient catalog search via context-resolve (`spotify:search:<q>`).
    pub async fn search_spclient(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<SearchResults, String> {
        let session = self.open_session().await?;

        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(SearchResults::default());
        }

        let limit = limit.clamp(1, 30);

        // 1. Primary: Login5-authenticated Spotify catalog search (`track,artist,album,playlist`)
        //    Spotify Web API caps `/v1/search` limit at 10 (values > 10 return 400 Bad Request).
        let mut combined: Option<SearchResults> = None;
        let login5_token = session.login5().auth_token().await.ok();
        if let Some(ref token) = login5_token {
            let encoded_q: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
            let api_lim = limit.min(10);
            let url = format!(
                "https://api.spotify.com/v1/search?q={encoded_q}&type=track,artist,album,playlist&limit={api_lim}"
            );
            match self
                .http
                .get(&url)
                .bearer_auth(&token.access_token)
                .header("Accept", "application/json")
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let mut parsed = parse_web_api_search(&json, trimmed);
                        // If combined query returned no playlists (e.g. null items in Spotify's payload),
                        // run a dedicated playlist-only search.
                        if parsed.playlists.is_empty() {
                            let pl_url = format!(
                                "https://api.spotify.com/v1/search?q={encoded_q}&type=playlist&limit={api_lim}"
                            );
                            if let Ok(pl_resp) = self
                                .http
                                .get(&pl_url)
                                .bearer_auth(&token.access_token)
                                .header("Accept", "application/json")
                                .send()
                                .await
                            {
                                if pl_resp.status().is_success() {
                                    if let Ok(pl_json) = pl_resp.json::<serde_json::Value>().await {
                                        let pl_only = parse_web_api_search(&pl_json, trimmed);
                                        if !pl_only.playlists.is_empty() {
                                            parsed.playlists = pl_only.playlists;
                                        }
                                        if parsed.profiles.is_empty() && !pl_only.profiles.is_empty() {
                                            parsed.profiles = pl_only.profiles;
                                        }
                                    }
                                } else {
                                    let st = pl_resp.status();
                                    let body = pl_resp.text().await.unwrap_or_default();
                                    eprintln!("[Spox] Web API playlist search failed ({st}): {body}");
                                }
                            }
                        }
                        if !parsed.tracks.is_empty()
                            || !parsed.playlists.is_empty()
                            || !parsed.artists.is_empty()
                            || !parsed.albums.is_empty()
                            || !parsed.profiles.is_empty()
                        {
                            combined = Some(parsed);
                        }
                    }
                }
                Ok(resp) => {
                    let st = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    eprintln!("[Spox] Web API search failed ({st}): {body}");
                }
                Err(err) => {
                    eprintln!("[Spox] Web API search network error: {err}");
                }
            }
        }

        // 2. SpClient searchview as fallback when Web API was rate-limited or missed artists/playlists.
        let encoded = encode_path_segment(trimmed);
        let locale = crate::i18n::code();
        let sv_endpoints = [
            format!(
                "/searchview/km/v4/search/{encoded}?entityVersion=2&limit={limit}&imageSize=small&catalogue=premium&locale={locale}"
            ),
            format!(
                "/searchview/km/v4/search/{encoded}?entityVersion=2&limit={limit}&imageSize=small&catalogue=premium&locale={locale}&types=artists,playlists"
            ),
            format!(
                "/searchview/v3/search/{encoded}?limit={limit}&catalogue=premium&locale={locale}"
            ),
        ];

        for endpoint in &sv_endpoints {
            let already_has_both = combined
                .as_ref()
                .map(|c| !c.playlists.is_empty() && !c.artists.is_empty())
                .unwrap_or(false);
            if already_has_both {
                break;
            }

            match session
                .spclient()
                .request_as_json(&http::Method::GET, endpoint, None, None)
                .await
            {
                Ok(bytes) => {
                    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        let sv = parse_spclient_search(&json);
                        if let Some(ref mut base) = combined {
                            if base.artists.is_empty() && !sv.artists.is_empty() {
                                base.artists = sv.artists;
                            }
                            if base.playlists.is_empty() && !sv.playlists.is_empty() {
                                base.playlists = sv.playlists;
                            }
                        } else if !sv.tracks.is_empty()
                            || !sv.artists.is_empty()
                            || !sv.albums.is_empty()
                            || !sv.playlists.is_empty()
                        {
                            combined = Some(sv);
                        }
                    } else {
                        let preview = String::from_utf8_lossy(&bytes);
                        let short: String = preview.chars().take(180).collect();
                        eprintln!("[Spox] SpClient {endpoint} non-JSON response: {short}");
                    }
                }
                Err(err) => {
                    eprintln!("[Spox] SpClient {endpoint} failed: {err}");
                }
            }
        }

        if let Some(res) = combined {
            return Ok(res);
        }

        // 3. Final fallback: official librespot-supported `context-resolve/v1/spotify:search:<query+words>`.
        let encoded_words: String = trimmed
            .split_whitespace()
            .map(|word| {
                url::form_urlencoded::byte_serialize(word.as_bytes()).collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("+");
        let search_uri = format!("spotify:search:{encoded_words}");

        if let Ok(ctx) = session.spclient().get_context(&search_uri).await {
            let track_uris: Vec<SpotifyUri> = ctx
                .pages
                .iter()
                .flat_map(|p| p.tracks.iter())
                .filter_map(|t| SpotifyUri::from_uri(t.uri()).ok())
                .filter(|u| matches!(u, SpotifyUri::Track { .. }))
                .take(limit)
                .collect();

            if !track_uris.is_empty() {
                let raw_tracks = fetch_meta_tracks_batch(&session, track_uris).await?;
                return Ok(build_search_results_from_meta_tracks(raw_tracks));
            }
        }

        Ok(SearchResults::default())
    }
}

pub(super) fn build_search_results_from_meta_tracks(raw_tracks: Vec<MetaTrack>) -> SearchResults {
    let mut tracks = Vec::with_capacity(raw_tracks.len());
    let mut artists = Vec::new();
    let mut albums = Vec::new();
    let mut seen_artists = std::collections::HashSet::new();
    let mut seen_albums = std::collections::HashSet::new();

    for t in raw_tracks {
        // Extract unique artists & albums directly from resolved tracks (zero extra network calls!).
        for artist in t.artists.iter() {
            let uri = artist.id.to_uri().unwrap_or_default();
            if !uri.is_empty() && seen_artists.insert(uri.clone()) {
                let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                let image_url = artist
                    .portraits
                    .iter()
                    .max_by_key(|img| img.width)
                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                artists.push(ArtistSummary {
                    id,
                    uri,
                    name: artist.name.clone(),
                    image_url,
                });
            }
        }

        let album_uri = t.album.id.to_uri().unwrap_or_default();
        if !album_uri.is_empty() && seen_albums.insert(album_uri.clone()) {
            let id = album_uri.rsplit(':').next().unwrap_or(&album_uri).to_string();
            let image_url = t
                .album
                .covers
                .iter()
                .max_by_key(|img| img.width)
                .or_else(|| t.album.cover_group.iter().max_by_key(|img| img.width))
                .map(|img| format!("https://i.scdn.co/image/{}", img.id));
            let album_artists: Vec<String> = if !t.artists_with_role.is_empty() {
                t.artists_with_role.iter().map(|a| a.name.clone()).collect()
            } else {
                t.artists.iter().map(|a| a.name.clone()).collect()
            };
            albums.push(AlbumSummary {
                id,
                uri: album_uri,
                name: t.album.name.clone(),
                artists: album_artists,
                release_date: String::new(),
                image_url,
            });
        }

        tracks.push(meta_track_to_item(t));
    }

    SearchResults {
        tracks,
        playlists: Vec::new(),
        artists,
        albums,
        profiles: Vec::new(),
    }
}

pub(super) fn parse_web_api_search(root: &serde_json::Value, query: &str) -> SearchResults {
    let tracks = root
        .pointer("/tracks/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let id = t.get("id")?.as_str()?.to_string();
                    let uri = t
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:track:{id}"));
                    let name = t.get("name")?.as_str()?.to_string();
                    let mut artists = Vec::new();
                    let mut artist_uris = Vec::new();
                    if let Some(a_arr) = t.get("artists").and_then(|v| v.as_array()) {
                        for a in a_arr {
                            if let Some(an) = a.get("name").and_then(|v| v.as_str()) {
                                artists.push(an.to_string());
                                artist_uris.push(
                                    a.get("uri")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                );
                            }
                        }
                    }
                    let album = t.get("album");
                    let album_name = album
                        .and_then(|a| a.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let album_uri = album
                        .and_then(|a| a.get("uri"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let album_image_url = album
                        .and_then(|a| a.get("images"))
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let duration_ms = t.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                    let explicit = t.get("explicit").and_then(|v| v.as_bool()).unwrap_or(false);
                    Some(TrackItem {
                        id,
                        uri,
                        name,
                        artists,
                        artist_uris,
                        album_name,
                        album_uri,
                        album_image_url,
                        duration_ms,
                        explicit,
                        added_by: None,
                        added_by_id: None,
                        added_at: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let artists = root
        .pointer("/artists/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let id = a.get("id")?.as_str()?.to_string();
                    let uri = a
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:artist:{id}"));
                    let name = a.get("name")?.as_str()?.to_string();
                    let image_url = a
                        .get("images")
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    Some(ArtistSummary {
                        id,
                        uri,
                        name,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let albums = root
        .pointer("/albums/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let id = a.get("id")?.as_str()?.to_string();
                    let uri = a
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:album:{id}"));
                    let name = a.get("name")?.as_str()?.to_string();
                    let artists = a
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.get("name").and_then(|v| v.as_str()).map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    let release_date = a
                        .get("release_date")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let image_url = a
                        .get("images")
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    Some(AlbumSummary {
                        id,
                        uri,
                        name,
                        artists,
                        release_date,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let playlists = root
        .pointer("/playlists/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let id = p.get("id")?.as_str()?.to_string();
                    let uri = p
                        .get("uri")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("spotify:playlist:{id}"));
                    let name = p.get("name")?.as_str()?.to_string();
                    let description = p
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let owner_name = p
                        .pointer("/owner/display_name")
                        .or_else(|| p.pointer("/owner/id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Spotify")
                        .to_string();
                    let track_count = p
                        .pointer("/tracks/total")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let image_url = p
                        .get("images")
                        .and_then(|v| v.as_array())
                        .and_then(|imgs| imgs.first())
                        .and_then(|img| img.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let collaborative = p
                        .get("collaborative")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    Some(PlaylistSummary {
                        id,
                        uri,
                        name,
                        description,
                        owner_name,
                        track_count,
                        image_url,
                        mosaic_urls: Vec::new(),
                        collaborative,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut profiles = Vec::new();
    let mut seen_profiles = std::collections::HashSet::new();
    let q_norm = crate::spotify::normalize_search_text(query);
    let q_words: Vec<&str> = q_norm.split_whitespace().collect();
    if let Some(arr) = root.pointer("/playlists/items").and_then(|v| v.as_array()) {
        for p in arr {
            let Some(owner_id) = p.pointer("/owner/id").and_then(|v| v.as_str()).map(str::trim) else {
                continue;
            };
            if owner_id.is_empty() || owner_id.eq_ignore_ascii_case("spotify") {
                continue;
            }
            let display = p
                .pointer("/owner/display_name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(owner_id);
            let hay = format!(
                "{} {}",
                crate::spotify::normalize_search_text(display),
                crate::spotify::normalize_search_text(owner_id)
            );
            let matches = !q_norm.is_empty()
                && (hay.contains(&q_norm)
                    || (!q_words.is_empty() && q_words.iter().all(|w| hay.contains(w))));
            if matches {
                let uri = p
                    .pointer("/owner/uri")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| format!("spotify:user:{owner_id}"));
                if seen_profiles.insert(uri.clone()) {
                    profiles.push(ProfilePerson {
                        uri,
                        name: display.to_string(),
                        image_url: None,
                        is_artist: false,
                    });
                }
            }
        }
    }

    SearchResults {
        tracks,
        playlists,
        artists,
        albums,
        profiles,
    }
}

pub(super) fn parse_spclient_search(root: &serde_json::Value) -> SearchResults {
    let results = root.get("results").unwrap_or(root);

    let tracks = results
        .pointer("/tracks/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let mut artists = Vec::new();
                    let mut artist_uris = Vec::new();
                    if let Some(arr) = item.get("artists").and_then(|v| v.as_array()) {
                        for x in arr {
                            if let Some(aname) = x.get("name").and_then(|n| n.as_str()) {
                                artists.push(aname.to_string());
                                artist_uris.push(
                                    x.get("uri")
                                        .and_then(|n| n.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                );
                            }
                        }
                    }
                    let album_name = item
                        .pointer("/album/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let album_uri = item
                        .pointer("/album/uri")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let album_image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url)
                        .or_else(|| {
                            item.pointer("/album/image")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_spotify_image_url)
                        });
                    let duration_ms = item
                        .get("duration")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let explicit = item
                        .get("explicit")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);

                    Some(TrackItem {
                        id,
                        uri,
                        name,
                        artists,
                        artist_uris,
                        album_name,
                        album_uri,
                        album_image_url,
                        duration_ms,
                        explicit,
                        added_by: None,
                        added_by_id: None,
                        added_at: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let artists = results
        .pointer("/artists/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    Some(ArtistSummary {
                        id,
                        uri,
                        name,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let albums = results
        .pointer("/albums/hits")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                    let name = item.get("name")?.as_str()?.to_string();
                    let artists = item
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    let release_date = item
                        .get("releaseYear")
                        .and_then(|v| v.as_i64())
                        .map(|y| y.to_string())
                        .unwrap_or_default();
                    Some(AlbumSummary {
                        id,
                        uri,
                        name,
                        artists,
                        release_date,
                        image_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut playlists: Vec<PlaylistSummary> = results
        .pointer("/playlists/hits")
        .or_else(|| results.pointer("/playlists/items"))
        .or_else(|| root.pointer("/playlists/hits"))
        .or_else(|| root.pointer("/playlists/items"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(parse_spclient_playlist_item)
                .collect()
        })
        .unwrap_or_default();

    if playlists.is_empty() {
        let mut seen = std::collections::HashSet::new();
        collect_spclient_playlists(root, &mut seen, &mut playlists, 20);
    }

    let mut profiles: Vec<ProfilePerson> = results
        .pointer("/profiles/hits")
        .or_else(|| results.pointer("/users/hits"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let name = item
                        .get("name")
                        .or_else(|| item.get("username"))
                        .and_then(|v| v.as_str())?
                        .to_string();
                    let image_url = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .and_then(normalize_spotify_image_url);
                    Some(ProfilePerson {
                        uri,
                        name,
                        image_url,
                        is_artist: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    if profiles.is_empty() {
        let mut seen = std::collections::HashSet::new();
        collect_spclient_profiles(root, &mut seen, &mut profiles, 12);
    }

    SearchResults {
        tracks,
        playlists,
        artists,
        albums,
        profiles,
    }
}

pub(super) fn collect_spclient_profiles(
    val: &serde_json::Value,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<ProfilePerson>,
    max_items: usize,
) {
    if out.len() >= max_items {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(uri) = map.get("uri").and_then(|v| v.as_str()) {
                if uri.starts_with("spotify:user:") {
                    if let Some(name) = map
                        .get("name")
                        .or_else(|| map.get("display_name"))
                        .or_else(|| map.get("username"))
                        .and_then(|v| v.as_str())
                    {
                        if seen.insert(uri.to_string()) {
                            let image_url = map
                                .get("image")
                                .or_else(|| map.get("image_url"))
                                .and_then(|v| v.as_str())
                                .and_then(normalize_spotify_image_url);
                            out.push(ProfilePerson {
                                uri: uri.to_string(),
                                name: name.to_string(),
                                image_url,
                                is_artist: false,
                            });
                            if out.len() >= max_items {
                                return;
                            }
                        }
                    }
                }
            }
            for child in map.values() {
                collect_spclient_profiles(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr {
                collect_spclient_profiles(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        _ => {}
    }
}

pub(super) fn parse_spclient_playlist_item(item: &serde_json::Value) -> Option<PlaylistSummary> {
    let uri = item.get("uri")?.as_str()?.to_string();
    if !uri.starts_with("spotify:playlist:") {
        return None;
    }
    let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
    let name = item
        .get("name")
        .or_else(|| item.get("title"))
        .and_then(|v| v.as_str())?
        .to_string();
    let owner_name = item
        .get("author")
        .or_else(|| item.pointer("/owner/display_name"))
        .or_else(|| item.pointer("/owner/name"))
        .or_else(|| item.pointer("/owner/id"))
        .and_then(|v| v.as_str())
        .unwrap_or("Spotify")
        .to_string();
    let image_url = item
        .get("image")
        .and_then(|v| v.as_str())
        .and_then(normalize_spotify_image_url)
        .or_else(|| {
            item.get("images")
                .and_then(|v| v.as_array())
                .and_then(|imgs| imgs.first())
                .and_then(|img| img.get("url").or_else(|| img.get("uri")))
                .and_then(|v| v.as_str())
                .and_then(normalize_spotify_image_url)
        });
    let track_count = item
        .get("trackCount")
        .or_else(|| item.pointer("/tracks/total"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    Some(PlaylistSummary {
        id,
        uri,
        name,
        description: item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        owner_name,
        track_count,
        image_url,
        mosaic_urls: Vec::new(),
        collaborative: item
            .get("collaborative")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    })
}

pub(super) fn collect_spclient_playlists(
    val: &serde_json::Value,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<PlaylistSummary>,
    max_items: usize,
) {
    if out.len() >= max_items {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(pl) = parse_spclient_playlist_item(val) {
                if seen.insert(pl.uri.clone()) {
                    out.push(pl);
                    if out.len() >= max_items {
                        return;
                    }
                }
            }
            for child in map.values() {
                collect_spclient_playlists(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr {
                collect_spclient_playlists(child, seen, out, max_items);
                if out.len() >= max_items {
                    return;
                }
            }
        }
        _ => {}
    }
}
