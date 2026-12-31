//! What was listened to, and by friends right now.

use super::{AppState, SESSION_WAIT};
use crate::cache::history::{self, Play, PlayedBy};
use crate::cache::last_song::LastSong;
use crate::spotify::{
    ArtistSummary, FriendActivityItem, HistoryEntry, ListeningActivity, NotificationItem, TrackItem,
};
use tauri::State;

#[tauri::command]
pub fn get_last_song(state: State<'_, AppState>) -> Option<LastSong> {
    state.cache.last_song()
}

#[tauri::command]
pub async fn get_notifications(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<Vec<NotificationItem>, String> {
    let cache_key = "notifications_v2:latest";
    if !force_refresh.unwrap_or(false) {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<NotificationItem>>(cache_key) {
            return Ok(cached);
        }
    }
    state.audio.wait_until_running(SESSION_WAIT).await;
    let items = state.audio.fetch_whats_new().await?;
    if !items.is_empty() {
        let _ = state.cache.set_cached_json(cache_key, &items, 1800);
    }
    Ok(items)
}

#[tauri::command]
pub async fn get_people_news(
    state: State<'_, AppState>,
    lists: Vec<crate::audio::social::WatchedList>,
) -> Result<Vec<crate::audio::social::PersonNews>, String> {
    state.audio.wait_until_running(SESSION_WAIT).await;
    state.audio.people_news(lists).await
}

#[tauri::command]
pub async fn get_top_artists_month(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<ArtistSummary>, String> {
    let max = limit.unwrap_or(14).clamp(1, 30);
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(artists) = state.spotify.get_top_artists("short_term", max).await {
            if !artists.is_empty() {
                return Ok(artists);
            }
        }
    }

    // Fallback when Web API is rate-limited: aggregate top artists from local listening history
    // and resolve HD portraits via zero-rate-limit SpClient.
    let plays = month_of_plays(&state);
    let mut counts: std::collections::HashMap<String, (String, usize)> =
        std::collections::HashMap::new();
    for play in history::really_heard(&plays) {
        let track = &play.track;
        if let (Some(name), Some(uri)) = (track.artists.first(), track.artist_uris.first()) {
            let id = uri.rsplit(':').next().unwrap_or(uri).to_string();
            let entry = counts.entry(id).or_insert_with(|| (name.clone(), 0));
            entry.1 += 1;
        }
    }
    let mut ranked: Vec<(String, String, usize)> = counts
        .into_iter()
        .map(|(id, (name, c))| (id, name, c))
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.2));

    let mut out = Vec::new();
    for (id, name, _) in ranked.into_iter().take(max as usize) {
        if let Ok(detail) = state.audio.fetch_spclient_artist(&id).await {
            out.push(ArtistSummary {
                id: detail.id,
                uri: detail.uri,
                name: detail.name,
                image_url: detail.image_url,
            });
        } else {
            out.push(ArtistSummary {
                id: id.clone(),
                uri: format!("spotify:artist:{id}"),
                name,
                image_url: None,
            });
        }
    }
    Ok(out)
}

/// What was played here in the last 30 days, newest first.
pub(super) fn month_of_plays(state: &AppState) -> Vec<Play> {
    let mut plays = state.cache.plays_since(chrono::Utc::now().timestamp() - 30 * history::DAY_SECS);
    history::estimate_missing(&mut plays);
    plays
}

#[tauri::command]
pub async fn get_listening_activity(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<ListeningActivity, String> {
    const SHOWN: usize = 150;
    const TOP: usize = 6;
    let days = i64::from(days.unwrap_or(7).clamp(1, 30));
    let mut items = state.cache.recent_plays(SHOWN);
    let mut month = month_of_plays(&state);

    // Only with a personal Developer token. The shared one is refused too often.
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(remote) = state.spotify.get_recently_played(50).await {
            history::add_from_spotify(&mut items, remote.clone());
            history::add_from_spotify(&mut month, remote);
        }
    }
    items.truncate(SHOWN);

    let now = chrono::Local::now();
    // Whole days, so that the total is what the bars of the days add up to.
    let first_day = now.date_naive() - chrono::Duration::days(days - 1);
    month.retain(|play| {
        chrono::DateTime::from_timestamp(play.played_at, 0)
            .is_some_and(|at| at.with_timezone(&chrono::Local).date_naive() >= first_day)
    });
    let summary = history::summarize(&month, TOP);
    Ok(ListeningActivity {
        total_plays: summary.plays,
        total_minutes: summary.minutes,
        artists: summary.artists,
        top_artists: summary.top_artists,
        top_tracks: summary.top_tracks,
        daily: history::by_day(&month, now.date_naive(), days),
        items: items
            .into_iter()
            .map(|play| HistoryEntry { track: play.track, played_at: play.played_at })
            .collect(),
    })
}

#[tauri::command]
pub fn clear_listening_history(state: State<'_, AppState>) -> Result<(), String> {
    state.cache.clear_history().map_err(|e| e.to_string())
}

/// The compatible player lives in the page, so the page says what it plays.
#[tauri::command]
pub fn report_web_player(
    state: State<'_, AppState>,
    track: TrackItem,
    playing: bool,
    position_ms: u64,
) {
    state.cache.song_seen(PlayedBy::WebPlayer, &track, playing, position_ms);
}

#[tauri::command]
pub async fn get_top_tracks_month(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<TrackItem>, String> {
    let max = limit.unwrap_or(10).clamp(1, 30);
    if state.auth.get_personal_websdk_access_token().await.is_some() {
        if let Ok(tracks) = state.spotify.get_top_tracks("short_term", max).await {
            if !tracks.is_empty() {
                return Ok(tracks);
            }
        }
    }

    // Fallback: top played tracks from local SQLite listening history
    let plays = month_of_plays(&state);
    let mut counts: std::collections::HashMap<String, (TrackItem, usize)> =
        std::collections::HashMap::new();
    for play in history::really_heard(&plays) {
        let entry = counts
            .entry(play.track.uri.clone())
            .or_insert_with(|| (play.track.clone(), 0));
        entry.1 += 1;
    }
    let mut ranked: Vec<(TrackItem, usize)> = counts.into_values().collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.1));
    Ok(ranked
        .into_iter()
        .take(max as usize)
        .map(|(t, _)| t)
        .collect())
}

#[tauri::command]
pub async fn get_friend_activity(
    state: State<'_, AppState>,
) -> Result<Vec<FriendActivityItem>, String> {
    state.audio.wait_until_running(SESSION_WAIT).await;
    state.audio.fetch_friend_activity().await
}
