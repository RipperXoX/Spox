//! What the user saved: liked songs, shows and albums, and whom they follow.

use super::{
    decode_collection_page, encode_proto_int32, encode_proto_string, fetch_album_summaries_batch,
    fetch_shows_batch, LocalAudioEngine, resolve_tracks_batch,
};
use super::ask::{access_token, SPCLIENT};
use crate::spotify::{AlbumSummary, PagedTracks, PodcastShow};
use librespot_core::SpotifyUri;
use std::time::Instant;

impl LocalAudioEngine {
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
        let username = session.username();
        let lim = limit.clamp(1, 50);
        let target_end = offset.saturating_add(lim);

        let mut seen = std::collections::HashSet::new();
        let mut collected: Vec<SpotifyUri> = Vec::with_capacity(target_end);

        // 1. Try SpClient `/collection/v2/paging` with valid show set names.
        for set_name in ["shows", "show"] {
            let mut next_token = String::new();
            let mut set_ok = true;
            for _ in 0..4 {
                let mut req_bytes = Vec::with_capacity(96);
                encode_proto_string(&mut req_bytes, 1, &username);
                encode_proto_string(&mut req_bytes, 2, set_name);
                encode_proto_string(&mut req_bytes, 3, &next_token);
                encode_proto_int32(&mut req_bytes, 4, 50);

                let mut headers = http::HeaderMap::new();
                headers.insert(
                    http::header::CONTENT_TYPE,
                    http::header::HeaderValue::from_static("application/x-protobuf"),
                );
                headers.insert(
                    http::header::ACCEPT,
                    http::header::HeaderValue::from_static("application/x-protobuf"),
                );

                let Ok(bytes) = session
                    .spclient()
                    .request(
                        &http::Method::POST,
                        "/collection/v2/paging",
                        Some(headers),
                        Some(&req_bytes),
                    )
                    .await
                else {
                    set_ok = false;
                    break;
                };

                let (raw_uris, token_opt) = decode_collection_page(&bytes);
                for uri_str in raw_uris {
                    let full_uri = if uri_str.starts_with("spotify:show:") {
                        uri_str
                    } else if !uri_str.contains(':') {
                        format!("spotify:show:{uri_str}")
                    } else {
                        continue;
                    };
                    if !seen.insert(full_uri.clone()) {
                        continue;
                    }
                    if let Ok(parsed) = SpotifyUri::from_uri(&full_uri) {
                        collected.push(parsed);
                    }
                }

                if collected.len() >= target_end {
                    break;
                }
                match token_opt {
                    Some(t) if !t.is_empty() && t != next_token => next_token = t,
                    _ => break,
                }
            }
            if set_ok {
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
        let mut next_token = String::new();
        for _ in 0..4 {
            let mut req_bytes = Vec::with_capacity(96);
            encode_proto_string(&mut req_bytes, 1, &username);
            encode_proto_string(&mut req_bytes, 2, "collection");
            encode_proto_string(&mut req_bytes, 3, &next_token);
            encode_proto_int32(&mut req_bytes, 4, 100);

            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::CONTENT_TYPE,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );
            headers.insert(
                http::header::ACCEPT,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );

            let Ok(bytes) = session
                .spclient()
                .request(
                    &http::Method::POST,
                    "/collection/v2/paging",
                    Some(headers),
                    Some(&req_bytes),
                )
                .await
            else {
                break;
            };

            let (raw_uris, token_opt) = decode_collection_page(&bytes);
            for uri_str in raw_uris {
                if !uri_str.starts_with("spotify:show:") {
                    continue;
                }
                if !seen.insert(uri_str.clone()) {
                    continue;
                }
                if let Ok(parsed) = SpotifyUri::from_uri(&uri_str) {
                    collected.push(parsed);
                }
            }
            if collected.len() >= target_end {
                break;
            }
            match token_opt {
                Some(t) if !t.is_empty() && t != next_token => next_token = t,
                _ => break,
            }
        }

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
        let username = session.username();
        let lim = limit.clamp(1, 50);
        let target_end = offset.saturating_add(lim);

        let mut seen = std::collections::HashSet::new();
        let mut collected: Vec<SpotifyUri> = Vec::with_capacity(target_end);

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
        let mut next_token = String::new();
        for _ in 0..8 {
            let mut req_bytes = Vec::with_capacity(96);
            encode_proto_string(&mut req_bytes, 1, &username);
            encode_proto_string(&mut req_bytes, 2, "collection");
            encode_proto_string(&mut req_bytes, 3, &next_token);
            encode_proto_int32(&mut req_bytes, 4, 200);

            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::CONTENT_TYPE,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );
            headers.insert(
                http::header::ACCEPT,
                http::header::HeaderValue::from_static("application/x-protobuf"),
            );

            let Ok(bytes) = session
                .spclient()
                .request(
                    &http::Method::POST,
                    "/collection/v2/paging",
                    Some(headers),
                    Some(&req_bytes),
                )
                .await
            else {
                break;
            };

            let (raw_uris, token_opt) = decode_collection_page(&bytes);
            for uri_str in raw_uris {
                if !uri_str.starts_with("spotify:album:") {
                    continue;
                }
                if !seen.insert(uri_str.clone()) {
                    continue;
                }
                if let Ok(parsed) = SpotifyUri::from_uri(&uri_str) {
                    collected.push(parsed);
                }
            }
            if collected.len() >= target_end {
                break;
            }
            match token_opt {
                Some(t) if !t.is_empty() && t != next_token => next_token = t,
                _ => break,
            }
        }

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
