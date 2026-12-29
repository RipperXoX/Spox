//! Search, radio, mixes and new releases.

use super::{AppState, SESSION_WAIT};
use super::library::get_user_profile_view;
use crate::audio::links::LinkTarget;
use crate::audio::mixes::MixGroup;
use crate::audio::people::{is_named, merge_people, person_matches};
use crate::spotify::{PlaylistSummary, ProfilePerson, SearchResults, TrackItem};
use tauri::State;

/// Shows what a pasted Spotify link points to.
#[tauri::command]
pub async fn resolve_spotify_link(
    state: State<'_, AppState>,
    link: String,
) -> Result<LinkTarget, String> {
    state.audio.wait_until_running(SESSION_WAIT).await;
    state.audio.resolve_link(&link).await
}

/// Finds people by name or account id.
#[tauri::command]
pub async fn search_profiles(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<ProfilePerson>, String> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let cache_key = format!("people_v3:{}", query.to_lowercase());
    if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<ProfilePerson>>(&cache_key) {
        return Ok(cached);
    }

    state.audio.wait_until_running(SESSION_WAIT).await;
    // Spotify's search misses people at times, so known people and an exact account id count too.
    let exact = async {
        if query.contains(char::is_whitespace) {
            return Vec::new();
        }
        match state.audio.fetch_spclient_profile_for(Some(query)).await {
            Ok(profile) => vec![ProfilePerson {
                uri: format!("spotify:user:{query}"),
                name: profile.name,
                image_url: profile.image_url,
                is_artist: false,
            }],
            Err(_) => Vec::new(),
        }
    };
    let known = async {
        let own = get_user_profile_view(state.clone(), None, None).await;
        own.map_or_else(
            |_| Vec::new(),
            |own| {
                own.following
                    .into_iter()
                    .chain(own.followers)
                    .filter(|person| person_matches(person, query))
                    .collect()
            },
        )
    };
    let (known, exact, found) = tokio::join!(known, exact, state.audio.search_people(query));
    let search_error = found.as_ref().err().cloned();
    let mut people = merge_people([known, exact, found.unwrap_or_default()]);
    // The one who is called exactly so comes before the ones with a longer name.
    people.sort_by_key(|person| !is_named(person, query));
    match search_error {
        Some(e) => {
            log::warn!("people search failed: {e}");
            if people.is_empty() {
                return Err("Profil araması şu anda yanıt vermiyor. Kişinin profil bağlantısını yapıştırabilirsin.".to_string());
            }
        }
        None if people.is_empty() => {}
        None => {
            let _ = state.cache.set_cached_json(&cache_key, &people, 300);
        }
    }
    Ok(people)
}

#[tauri::command]
pub async fn search_spotify(
    state: State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> Result<SearchResults, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(SearchResults::default());
    }

    let lim = limit.unwrap_or(20).clamp(1, 30);
    let cache_key = format!("search_v12:{trimmed}:{lim}");
    if let Ok(Some(cached)) = state.cache.get_cached_json::<SearchResults>(&cache_key) {
        return Ok(cached);
    }

    let mut result: Option<SearchResults> = None;

    // 1. If user connected a personal Web SDK Client ID, Web API `/v1/search` has zero 429
    //    and returns full tracks, artists with photos, albums, AND public playlists!
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(web_res) = state.spotify.search(trimmed, lim).await {
            if !web_res.tracks.is_empty()
                || !web_res.playlists.is_empty()
                || !web_res.artists.is_empty()
                || !web_res.albums.is_empty()
            {
                result = Some(web_res);
            }
        }
    }

    // 2. Fallback to internal SpClient search when no personal token, Web API returned nothing,
    //    or artists/playlists came back empty.
    if state.audio.is_running().await {
        let needs_spclient = match &result {
            None => true,
            Some(r) => r.playlists.is_empty() || r.artists.is_empty(),
        };
        if needs_spclient {
            if let Ok(sp_res) = state.audio.search_spclient(trimmed, lim as usize).await {
                if let Some(ref mut base) = result {
                    if base.playlists.is_empty() && !sp_res.playlists.is_empty() {
                        base.playlists = sp_res.playlists;
                    }
                    if base.artists.is_empty() && !sp_res.artists.is_empty() {
                        base.artists = sp_res.artists;
                    }
                } else {
                    result = Some(sp_res);
                }
            }
        }
    }

    let mut final_res = match result {
        Some(r) => r,
        None => state
            .spotify
            .search(trimmed, lim)
            .await
            .map_err(|e| e.to_string())?,
    };

    // People come from `search_profiles`.
    final_res.profiles.clear();

    if state.audio.is_running().await {
        state.audio.add_artist_pictures(&mut final_res.artists).await;
    }

    // 2.5 Last-resort playlist fallback: match against user's own cached library playlists
    //     so personal playlists matching the query still appear if remote search returned none.
    if final_res.playlists.is_empty() {
        let q_lower = trimmed.to_lowercase();
        let words: Vec<&str> = q_lower.split_whitespace().collect();
        for key in ["playlists_v2:40:0", "playlists_v2:50:0"] {
            if let Ok(Some(user_playlists)) = state.cache.get_cached_json::<Vec<PlaylistSummary>>(key) {
                for pl in user_playlists {
                    let hay = format!("{} {}", pl.name, pl.description).to_lowercase();
                    if hay.contains(&q_lower)
                        || (!words.is_empty() && words.iter().all(|w| hay.contains(w)))
                    {
                        final_res.playlists.push(pl);
                    }
                }
                if !final_res.playlists.is_empty() {
                    break;
                }
            }
        }
    }

    let is_empty = final_res.tracks.is_empty()
        && final_res.artists.is_empty()
        && final_res.albums.is_empty()
        && final_res.playlists.is_empty();
    let ttl = if is_empty { 60 } else { 180 };
    let _ = state.cache.set_cached_json(&cache_key, &final_res, ttl);
    Ok(final_res)
}

#[tauri::command]
pub async fn start_radio(
    state: State<'_, AppState>,
    seed_uri: String,
    play_locally: Option<bool>,
) -> Result<Vec<TrackItem>, String> {
    state
        .audio
        .start_or_fetch_radio(&seed_uri, play_locally.unwrap_or(true))
        .await
}

/// Some of the mixes change several times a day, so they are not kept for long.
#[tauri::command]
pub async fn get_mixes(state: State<'_, AppState>) -> Result<Vec<MixGroup>, String> {
    let cache_key = "mixes_v1";
    if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<MixGroup>>(cache_key) {
        return Ok(cached);
    }
    state.audio.wait_until_running(SESSION_WAIT).await;
    let groups = state.audio.fetch_mixes().await?;
    if !groups.is_empty() {
        let _ = state.cache.set_cached_json(cache_key, &groups, 3600);
    }
    Ok(groups)
}

#[tauri::command]
pub async fn get_new_releases(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<Vec<crate::spotify::AlbumSummary>, String> {
    let cache_key = "new_releases_v2";
    if !force_refresh.unwrap_or(false) {
        if let Ok(Some(cached)) = state
            .cache
            .get_cached_json::<Vec<crate::spotify::AlbumSummary>>(cache_key)
        {
            return Ok(cached);
        }
    }
    state.audio.wait_until_running(SESSION_WAIT).await;
    let albums = state.audio.fetch_new_releases().await?;
    if !albums.is_empty() {
        let _ = state.cache.set_cached_json(cache_key, &albums, 1800);
    }
    Ok(albums)
}
