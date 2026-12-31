//! Spotify Web API & Spotify Connect client with SQLite TTL caching and rate-limit handling.

use crate::auth::{AuthError, AuthManager};
use crate::cache::CacheStore;
use chrono::Utc;
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::RwLock;

const API_BASE: &str = "https://api.spotify.com/v1";

#[derive(Debug, Error)]
pub enum SpotifyError {
    #[error("{0}")]
    Auth(#[from] AuthError),
    #[error("Ağ hatası: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Spotify hız limiti aşıldı ({0} sn sonra tekrar deneyin)")]
    RateLimited(u64),
    #[error("Spotify API hatası ({status}): {message}")]
    Api { status: u16, message: String },
    #[error("JSON ayrıştırma hatası: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyUser {
    pub id: String,
    pub display_name: String,
    pub email: Option<String>,
    pub product: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub description: String,
    pub owner_name: String,
    pub track_count: u32,
    pub image_url: Option<String>,
    #[serde(default)]
    pub mosaic_urls: Vec<String>,
    #[serde(default)]
    pub collaborative: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub artists: Vec<String>,
    pub release_date: String,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackItem {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub artists: Vec<String>,
    #[serde(default)]
    pub artist_uris: Vec<String>,
    pub album_name: String,
    #[serde(default)]
    pub album_uri: Option<String>,
    pub album_image_url: Option<String>,
    pub duration_ms: u64,
    pub explicit: bool,
    #[serde(default)]
    pub added_by: Option<String>,
    #[serde(default)]
    pub added_by_id: Option<String>,
    /// When it was added to the list, in Unix milliseconds.
    #[serde(default)]
    pub added_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
    pub uri: String,
    pub image_url: Option<String>,
    pub release_date: Option<String>,
    /// The podcast an episode belongs to.
    pub parent_uri: Option<String>,
    pub is_new: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub image_url: Option<String>,
    pub top_tracks: Vec<TrackItem>,
    pub albums: Vec<AlbumSummary>,
    pub singles: Vec<AlbumSummary>,
    pub related_artists: Vec<ArtistSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub artists: Vec<ArtistSummary>,
    pub release_date: String,
    pub label: String,
    pub image_url: Option<String>,
    pub tracks: Vec<TrackItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub tracks: Vec<TrackItem>,
    pub playlists: Vec<PlaylistSummary>,
    #[serde(default)]
    pub artists: Vec<ArtistSummary>,
    #[serde(default)]
    pub albums: Vec<AlbumSummary>,
    #[serde(default)]
    pub profiles: Vec<ProfilePerson>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyDevice {
    pub id: Option<String>,
    pub name: String,
    pub device_type: String,
    pub is_active: bool,
    pub volume_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub is_playing: bool,
    pub progress_ms: u64,
    pub device: Option<SpotifyDevice>,
    pub track: Option<TrackItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodcastShow {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub publisher: String,
    pub description: String,
    pub total_episodes: u32,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodcastEpisode {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub description: String,
    pub release_date: String,
    pub duration_ms: u64,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedTracks {
    pub items: Vec<TrackItem>,
    pub total: usize,
    pub offset: usize,
    pub has_more: bool,
    /// Where the next page starts. Items that are not songs are left out, so this is not the
    /// number of songs. 0 in pages that were cached by an older version.
    #[serde(default)]
    pub next_offset: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueState {
    pub queue: Vec<TrackItem>,
    /// How many of them, from the first on, the user added.
    pub queued: usize,
    /// For each song the username of who added it, which Spotify knows in a Jam.
    pub added_by: Vec<Option<String>>,
}

pub struct SpotifyClient {
    http: Client,
    auth: Arc<AuthManager>,
    cache: Arc<CacheStore>,
    rate_limit_until: RwLock<Option<i64>>,
}

impl SpotifyClient {
    pub fn new(http: Client, auth: Arc<AuthManager>, cache: Arc<CacheStore>) -> Self {
        Self {
            http,
            auth,
            cache,
            rate_limit_until: RwLock::new(None),
        }
    }

    async fn check_cooldown(&self) -> Result<(), SpotifyError> {
        if let Some(until) = *self.rate_limit_until.read().await {
            let now = Utc::now().timestamp();
            if until > now {
                return Err(SpotifyError::RateLimited((until - now) as u64));
            }
        }
        Ok(())
    }

    async fn record_rate_limit(&self, retry_after_secs: u64) {
        let clamped = retry_after_secs.clamp(1, 300) as i64;
        let next_until = Utc::now().timestamp() + clamped;
        let mut guard = self.rate_limit_until.write().await;
        *guard = Some(guard.map_or(next_until, |existing| existing.max(next_until)));
    }

    fn get_cached_if_allowed<T: for<'de> Deserialize<'de>>(
        &self,
        cache_key: &str,
        force_refresh: bool,
    ) -> Option<T> {
        if force_refresh {
            return None;
        }
        self.cache.get_cached_json::<T>(cache_key).ok().flatten()
    }

    pub async fn get_current_user(&self, force_refresh: bool) -> Result<SpotifyUser, SpotifyError> {
        let cache_key = "user:me";
        if let Some(cached) = self.get_cached_if_allowed::<SpotifyUser>(cache_key, force_refresh) {
            return Ok(cached);
        }

        let raw: RawUser = self.get_json("/me").await?;
        let user = SpotifyUser {
            id: raw.id,
            display_name: raw.display_name.unwrap_or_else(|| "Spotify Kullanıcısı".to_string()),
            email: raw.email,
            product: raw.product,
            avatar_url: pick_smallest_image(raw.images.as_deref()),
        };

        let _ = self.cache.set_cached_json(cache_key, &user, 1800);
        Ok(user)
    }

    pub async fn get_user_playlists(
        &self,
        limit: u32,
        offset: u32,
        force_refresh: bool,
    ) -> Result<Vec<PlaylistSummary>, SpotifyError> {
        let limit = limit.clamp(1, 50);
        let cache_key = format!("playlists:{limit}:{offset}");
        if let Some(cached) =
            self.get_cached_if_allowed::<Vec<PlaylistSummary>>(&cache_key, force_refresh)
        {
            return Ok(cached);
        }

        let path = format!("/me/playlists?limit={limit}&offset={offset}");
        let raw: RawPaging<Option<RawPlaylist>> = self.get_json(&path).await?;
        let playlists: Vec<PlaylistSummary> = raw
            .items
            .into_iter()
            .flatten()
            .map(RawPlaylist::into_summary)
            .collect();

        let _ = self.cache.set_cached_json(&cache_key, &playlists, 300);
        Ok(playlists)
    }

    pub async fn get_liked_tracks(
        &self,
        limit: u32,
        offset: u32,
        force_refresh: bool,
    ) -> Result<PagedTracks, SpotifyError> {
        let limit = limit.clamp(1, 50);
        let cache_key = format!("liked_v4:{limit}:{offset}");
        if let Some(cached) =
            self.get_cached_if_allowed::<PagedTracks>(&cache_key, force_refresh)
        {
            return Ok(cached);
        }

        let path = format!("/me/tracks?limit={limit}&offset={offset}");
        let raw: RawPaging<RawSavedTrack> = self.get_json(&path).await?;
        let total = raw.total;
        let has_more = raw.next.is_some();
        let next_offset = offset as usize + raw.items.len();
        let items: Vec<TrackItem> = raw
            .items
            .into_iter()
            .map(|item| item.track.into_track_item())
            .collect();
        let page = PagedTracks {
            total: total.max(offset as usize + items.len()),
            offset: offset as usize,
            has_more,
            next_offset,
            items,
        };

        let _ = self.cache.set_cached_json(&cache_key, &page, 180);
        Ok(page)
    }

    pub async fn get_playlist_tracks(
        &self,
        playlist_id: &str,
        limit: u32,
        offset: u32,
        force_refresh: bool,
    ) -> Result<PagedTracks, SpotifyError> {
        let limit = limit.clamp(1, 100);
        let cache_key = format!("playlist_tracks_v5:{playlist_id}:{limit}:{offset}");
        if let Some(cached) =
            self.get_cached_if_allowed::<PagedTracks>(&cache_key, force_refresh)
        {
            return Ok(cached);
        }

        let path = format!(
            "/playlists/{playlist_id}/tracks?limit={limit}&offset={offset}&additional_types=track,episode"
        );
        let raw: RawPaging<RawPlaylistTrack> = self.get_json(&path).await?;
        let total = raw.total;
        let has_more = raw.next.is_some();
        let next_offset = offset as usize + raw.items.len();
        let items: Vec<TrackItem> = raw
            .items
            .into_iter()
            .filter_map(|item| item.track.map(RawTrack::into_track_item))
            .collect();
        let page = PagedTracks {
            total: total.max(offset as usize + items.len()),
            offset: offset as usize,
            has_more,
            next_offset,
            items,
        };

        let _ = self.cache.set_cached_json(&cache_key, &page, 180);
        Ok(page)
    }

    pub async fn search(&self, query: &str, limit: u32) -> Result<SearchResults, SpotifyError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(SearchResults::default());
        }

        let api_limit = limit.clamp(1, 10);
        let cache_key = format!("search_v4:{trimmed}:{api_limit}");
        if let Ok(Some(cached)) = self.cache.get_cached_json::<SearchResults>(&cache_key) {
            return Ok(cached);
        }

        let encoded = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect::<String>();
        let path = format!("/search?q={encoded}&type=track,artist,album,playlist&limit={api_limit}");
        let raw: RawSearchResponse = self.get_json(&path).await?;

        let mut raw_playlists: Vec<RawPlaylist> = raw
            .playlists
            .map(|p| p.items.into_iter().flatten().collect())
            .unwrap_or_default();

        if raw_playlists.is_empty() {
            let pl_path = format!("/search?q={encoded}&type=playlist&limit={api_limit}");
            if let Ok(pl_raw) = self.get_json::<RawSearchResponse>(&pl_path).await {
                raw_playlists = pl_raw
                    .playlists
                    .map(|p| p.items.into_iter().flatten().collect())
                    .unwrap_or_default();
            }
        }

        let mut profiles = Vec::new();
        let mut seen_profiles = std::collections::HashSet::new();
        let q_norm = normalize_search_text(trimmed);
        let q_words: Vec<&str> = q_norm.split_whitespace().collect();
        for pl in &raw_playlists {
            if let Some(ref owner) = pl.owner {
                let owner_id = owner.id.as_deref().unwrap_or("").trim();
                if owner_id.is_empty() || owner_id.eq_ignore_ascii_case("spotify") {
                    continue;
                }
                let display = owner
                    .display_name
                    .as_deref()
                    .unwrap_or(owner_id)
                    .trim();
                let hay = format!("{} {}", normalize_search_text(display), normalize_search_text(owner_id));
                let matches = hay.contains(&q_norm)
                    || (!q_words.is_empty() && q_words.iter().all(|w| hay.contains(w)));
                if matches {
                    let uri = owner
                        .uri
                        .clone()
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

        let playlists: Vec<PlaylistSummary> = raw_playlists
            .into_iter()
            .map(RawPlaylist::into_summary)
            .collect();

        let results = SearchResults {
            tracks: raw
                .tracks
                .map(|p| {
                    p.items
                        .into_iter()
                        .flatten()
                        .map(RawTrack::into_track_item)
                        .collect()
                })
                .unwrap_or_default(),
            playlists,
            artists: raw
                .artists
                .map(|p| {
                    p.items
                        .into_iter()
                        .flatten()
                        .map(RawArtistFull::into_summary)
                        .collect()
                })
                .unwrap_or_default(),
            albums: raw
                .albums
                .map(|p| {
                    p.items
                        .into_iter()
                        .flatten()
                        .map(RawAlbumFull::into_summary)
                        .collect()
                })
                .unwrap_or_default(),
            profiles,
        };

        let _ = self.cache.set_cached_json(&cache_key, &results, 180);
        Ok(results)
    }

    pub async fn get_devices(&self) -> Result<Vec<SpotifyDevice>, SpotifyError> {
        let raw: RawDevicesResponse = self.get_json("/me/player/devices").await?;
        Ok(raw.devices.into_iter().map(RawDevice::into_device).collect())
    }

    pub async fn get_playback_state(&self) -> Result<Option<PlaybackState>, SpotifyError> {
        self.check_cooldown().await?;
        let token = self.auth.get_valid_websdk_access_token().await?;
        let resp = self
            .http
            .get(format!("{API_BASE}/me/player?additional_types=track,episode"))
            .bearer_auth(token)
            .send()
            .await?;

        if resp.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }

        let raw: RawPlaybackState = match parse_response(resp).await {
            Ok(v) => v,
            Err(SpotifyError::RateLimited(secs)) => {
                self.record_rate_limit(secs).await;
                return Err(SpotifyError::RateLimited(secs));
            }
            Err(e) => return Err(e),
        };
        Ok(Some(PlaybackState {
            is_playing: raw.is_playing,
            progress_ms: raw.progress_ms.unwrap_or(0),
            device: raw.device.map(RawDevice::into_device),
            track: raw.item.map(RawTrack::into_track_item),
        }))
    }

    pub async fn play(
        &self,
        context_uri: Option<&str>,
        track_uri: Option<&str>,
        device_id: Option<&str>,
        position_ms: Option<u32>,
    ) -> Result<(), SpotifyError> {
        let mut path = "/me/player/play".to_string();
        if let Some(id) = device_id {
            path.push_str(&format!("?device_id={id}"));
        }

        let mut body = match (context_uri, track_uri) {
            (Some(ctx), Some(track)) => Some(serde_json::json!({
                "context_uri": ctx,
                "offset": { "uri": track }
            })),
            (Some(ctx), None) => Some(serde_json::json!({ "context_uri": ctx })),
            (None, Some(track)) => Some(serde_json::json!({ "uris": [track] })),
            (None, None) => None,
        };
        if let (Some(body), Some(position)) = (body.as_mut(), position_ms) {
            body["position_ms"] = position.into();
        }

        self.send_command(Method::PUT, &path, body).await
    }

    pub async fn pause(&self, device_id: Option<&str>) -> Result<(), SpotifyError> {
        let path = with_device("/me/player/pause", device_id);
        self.send_command(Method::PUT, &path, None).await
    }

    pub async fn next_track(&self, device_id: Option<&str>) -> Result<(), SpotifyError> {
        let path = with_device("/me/player/next", device_id);
        self.send_command(Method::POST, &path, None).await
    }

    pub async fn previous_track(&self, device_id: Option<&str>) -> Result<(), SpotifyError> {
        let path = with_device("/me/player/previous", device_id);
        self.send_command(Method::POST, &path, None).await
    }

    pub async fn set_volume(&self, volume_percent: u8, device_id: Option<&str>) -> Result<(), SpotifyError> {
        let clamped = volume_percent.min(100);
        let mut path = format!("/me/player/volume?volume_percent={clamped}");
        if let Some(id) = device_id {
            path.push_str(&format!("&device_id={id}"));
        }
        self.send_command(Method::PUT, &path, None).await
    }

    pub async fn transfer_playback(&self, device_id: &str, play: bool) -> Result<(), SpotifyError> {
        let body = serde_json::json!({
            "device_ids": [device_id],
            "play": play
        });
        self.send_command(Method::PUT, "/me/player", Some(body)).await
    }

    pub async fn get_saved_shows(
        &self,
        limit: u32,
        offset: u32,
        force_refresh: bool,
    ) -> Result<Vec<PodcastShow>, SpotifyError> {
        let limit = limit.clamp(1, 50);
        let cache_key = format!("shows:{limit}:{offset}");
        if let Some(cached) =
            self.get_cached_if_allowed::<Vec<PodcastShow>>(&cache_key, force_refresh)
        {
            return Ok(cached);
        }

        let path = format!("/me/shows?limit={limit}&offset={offset}");
        let raw: RawPaging<RawSavedShow> = self.get_json(&path).await?;
        let shows: Vec<PodcastShow> = raw
            .items
            .into_iter()
            .map(|item| item.show.into_show())
            .collect();

        let _ = self.cache.set_cached_json(&cache_key, &shows, 600);
        Ok(shows)
    }

    pub async fn get_show_episodes(
        &self,
        show_id: &str,
        limit: u32,
        offset: u32,
        force_refresh: bool,
    ) -> Result<Vec<PodcastEpisode>, SpotifyError> {
        let limit = limit.clamp(1, 50);
        let cache_key = format!("show_episodes:{show_id}:{limit}:{offset}");
        if let Some(cached) =
            self.get_cached_if_allowed::<Vec<PodcastEpisode>>(&cache_key, force_refresh)
        {
            return Ok(cached);
        }

        let path = format!("/shows/{show_id}/episodes?limit={limit}&offset={offset}");
        let raw: RawPaging<Option<RawEpisode>> = self.get_json(&path).await?;
        let episodes: Vec<PodcastEpisode> = raw
            .items
            .into_iter()
            .flatten()
            .map(RawEpisode::into_episode)
            .collect();

        let _ = self.cache.set_cached_json(&cache_key, &episodes, 300);
        Ok(episodes)
    }

    pub async fn add_to_queue(&self, track_uri: &str) -> Result<(), SpotifyError> {
        let encoded = url::form_urlencoded::byte_serialize(track_uri.as_bytes()).collect::<String>();
        let path = format!("/me/player/queue?uri={encoded}");
        self.send_command(Method::POST, &path, None).await
    }

    pub async fn save_track(&self, track_id: &str) -> Result<(), SpotifyError> {
        let path = format!("/me/tracks?ids={track_id}");
        self.send_command(Method::PUT, &path, None).await
    }

    pub async fn remove_saved_track(&self, track_id: &str) -> Result<(), SpotifyError> {
        let path = format!("/me/tracks?ids={track_id}");
        self.send_command(Method::DELETE, &path, None).await
    }

    pub async fn add_tracks_to_playlist(
        &self,
        playlist_id: &str,
        track_uris: &[String],
    ) -> Result<(), SpotifyError> {
        let path = format!("/playlists/{playlist_id}/tracks");
        let body = serde_json::json!({ "uris": track_uris });
        self.send_command(Method::POST, &path, Some(body)).await
    }

    pub async fn create_playlist(
        &self,
        _user_id: &str,
        name: &str,
        description: &str,
        is_public: bool,
    ) -> Result<PlaylistSummary, SpotifyError> {
        self.check_cooldown().await?;
        let token = self.auth.get_valid_access_token().await?;
        let body = serde_json::json!({
            "name": name,
            "description": description,
            "public": is_public
        });
        let resp = self
            .http
            .post(format!("{API_BASE}/me/playlists"))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await?;
        let raw: RawPlaylist = match parse_response(resp).await {
            Ok(data) => data,
            Err(SpotifyError::RateLimited(secs)) => {
                self.record_rate_limit(secs).await;
                return Err(SpotifyError::RateLimited(secs));
            }
            Err(e) => return Err(e),
        };
        Ok(raw.into_summary())
    }

    pub async fn update_playlist_details(
        &self,
        playlist_id: &str,
        name: &str,
        description: &str,
        is_public: Option<bool>,
    ) -> Result<(), SpotifyError> {
        let path = format!("/playlists/{playlist_id}");
        let mut body = serde_json::json!({
            "name": name,
            "description": description
        });
        if let Some(pub_flag) = is_public {
            body["public"] = serde_json::json!(pub_flag);
        }
        self.send_command(Method::PUT, &path, Some(body)).await
    }

    /// Uploads a base64-encoded JPEG cover image (< 256 KB) to a user-owned Spotify playlist.
    pub async fn upload_playlist_cover_jpeg(
        &self,
        playlist_id: &str,
        base64_jpeg: &str,
    ) -> Result<(), SpotifyError> {
        self.check_cooldown().await?;
        let token = self.auth.get_valid_access_token().await?;
        let url = format!("https://api.spotify.com/v1/playlists/{playlist_id}/images");
        let resp = self
            .http
            .put(&url)
            .bearer_auth(&token)
            .header(reqwest::header::CONTENT_TYPE, "image/jpeg")
            .body(base64_jpeg.to_string())
            .send()
            .await?;

        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            let wait = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(5);
            self.record_rate_limit(wait).await;
            return Err(SpotifyError::RateLimited(wait));
        }
        if !resp.status().is_success() {
            let code = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(SpotifyError::Api {
                status: code,
                message: text,
            });
        }
        Ok(())
    }

    pub async fn set_shuffle(&self, state: bool) -> Result<(), SpotifyError> {
        let path = format!("/me/player/shuffle?state={state}");
        self.send_command(Method::PUT, &path, None).await
    }

    pub async fn set_repeat(&self, mode: &str) -> Result<(), SpotifyError> {
        let normalized = match mode {
            "track" | "context" => mode,
            _ => "off",
        };
        let path = format!("/me/player/repeat?state={normalized}");
        self.send_command(Method::PUT, &path, None).await
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, SpotifyError> {
        self.check_cooldown().await?;
        let token = self.auth.get_valid_websdk_access_token().await?;
        let resp = self
            .http
            .get(format!("{API_BASE}{path}"))
            .bearer_auth(&token)
            .send()
            .await?;

        match parse_response(resp).await {
            Ok(data) => Ok(data),
            Err(SpotifyError::RateLimited(secs)) if secs <= 4 => {
                let wait = secs.max(1);
                self.record_rate_limit(wait).await;
                tokio::time::sleep(Duration::from_secs(wait)).await;
                let retry_resp = self
                    .http
                    .get(format!("{API_BASE}{path}"))
                    .bearer_auth(&token)
                    .send()
                    .await?;
                match parse_response(retry_resp).await {
                    Ok(data) => Ok(data),
                    Err(SpotifyError::RateLimited(s)) => {
                        self.record_rate_limit(s).await;
                        Err(SpotifyError::RateLimited(s))
                    }
                    Err(e) => Err(e),
                }
            }
            Err(SpotifyError::RateLimited(secs)) => {
                self.record_rate_limit(secs).await;
                Err(SpotifyError::RateLimited(secs))
            }
            Err(e) => Err(e),
        }
    }

    async fn send_command(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<(), SpotifyError> {
        self.check_cooldown().await?;
        // The token of a personal app may only control the player, not change playlists.
        let token = if path.starts_with("/me/player") {
            self.auth.get_valid_websdk_access_token().await?
        } else {
            self.auth.get_valid_access_token().await?
        };
        let mut req = self.http.request(method, format!("{API_BASE}{path}")).bearer_auth(token);
        if let Some(json_body) = body {
            req = req.json(&json_body);
        } else {
            req = req.header("Content-Length", "0");
        }

        let resp = req.send().await?;
        match check_status(resp).await {
            Ok(()) => Ok(()),
            Err(SpotifyError::RateLimited(secs)) => {
                self.record_rate_limit(secs).await;
                Err(SpotifyError::RateLimited(secs))
            }
            Err(e) => Err(e),
        }
    }

    pub async fn get_top_artists(
        &self,
        time_range: &str,
        limit: u32,
    ) -> Result<Vec<ArtistSummary>, SpotifyError> {
        let range = match time_range {
            "short_term" | "medium_term" | "long_term" => time_range,
            _ => "short_term",
        };
        let cache_key = format!("top_artists:{range}:{limit}");
        if let Ok(Some(cached)) = self.cache.get_cached_json::<Vec<ArtistSummary>>(&cache_key) {
            return Ok(cached);
        }

        let path = format!(
            "/me/top/artists?time_range={range}&limit={}",
            limit.clamp(1, 30)
        );
        let raw: RawPaging<RawArtistFull> = self.get_json(&path).await?;
        let items: Vec<ArtistSummary> = raw
            .items
            .into_iter()
            .map(RawArtistFull::into_summary)
            .collect();
        let _ = self.cache.set_cached_json(&cache_key, &items, 1800);
        Ok(items)
    }

    pub async fn get_top_tracks(
        &self,
        time_range: &str,
        limit: u32,
    ) -> Result<Vec<TrackItem>, SpotifyError> {
        let range = match time_range {
            "short_term" | "medium_term" | "long_term" => time_range,
            _ => "short_term",
        };
        let cache_key = format!("top_tracks:{range}:{limit}");
        if let Ok(Some(cached)) = self.cache.get_cached_json::<Vec<TrackItem>>(&cache_key) {
            return Ok(cached);
        }

        let path = format!(
            "/me/top/tracks?time_range={range}&limit={}",
            limit.clamp(1, 30)
        );
        let raw: RawPaging<RawTrack> = self.get_json(&path).await?;
        let items: Vec<TrackItem> = raw.items.into_iter().map(RawTrack::into_track_item).collect();
        let _ = self.cache.set_cached_json(&cache_key, &items, 1800);
        Ok(items)
    }

    pub async fn get_followed_artists(&self, limit: u32) -> Result<Vec<ArtistSummary>, SpotifyError> {
        let cache_key = format!("followed_artists:{limit}");
        if let Ok(Some(cached)) = self.cache.get_cached_json::<Vec<ArtistSummary>>(&cache_key) {
            return Ok(cached);
        }

        let path = format!("/me/following?type=artist&limit={}", limit.clamp(1, 50));
        let raw: RawFollowedArtistsResponse = self.get_json(&path).await?;
        let items: Vec<ArtistSummary> = raw
            .artists
            .items
            .into_iter()
            .map(RawArtistFull::into_summary)
            .collect();
        let _ = self.cache.set_cached_json(&cache_key, &items, 1800);
        Ok(items)
    }

    pub async fn get_recently_played(&self, limit: u32) -> Result<Vec<HistoryEntry>, SpotifyError> {
        let cache_key = format!("recently_played:{limit}");
        if let Ok(Some(cached)) = self.cache.get_cached_json::<Vec<HistoryEntry>>(&cache_key) {
            return Ok(cached);
        }

        let path = format!("/me/player/recently-played?limit={}", limit.clamp(1, 50));
        let raw: RawRecentlyPlayedResponse = self.get_json(&path).await?;
        let items: Vec<HistoryEntry> = raw
            .items
            .into_iter()
            .map(|entry| {
                let played_at = chrono::DateTime::parse_from_rfc3339(&entry.played_at)
                    .map(|dt| dt.timestamp())
                    .unwrap_or(0);
                HistoryEntry {
                    track: entry.track.into_track_item(),
                    played_at,
                }
            })
            .collect();
        let _ = self.cache.set_cached_json(&cache_key, &items, 180);
        Ok(items)
    }
}

fn with_device(base: &str, device_id: Option<&str>) -> String {
    match device_id {
        Some(id) => format!("{base}?device_id={id}"),
        None => base.to_string(),
    }
}

async fn check_status(resp: reqwest::Response) -> Result<(), SpotifyError> {
    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(5);
        return Err(SpotifyError::RateLimited(retry_after));
    }
    let message = resp.text().await.unwrap_or_default();
    Err(SpotifyError::Api {
        status: status.as_u16(),
        message,
    })
}

async fn parse_response<T: for<'de> Deserialize<'de>>(
    resp: reqwest::Response,
) -> Result<T, SpotifyError> {
    let status = resp.status();
    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(5);
        return Err(SpotifyError::RateLimited(retry_after));
    }
    if !status.is_success() {
        let message = resp.text().await.unwrap_or_default();
        return Err(SpotifyError::Api {
            status: status.as_u16(),
            message,
        });
    }
    resp.json::<T>()
        .await
        .map_err(|e| SpotifyError::Parse(e.to_string()))
}

fn pick_smallest_image(images: Option<&[RawImage]>) -> Option<String> {
    let list = images?;
    // Prefer high-resolution (640px) artwork; cached locally in 250 MB LRU disk cache.
    list.iter()
        .max_by_key(|img| img.width.unwrap_or(0))
        .map(|img| img.url.clone())
        .or_else(|| list.first().map(|img| img.url.clone()))
}

#[derive(Debug, Deserialize)]
struct RawImage {
    url: String,
    width: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct RawUser {
    id: String,
    display_name: Option<String>,
    email: Option<String>,
    product: Option<String>,
    images: Option<Vec<RawImage>>,
}

#[derive(Debug, Deserialize)]
struct RawPaging<T> {
    items: Vec<T>,
    #[serde(default)]
    total: usize,
    #[serde(default)]
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawOwner {
    id: Option<String>,
    uri: Option<String>,
    display_name: Option<String>,
}

pub(crate) fn normalize_search_text(input: &str) -> String {
    input
        .chars()
        .flat_map(|c| match c {
            'İ' | 'I' | 'ı' => vec!['i'],
            'Ö' | 'ö' => vec!['o'],
            'Ü' | 'ü' => vec!['u'],
            'Ş' | 'ş' => vec!['s'],
            'Ğ' | 'ğ' => vec!['g'],
            'Ç' | 'ç' => vec!['c'],
            other => other.to_lowercase().collect::<Vec<_>>(),
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct RawTracksRef {
    total: u32,
}

#[derive(Debug, Deserialize)]
struct RawPlaylist {
    id: String,
    uri: String,
    name: String,
    description: Option<String>,
    owner: Option<RawOwner>,
    tracks: Option<RawTracksRef>,
    images: Option<Vec<RawImage>>,
}

impl RawPlaylist {
    fn into_summary(self) -> PlaylistSummary {
        PlaylistSummary {
            id: self.id,
            uri: self.uri,
            name: self.name,
            description: self.description.unwrap_or_default(),
            owner_name: self
                .owner
                .and_then(|o| o.display_name)
                .unwrap_or_else(|| "Spotify".to_string()),
            track_count: self.tracks.map(|t| t.total).unwrap_or(0),
            image_url: pick_smallest_image(self.images.as_deref()),
            mosaic_urls: Vec::new(),
            collaborative: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawArtist {
    name: String,
    #[serde(default)]
    uri: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawAlbum {
    name: String,
    #[serde(default)]
    uri: Option<String>,
    images: Option<Vec<RawImage>>,
}

#[derive(Debug, Deserialize)]
struct RawEpisodeShow {
    name: String,
    #[serde(default)]
    publisher: Option<String>,
    #[serde(default)]
    images: Option<Vec<RawImage>>,
}

#[derive(Debug, Deserialize)]
struct RawTrack {
    id: Option<String>,
    uri: String,
    name: String,
    #[serde(default)]
    artists: Vec<RawArtist>,
    #[serde(default)]
    album: Option<RawAlbum>,
    #[serde(default)]
    show: Option<RawEpisodeShow>,
    #[serde(default)]
    images: Option<Vec<RawImage>>,
    #[serde(default)]
    duration_ms: u64,
    #[serde(default)]
    explicit: bool,
}

impl RawTrack {
    fn into_track_item(self) -> TrackItem {
        let (album_name, album_uri, album_image_url) = match self.album {
            Some(album) => (
                album.name,
                album.uri,
                pick_smallest_image(album.images.as_deref()),
            ),
            None => match &self.show {
                Some(show) => (
                    show.name.clone(),
                    None,
                    pick_smallest_image(self.images.as_deref())
                        .or_else(|| pick_smallest_image(show.images.as_deref())),
                ),
                None => (
                    String::new(),
                    None,
                    pick_smallest_image(self.images.as_deref()),
                ),
            },
        };
        let (artists, artist_uris) = if !self.artists.is_empty() {
            let uris = self.artists.iter().filter_map(|a| a.uri.clone()).collect();
            let names = self.artists.into_iter().map(|a| a.name).collect();
            (names, uris)
        } else if let Some(show) = self.show {
            let label = show.publisher.unwrap_or(show.name);
            (vec![label], Vec::new())
        } else {
            (Vec::new(), Vec::new())
        };
        TrackItem {
            id: self.id.unwrap_or_else(|| self.uri.clone()),
            uri: self.uri,
            name: self.name,
            artists,
            artist_uris,
            album_name,
            album_uri,
            album_image_url,
            duration_ms: self.duration_ms,
            explicit: self.explicit,
            added_by: None,
            added_by_id: None,
            added_at: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawSavedTrack {
    track: RawTrack,
}

#[derive(Debug, Deserialize)]
struct RawPlaylistTrack {
    track: Option<RawTrack>,
}

#[derive(Debug, Deserialize)]
struct RawArtistFull {
    id: String,
    uri: String,
    name: String,
    images: Option<Vec<RawImage>>,
}

impl RawArtistFull {
    fn into_summary(self) -> ArtistSummary {
        ArtistSummary {
            id: self.id,
            uri: self.uri,
            name: self.name,
            image_url: pick_smallest_image(self.images.as_deref()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawAlbumFull {
    id: String,
    uri: String,
    name: String,
    #[serde(default)]
    artists: Vec<RawArtist>,
    release_date: Option<String>,
    images: Option<Vec<RawImage>>,
}

impl RawAlbumFull {
    fn into_summary(self) -> AlbumSummary {
        AlbumSummary {
            id: self.id,
            uri: self.uri,
            name: self.name,
            artists: self.artists.into_iter().map(|a| a.name).collect(),
            release_date: self.release_date.unwrap_or_default(),
            image_url: pick_smallest_image(self.images.as_deref()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawSearchResponse {
    tracks: Option<RawPaging<Option<RawTrack>>>,
    playlists: Option<RawPaging<Option<RawPlaylist>>>,
    artists: Option<RawPaging<Option<RawArtistFull>>>,
    albums: Option<RawPaging<Option<RawAlbumFull>>>,
}

#[derive(Debug, Deserialize)]
struct RawDevicesResponse {
    devices: Vec<RawDevice>,
}

#[derive(Debug, Deserialize)]
struct RawDevice {
    id: Option<String>,
    name: String,
    #[serde(rename = "type")]
    device_type: String,
    is_active: bool,
    volume_percent: Option<u8>,
}

impl RawDevice {
    fn into_device(self) -> SpotifyDevice {
        SpotifyDevice {
            id: self.id,
            name: self.name,
            device_type: self.device_type,
            is_active: self.is_active,
            volume_percent: self.volume_percent,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawPlaybackState {
    is_playing: bool,
    progress_ms: Option<u64>,
    device: Option<RawDevice>,
    item: Option<RawTrack>,
}

#[derive(Debug, Deserialize)]
struct RawShow {
    id: String,
    uri: String,
    name: String,
    publisher: String,
    description: Option<String>,
    total_episodes: Option<u32>,
    images: Option<Vec<RawImage>>,
}

impl RawShow {
    fn into_show(self) -> PodcastShow {
        PodcastShow {
            id: self.id,
            uri: self.uri,
            name: self.name,
            publisher: self.publisher,
            description: self.description.unwrap_or_default(),
            total_episodes: self.total_episodes.unwrap_or(0),
            image_url: pick_smallest_image(self.images.as_deref()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawSavedShow {
    show: RawShow,
}

#[derive(Debug, Deserialize)]
struct RawEpisode {
    id: String,
    uri: String,
    name: String,
    description: Option<String>,
    release_date: Option<String>,
    duration_ms: u64,
    images: Option<Vec<RawImage>>,
}

impl RawEpisode {
    fn into_episode(self) -> PodcastEpisode {
        PodcastEpisode {
            id: self.id,
            uri: self.uri,
            name: self.name,
            description: self.description.unwrap_or_default(),
            release_date: self.release_date.unwrap_or_default(),
            duration_ms: self.duration_ms,
            image_url: pick_smallest_image(self.images.as_deref()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePerson {
    pub uri: String,
    pub name: String,
    pub image_url: Option<String>,
    pub is_artist: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfileView {
    pub name: String,
    pub image_url: Option<String>,
    pub followers_count: u64,
    pub following_count: u64,
    pub public_playlists: Vec<PlaylistSummary>,
    pub followers: Vec<ProfilePerson>,
    pub following: Vec<ProfilePerson>,
}

impl From<PodcastEpisode> for TrackItem {
    fn from(episode: PodcastEpisode) -> Self {
        Self {
            id: episode.id,
            uri: episode.uri,
            name: episode.name,
            artists: vec!["Podcast".to_string()],
            artist_uris: Vec::new(),
            album_name: "Podcast".to_string(),
            album_uri: None,
            album_image_url: episode.image_url,
            duration_ms: episode.duration_ms,
            explicit: false,
            added_by: None,
            added_by_id: None,
            added_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendActivityItem {
    pub timestamp_ms: i64,
    pub is_playing: bool,
    pub user_name: String,
    pub user_uri: String,
    pub user_image_url: Option<String>,
    pub track_name: String,
    pub track_uri: String,
    pub track_image_url: Option<String>,
    pub artist_name: String,
    pub artist_uri: Option<String>,
    pub album_name: String,
    pub album_uri: Option<String>,
    pub context_name: Option<String>,
    pub context_uri: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFollowedArtistsResponse {
    artists: RawPaging<RawArtistFull>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub track: TrackItem,
    pub played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyActivity {
    /// Year-month-day in the user's own time zone.
    pub date: String,
    pub count: usize,
    pub minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopArtist {
    pub name: String,
    pub uri: Option<String>,
    /// The cover of a song of theirs that was heard.
    pub image_url: Option<String>,
    pub plays: usize,
    pub minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopTrack {
    pub track: TrackItem,
    pub plays: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningActivity {
    pub total_plays: usize,
    pub total_minutes: u64,
    /// How many different artists.
    pub artists: usize,
    pub top_artists: Vec<TopArtist>,
    pub top_tracks: Vec<TopTrack>,
    pub daily: Vec<DailyActivity>,
    pub items: Vec<HistoryEntry>,
}

#[derive(Debug, Deserialize)]
struct RawRecentlyPlayedItem {
    track: RawTrack,
    played_at: String,
}

#[derive(Debug, Deserialize)]
struct RawRecentlyPlayedResponse {
    #[serde(default)]
    items: Vec<RawRecentlyPlayedItem>,
}

