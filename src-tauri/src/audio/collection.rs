//! What the user saved: liked songs, shows and albums, and whom they follow.

use super::{
    fetch_album_summaries_batch, fetch_shows_batch, LocalAudioEngine, resolve_tracks_batch,
};
use super::ask::{access_token, SPCLIENT};
use crate::spotify::{AlbumSummary, PagedTracks, PodcastShow};
use librespot_core::SpotifyUri;
use serde_json::{json, Value};
use std::time::Instant;

const PAGE: i32 = 100;
const MAX_PAGES: usize = 40;

fn collection_page(text: &str) -> Option<(Vec<String>, Option<String>)> {
    let page: Value = serde_json::from_str(text).ok()?;
    let either = |value: &Value, snake: &str, camel: &str| {
        value.get(snake).or_else(|| value.get(camel)).cloned().unwrap_or_default()
    };
    let items = page["items"].as_array().map_or(&[][..], Vec::as_slice);
    let uris = items
        .iter()
        .filter(|item| either(item, "is_removed", "isRemoved").as_bool() != Some(true))
        .filter_map(|item| item["uri"].as_str().map(str::to_string))
        .collect();
    let next = either(&page, "next_page_token", "nextPageToken");
    Some((uris, next.as_str().filter(|token| !token.is_empty()).map(str::to_string)))
}

fn parsed(uris: Vec<String>, prefix: &str) -> Vec<SpotifyUri> {
    let mut seen = std::collections::HashSet::new();
    uris.into_iter()
        .filter(|uri| uri.starts_with(prefix) && seen.insert(uri.clone()))
        .filter_map(|uri| SpotifyUri::from_uri(&uri).ok())
        .collect()
}

impl LocalAudioEngine {
    /// Everything in one of the lists of the library. This service refuses the usual type for
    /// protobuf, so it is asked in JSON.
    pub(super) async fn collection_uris(&self, set: &str) -> Result<Vec<String>, String> {
        let session = self.open_session().await?;
        let mut found = Vec::new();
        let mut page = String::new();
        for _ in 0..MAX_PAGES {
            let answer = self
                .http
                .post(format!("{SPCLIENT}/collection/v2/paging"))
                .bearer_auth(access_token(&session).await?)
                .header("Accept", "application/json")
                .json(&json!({
                    "username": session.username(),
                    "set": set,
                    "pagination_token": page,
                    "limit": PAGE,
                }))
                .send()
                .await
                .map_err(|e| format!("{set}: {e}"))?;
            let status = answer.status();
            let text = answer.text().await.map_err(|e| format!("{set}: {e}"))?;
            if !status.is_success() {
                let reason: String = text.replace(&session.username(), "***").chars().take(200).collect();
                return Err(format!("{set}: {status} {reason}"));
            }
            let (uris, next) = collection_page(&text).ok_or_else(|| format!("{set}: not JSON"))?;
            found.extend(uris);
            match next {
                Some(next) if next != page => page = next,
                _ => return Ok(found),
            }
        }
        Ok(found)
    }

    pub async fn invalidate_liked_cache(&self) {
        *self.liked_uris_cache.write().await = None;
    }

    /// Fast zero-429 fetch of ALL liked track IDs (no track metadata resolution, ~150ms)
    /// so heart icons in playlists, albums, search, and player bar are accurate immediately.
    pub async fn fetch_spclient_liked_track_ids(&self) -> Result<Vec<String>, String> {
        let uris = self.load_all_liked_uris(false).await?;
        Ok(uris
            .into_iter()
            .filter_map(|u| u.rsplit(':').next().map(ToString::to_string))
            .collect())
    }

    pub(super) async fn load_all_liked_uris(&self, force_refresh: bool) -> Result<Vec<String>, String> {
        let session = self.open_session().await?;
        let username = session.username();

        let cached_hit = {
            let guard = self.liked_uris_cache.read().await;
            guard.as_ref().and_then(|entry| {
                if !force_refresh
                    && entry.username == username
                    && entry.fetched_at.elapsed().as_secs() < LIKED_MEMORY_TTL_SECS
                {
                    Some(entry.uris.clone())
                } else {
                    None
                }
            })
        };

        if let Some(existing) = cached_hit {
            return Ok(existing);
        }

        let uri = format!("spotify:user:{username}:collection");
        let ctx = session
            .spclient()
            .get_context(&uri)
            .await
            .map_err(|e| e.to_string())?;

        let mut collected: Vec<String> = Vec::new();
        let mut seen_uris = std::collections::HashSet::new();
        let mut pending_next_urls: std::collections::VecDeque<String> =
            std::collections::VecDeque::new();
        let mut visited_urls = std::collections::HashSet::new();

        let mut push_track_uri = |raw: &str| {
            if let Ok(parsed) = SpotifyUri::from_uri(raw) {
                if matches!(parsed, SpotifyUri::Track { .. }) {
                    if let Ok(canon) = parsed.to_uri() {
                        if seen_uris.insert(canon.clone()) {
                            collected.push(canon);
                        }
                    }
                }
            }
        };

        for page in &ctx.pages {
            if !page.tracks.is_empty() {
                for t in &page.tracks {
                    push_track_uri(t.uri());
                }
            } else if let Some(ref page_url) = page.page_url {
                if !page_url.is_empty() && visited_urls.insert(page_url.clone()) {
                    if let Ok(bytes) = session.spclient().get_next_page(page_url).await {
                        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) {
                                for t in arr {
                                    if let Some(s) = t.get("uri").and_then(|u| u.as_str()) {
                                        push_track_uri(s);
                                    }
                                }
                            }
                            if let Some(next_u) = json
                                .get("next_page_url")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty())
                            {
                                pending_next_urls.push_back(next_u.to_string());
                            }
                        }
                    }
                }
            }

            if let Some(ref next_u) = page.next_page_url {
                if !next_u.is_empty() {
                    pending_next_urls.push_back(next_u.clone());
                }
            }
        }

        // Follow next_page_url chain (up to 30 pages = thousands of liked tracks).
        let mut hops = 0usize;
        while let Some(url) = pending_next_urls.pop_front() {
            if hops >= 30 {
                break;
            }
            if !visited_urls.insert(url.clone()) {
                continue;
            }
            hops += 1;
            let Ok(bytes) = session.spclient().get_next_page(&url).await else {
                continue;
            };
            let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                continue;
            };
            if let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) {
                for t in arr {
                    if let Some(s) = t.get("uri").and_then(|u| u.as_str()) {
                        push_track_uri(s);
                    }
                }
            }
            if let Some(next_u) = json
                .get("next_page_url")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                pending_next_urls.push_back(next_u.to_string());
            }
        }

        *self.liked_uris_cache.write().await = Some(LikedCacheEntry {
            username,
            fetched_at: Instant::now(),
            uris: collected.clone(),
        });
        Ok(collected)
    }

    /// Fetches the user's Liked Songs with full multi-page pagination via SpClient (zero 429!).
    pub async fn fetch_spclient_liked_tracks(
        &self,
        limit: usize,
        offset: usize,
        force_refresh: bool,
    ) -> Result<PagedTracks, String> {
        let session = self.open_session().await?;
        let all_uri_strings = self.load_all_liked_uris(force_refresh).await?;

        let total = all_uri_strings.len();
        let clamped_limit = limit.clamp(1, 100);
        let page_uris: Vec<SpotifyUri> = all_uri_strings
            .into_iter()
            .skip(offset)
            .take(clamped_limit)
            .filter_map(|s| SpotifyUri::from_uri(&s).ok())
            .filter(|u| matches!(u, SpotifyUri::Track { .. }))
            .collect();
        let items = resolve_tracks_batch(&session, page_uris).await?;

        Ok(PagedTracks {
            items,
            total,
            offset,
            has_more: offset.saturating_add(clamped_limit) < total,
            next_offset: offset + clamped_limit,
        })
    }

    /// Fetches the user's followed podcast shows.
    /// Tries SpClient collection sets (`shows`, `podcast`) and falls back to `/v1/me/shows`
    /// using the session's Login5 token so it never fails with `400 Bad Request`.
    pub async fn fetch_spclient_saved_shows(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PodcastShow>, String> {
        let session = self.open_session().await?;
        let lim = limit.clamp(1, 50);

        let mut collected = Vec::new();
        for set in ["show", "shows"] {
            if let Ok(uris) = self.collection_uris(set).await {
                collected = parsed(uris, "spotify:show:");
                break;
            }
        }

        if !collected.is_empty() {
            let show_uris: Vec<SpotifyUri> = collected.into_iter().skip(offset).take(lim).collect();
            return Ok(fetch_shows_batch(&session, show_uris).await);
        }

        // 2. Fallback: Fetch directly via Web API `/v1/me/shows` using the active Login5 token.
        if let Ok(token) = access_token(&session).await {
            let url = format!("https://api.spotify.com/v1/me/shows?limit={lim}&offset={offset}");
            if let Ok(resp) = self
                .http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", "application/json")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let items = json
                            .get("items")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let shows = items
                            .into_iter()
                            .filter_map(|item| {
                                let show = item.get("show")?;
                                let id = show.get("id")?.as_str()?.to_string();
                                let uri = show
                                    .get("uri")
                                    .and_then(|v| v.as_str())
                                    .map(String::from)
                                    .unwrap_or_else(|| format!("spotify:show:{id}"));
                                let name = show.get("name")?.as_str()?.to_string();
                                let publisher = show
                                    .get("publisher")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let description = show
                                    .get("description")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let image_url = show
                                    .get("images")
                                    .and_then(|v| v.as_array())
                                    .and_then(|arr| arr.first())
                                    .and_then(|img| img.get("url"))
                                    .and_then(|v| v.as_str())
                                    .map(String::from);
                                let total_episodes = show
                                    .get("total_episodes")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0) as u32;
                                Some(PodcastShow {
                                    id,
                                    uri,
                                    name,
                                    publisher,
                                    description,
                                    image_url,
                                    total_episodes,
                                })
                            })
                            .collect::<Vec<_>>();
                        return Ok(shows);
                    }
                }
            }
        }

        // 3. Final fallback: scan `"collection"` set for `spotify:show:` URIs.
        collected = parsed(self.collection_uris("collection").await?, "spotify:show:");
        let show_uris: Vec<SpotifyUri> = collected.into_iter().skip(offset).take(lim).collect();
        if show_uris.is_empty() {
            return Ok(Vec::new());
        }
        Ok(fetch_shows_batch(&session, show_uris).await)
    }

    /// Fetches the user's saved albums via zero-429 SpClient `/collection/v2/paging`
    /// (`collection` set filtered to `spotify:album:` URIs) + `ALBUM_V4` batching,
    /// with a Login5 `/v1/me/albums` fallback.
    pub async fn fetch_spclient_saved_albums(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<AlbumSummary>, String> {
        let session = self.open_session().await?;
        let lim = limit.clamp(1, 50);

        // 1. Try Login5 `/v1/me/albums` first (fast, exact saved-album order, 1 call).
        if let Ok(token) = access_token(&session).await {
            let url = format!("https://api.spotify.com/v1/me/albums?limit={lim}&offset={offset}");
            if let Ok(resp) = self
                .http
                .get(&url)
                .bearer_auth(&token)
                .header("Accept", "application/json")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let items = json
                            .get("items")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let albums = items
                            .into_iter()
                            .filter_map(|item| {
                                let alb = item.get("album")?;
                                let id = alb.get("id")?.as_str()?.to_string();
                                let uri = alb
                                    .get("uri")
                                    .and_then(|v| v.as_str())
                                    .map(String::from)
                                    .unwrap_or_else(|| format!("spotify:album:{id}"));
                                let name = alb.get("name")?.as_str()?.to_string();
                                let artists = alb
                                    .get("artists")
                                    .and_then(|v| v.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|a| {
                                                a.get("name").and_then(|n| n.as_str()).map(String::from)
                                            })
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default();
                                let release_date = alb
                                    .get("release_date")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let image_url = alb
                                    .get("images")
                                    .and_then(|v| v.as_array())
                                    .and_then(|arr| arr.first())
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
                            .collect::<Vec<_>>();
                        return Ok(albums);
                    }
                }
            }
        }

        // 2. Fallback: scan SpClient `"collection"` set for `spotify:album:` URIs (zero 429).
        let collected = parsed(self.collection_uris("collection").await?, "spotify:album:");
        let album_uris: Vec<SpotifyUri> = collected.into_iter().skip(offset).take(lim).collect();
        if album_uris.is_empty() {
            return Ok(Vec::new());
        }
        Ok(fetch_album_summaries_batch(&session, album_uris).await)
    }

    /// Saves or removes a track from the user's Liked Songs ("collection") via zero-rate-limit
    /// internal SpClient `/collection/v2/write`.
    pub async fn set_tracks_liked(&self, track_ids: &[String], liked: bool) -> Result<(), String> {
        let session = self.open_session().await?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }

        let now_secs = chrono::Utc::now().timestamp().max(1) as i32;
        let items: Vec<serde_json::Value> = track_ids
            .iter()
            .map(|id| {
                let id = id.rsplit(':').next().unwrap_or(id);
                serde_json::json!({
                    "uri": format!("spotify:track:{id}"),
                    "added_at": now_secs,
                    "is_removed": !liked
                })
            })
            .collect();
        let update_id = format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            rand::random::<u32>(),
            rand::random::<u16>(),
            rand::random::<u16>() & 0x0fff,
            rand::random::<u16>() & 0x0fff,
            rand::random::<u64>() & 0xffff_ffff_ffff
        );

        let token = access_token(&session).await?;

        let http_client = &self.http;
        let url = format!("{SPCLIENT}/collection/v2/write");

        // 1. Try JSON payload with exact `spotify.collection.proto.v2.WriteRequest` field names
        let json_body = serde_json::json!({
            "username": username,
            "set": "collection",
            "items": items,
            "client_update_id": update_id
        });

        let resp = http_client
            .post(url)
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&json_body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status().is_success() {
            self.invalidate_liked_cache().await;
            return Ok(());
        }

        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        eprintln!("[Spox] SpClient /collection/v2/write JSON failed ({status}): {body_text}");
        Err(format!("SpClient /collection/v2/write {status}: {body_text}"))
    }

    /// Saves/follows or removes an artist or album via zero-429 SpClient `/collection/v2/write`.
    pub async fn spclient_set_collection_item(
        &self,
        set_name: &str,
        uri: &str,
        saved: bool,
    ) -> Result<(), String> {
        let session = self.open_session().await?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let now_secs = chrono::Utc::now().timestamp().max(1) as i32;
        let update_id = format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            rand::random::<u32>(),
            rand::random::<u16>(),
            rand::random::<u16>() & 0x0fff,
            rand::random::<u16>() & 0x0fff,
            rand::random::<u64>() & 0xffff_ffff_ffff
        );
        let token = access_token(&session).await?;

        let json_body = serde_json::json!({
            "username": username,
            "set": set_name,
            "items": [{
                "uri": uri,
                "added_at": now_secs,
                "is_removed": !saved
            }],
            "client_update_id": update_id
        });

        let resp = self
            .http
            .post(format!("{SPCLIENT}/collection/v2/write"))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&json_body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status().is_success() {
            return Ok(());
        }
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        Err(format!("SpClient collection write {status}: {txt}"))
    }

    /// Follows or unfollows a Spotify user via zero-429 SpClient `/socialgraph/v2/following`.
    pub async fn spclient_set_user_followed(
        &self,
        user_id: &str,
        followed: bool,
    ) -> Result<(), String> {
        let session = self.open_session().await?;
        let token = access_token(&session).await?;

        let clean_id = user_id.rsplit(':').next().unwrap_or(user_id).trim();
        let uri = format!("spotify:user:{clean_id}");
        let url = format!("{SPCLIENT}/socialgraph/v2/following?format=json");
        let body = serde_json::json!({ "target_uris": [uri] });

        let req = if followed {
            self.http.post(url)
        } else {
            self.http.delete(url)
        };

        let resp = req
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status().is_success() {
            return Ok(());
        }

        // Fallback to standard Web API endpoint if socialgraph rejects.
        let api_url = format!(
            "https://api.spotify.com/v1/me/following?type=user&ids={}",
            url::form_urlencoded::byte_serialize(clean_id.as_bytes()).collect::<String>()
        );
        let api_req = if followed {
            self.http.put(&api_url)
        } else {
            self.http.delete(&api_url)
        };
        let api_resp = api_req
            .bearer_auth(&token)
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if api_resp.status().is_success() {
            return Ok(());
        }
        let status = api_resp.status();
        let text = api_resp.text().await.unwrap_or_default();
        Err(format!("Kullanıcı takip güncellenemedi ({status}): {text}"))
    }
}

pub(super) struct LikedCacheEntry {
    pub(super) username: String,
    pub(super) fetched_at: Instant,
    pub(super) uris: Vec<String>,
}

pub(super) const LIKED_MEMORY_TTL_SECS: u64 = 300;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_page_of_a_collection() {
        let page = r#"{"items":[{"uri":"spotify:artist:a","added_at":1},{"uri":"spotify:artist:b","is_removed":true}],"next_page_token":"x"}"#;
        assert_eq!(collection_page(page), Some((vec!["spotify:artist:a".to_string()], Some("x".to_string()))));
        assert_eq!(collection_page(r#"{"nextPageToken":""}"#), Some((vec![], None)));
        assert_eq!(collection_page("<html>"), None);
    }
}
