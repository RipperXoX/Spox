//! What the user saved, and the pages of artists, albums, shows and people.

use super::AppState;
use crate::audio::tags::LikedTags;
use crate::spotify::{
    AlbumDetail, ArtistDetail, ArtistSummary, PagedTracks, PlaylistSummary, PodcastEpisode,
    PodcastShow, TrackItem, UserProfileView,
};
use tauri::State;

#[tauri::command]
pub async fn get_saved_shows(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PodcastShow>, String> {
    let lim = limit.unwrap_or(30).clamp(1, 50);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("shows_v2:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<PodcastShow>>(&cache_key) {
            return Ok(cached);
        }
    }

    // Prefer internal SpClient / Login5 shows lookup, falling back to SpotifyClient if needed.
    if state.audio.is_running().await {
        if let Ok(shows) = state
            .audio
            .fetch_spclient_saved_shows(lim as usize, off as usize)
            .await
        {
            let _ = state.cache.set_cached_json(&cache_key, &shows, 600);
            return Ok(shows);
        }
    }

    state
        .spotify
        .get_saved_shows(lim, off, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_show_episodes(
    state: State<'_, AppState>,
    show_id: String,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PodcastEpisode>, String> {
    let lim = limit.unwrap_or(30).clamp(1, 40);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("show_episodes_v2:{show_id}:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<PodcastEpisode>>(&cache_key) {
            if !cached.is_empty() {
                return Ok(cached);
            }
        }
    }

    // Prefer internal SpClient Show::get + batched EPISODE_V4 (zero 429!).
    if state.audio.is_running().await {
        let eps = state
            .audio
            .fetch_spclient_show_episodes(&show_id, lim as usize, off as usize)
            .await
            .map_err(|e| format!("Podcast bölümleri yüklenemedi: {e}"))?;
        if !eps.is_empty() {
            let _ = state.cache.set_cached_json(&cache_key, &eps, 600);
        }
        return Ok(eps);
    }

    state
        .spotify
        .get_show_episodes(&show_id, lim, off, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_artist_detail(
    state: State<'_, AppState>,
    artist_id: String,
    force_refresh: Option<bool>,
) -> Result<ArtistDetail, String> {
    let force = force_refresh.unwrap_or(false);
    let clean_id = artist_id.rsplit(':').next().unwrap_or(&artist_id);
    let cache_key = format!("artist_v2:{clean_id}");
    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<ArtistDetail>(&cache_key) {
            return Ok(cached);
        }
    }
    let detail = state.audio.fetch_spclient_artist(clean_id).await?;
    let _ = state.cache.set_cached_json(&cache_key, &detail, 1800);
    Ok(detail)
}

/// "This Is …" and the other playlists on the page of the artist.
#[tauri::command]
pub async fn get_artist_playlists(
    state: State<'_, AppState>,
    artist_id: String,
) -> Result<Vec<PlaylistSummary>, String> {
    let id = artist_id.rsplit(':').next().unwrap_or(&artist_id);
    let cache_key = format!("artist_playlists_v1:{id}");
    if let Ok(Some(cached)) = state.cache.get_cached_json(&cache_key) {
        return Ok(cached);
    }
    let playlists = state.audio.fetch_artist_playlists(id).await?;
    let _ = state.cache.set_cached_json(&cache_key, &playlists, 6 * 3600);
    Ok(playlists)
}

#[tauri::command]
pub async fn get_liked_tracks_of_artist(
    state: State<'_, AppState>,
    artist_id: String,
) -> Result<Vec<TrackItem>, String> {
    state.audio.fetch_liked_of_artist(artist_id.rsplit(':').next().unwrap_or(&artist_id)).await
}

#[tauri::command]
pub async fn get_album_detail(
    state: State<'_, AppState>,
    album_id: String,
    force_refresh: Option<bool>,
) -> Result<AlbumDetail, String> {
    let force = force_refresh.unwrap_or(false);
    let clean_id = album_id.rsplit(':').next().unwrap_or(&album_id);
    let cache_key = format!("album_v1:{clean_id}");
    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<AlbumDetail>(&cache_key) {
            return Ok(cached);
        }
    }
    let detail = state.audio.fetch_spclient_album(clean_id).await?;
    let _ = state.cache.set_cached_json(&cache_key, &detail, 1800);
    Ok(detail)
}

/// Likes the songs, or takes the like back.
#[tauri::command]
pub async fn set_tracks_liked(
    state: State<'_, AppState>,
    track_ids: Vec<String>,
    liked: bool,
) -> Result<(), String> {
    if let Err(direct) = state.audio.set_tracks_liked(&track_ids, liked).await {
        log::warn!("like: {direct}");
        for id in &track_ids {
            let done = if liked {
                state.spotify.save_track(id).await
            } else {
                state.spotify.remove_saved_track(id).await
            };
            done.map_err(|e| e.to_string())?;
        }
        state.audio.invalidate_liked_cache().await;
    }
    let _ = state.cache.delete_by_prefix("liked_v4:");
    let _ = state.cache.delete_by_prefix("liked:");
    Ok(())
}

/// `image_base64` is the JPEG data URL the interface has already cropped to a square.
#[tauri::command]
pub async fn set_profile_photo(
    state: State<'_, AppState>,
    image_base64: String,
) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let encoded = image_base64.split_once(',').map_or(image_base64.as_str(), |(_, data)| data);
    let jpeg_bytes = STANDARD
        .decode(encoded.trim())
        .map_err(|_| "Görsel verisi okunamadı.".to_string())?;
    if !jpeg_bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err("Görsel JPEG değil.".to_string());
    }
    state.audio.spclient_set_profile_image(&jpeg_bytes).await?;
    forget_own_profile(&state);
    Ok(())
}

#[tauri::command]
pub async fn remove_profile_photo(state: State<'_, AppState>) -> Result<(), String> {
    state.audio.spclient_remove_profile_image().await?;
    forget_own_profile(&state);
    Ok(())
}

pub(super) fn forget_own_profile(state: &AppState) {
    for prefix in ["user_profile_view_v1", "user:me"] {
        let _ = state.cache.delete_by_prefix(prefix);
    }
}

#[tauri::command]
pub async fn get_liked_track_ids(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    if state.audio.is_running().await {
        return state.audio.fetch_spclient_liked_track_ids().await;
    }
    Ok(Vec::new())
}

/// The genres and moods of the liked songs. A song keeps its own for weeks.
#[tauri::command]
pub async fn get_liked_tags(state: State<'_, AppState>) -> Result<LikedTags, String> {
    const KEY: &str = "liked_tags_v1";
    const KEPT_SECS: i64 = 30 * 24 * 3600;
    let known = state.cache.get_cached_json(KEY).ok().flatten().unwrap_or_default();
    let tags = state.audio.liked_tags(known).await?;
    let _ = state.cache.set_cached_json(KEY, tags.songs(), KEPT_SECS);
    Ok(tags)
}

#[tauri::command]
pub async fn get_liked_tracks(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<PagedTracks, String> {
    let lim = limit.unwrap_or(100).clamp(1, 100) as usize;
    let off = offset.unwrap_or(0) as usize;
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("liked_v4:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<PagedTracks>(&cache_key) {
            return Ok(cached);
        }
    }

    // Prefer internal SpClient context-resolve (`spotify:user:<me>:collection`) — zero 429!
    if state.audio.is_running().await {
        if let Ok(page) = state
            .audio
            .fetch_spclient_liked_tracks(lim, off, force)
            .await
        {
            let expected = page.total.saturating_sub(off).min(lim);
            if expected == 0 || page.items.len() * 2 >= expected {
                let ttl = if page.items.is_empty() { 60 } else { 300 };
                let _ = state.cache.set_cached_json(&cache_key, &page, ttl);
            }
            return Ok(page);
        }
    }

    state
        .spotify
        .get_liked_tracks(lim.min(50) as u32, off as u32, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_followed_artists(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<ArtistSummary>, String> {
    let max = limit.unwrap_or(20).clamp(1, 500) as usize;
    // Prefer zero-429 SpClient user-profile-view/v3 following list.
    if let Ok(profile) = state.audio.fetch_spclient_profile_for(None).await {
        let artists: Vec<ArtistSummary> = profile
            .following
            .into_iter()
            .filter(|p| p.is_artist)
            .take(max)
            .map(|p| {
                let id = p.uri.rsplit(':').next().unwrap_or(&p.uri).to_string();
                ArtistSummary {
                    id,
                    uri: p.uri,
                    name: p.name,
                    image_url: p.image_url,
                }
            })
            .collect();
        if !artists.is_empty() {
            return Ok(artists);
        }
    }
    Ok(state
        .spotify
        .get_followed_artists(max.min(50) as u32)
        .await
        .unwrap_or_default())
}

#[tauri::command]
pub async fn get_user_profile_view(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
    user_id: Option<String>,
) -> Result<UserProfileView, String> {
    let cleaned = user_id.as_deref().and_then(crate::audio::clean_spotify_user_id);
    let target = cleaned.as_deref();
    let cache_key = match target {
        Some(uid) => format!("user_profile_view_v2:{uid}"),
        None => "user_profile_view_v1".to_string(),
    };
    if !force_refresh.unwrap_or(false) {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<UserProfileView>(&cache_key) {
            return Ok(cached);
        }
    }
    let profile = state.audio.fetch_spclient_profile_for(target).await?;
    let _ = state.cache.set_cached_json(&cache_key, &profile, 600);
    Ok(profile)
}

#[tauri::command]
pub async fn set_artist_followed(
    state: State<'_, AppState>,
    artist_id: String,
    followed: bool,
) -> Result<(), String> {
    let clean = artist_id.rsplit(':').next().unwrap_or(&artist_id);
    let uri = format!("spotify:artist:{clean}");
    state
        .audio
        .spclient_set_collection_item("artist", &uri, followed)
        .await?;
    for prefix in ["user_profile_view_v1", "notifications_v2:", "new_releases_v2"] {
        let _ = state.cache.delete_by_prefix(prefix);
    }
    Ok(())
}

#[tauri::command]
pub async fn set_user_followed(
    state: State<'_, AppState>,
    user_id: String,
    followed: bool,
) -> Result<(), String> {
    state
        .audio
        .spclient_set_user_followed(&user_id, followed)
        .await?;
    let _ = state.cache.delete_by_prefix("user_profile_view_v1");
    let id = user_id.rsplit(':').next().unwrap_or(&user_id);
    let _ = state.cache.delete_by_prefix(&format!("user_profile_view_v2:{id}"));
    Ok(())
}

#[tauri::command]
pub async fn set_show_followed(
    state: State<'_, AppState>,
    show_id: String,
    followed: bool,
) -> Result<(), String> {
    let uri = format!("spotify:show:{}", show_id.rsplit(':').next().unwrap_or(&show_id));
    // The list of shows is read under both names as well.
    if let Err(e) = state.audio.spclient_set_collection_item("show", &uri, followed).await {
        log::warn!("follow show: {e}");
        state.audio.spclient_set_collection_item("shows", &uri, followed).await?;
    }
    let _ = state.cache.delete_by_prefix("shows_v2:");
    let _ = state.cache.delete_by_prefix("notifications_v2:");
    Ok(())
}

#[tauri::command]
pub async fn set_album_saved(
    state: State<'_, AppState>,
    album_id: String,
    saved: bool,
) -> Result<(), String> {
    let clean = album_id.rsplit(':').next().unwrap_or(&album_id);
    let uri = format!("spotify:album:{clean}");
    state
        .audio
        .spclient_set_collection_item("collection", &uri, saved)
        .await?;
    let _ = state.cache.delete_by_prefix("saved_albums_v2:");
    Ok(())
}

#[tauri::command]
pub async fn get_saved_albums(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<crate::spotify::AlbumSummary>, String> {
    let lim = limit.unwrap_or(40).clamp(1, 50);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("saved_albums_v2:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state
            .cache
            .get_cached_json::<Vec<crate::spotify::AlbumSummary>>(&cache_key)
        {
            return Ok(cached);
        }
    }

    if state.audio.is_running().await {
        if let Ok(albums) = state
            .audio
            .fetch_spclient_saved_albums(lim as usize, off as usize)
            .await
        {
            let _ = state.cache.set_cached_json(&cache_key, &albums, 600);
            return Ok(albums);
        }
    }
    Ok(Vec::new())
}
