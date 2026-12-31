//! The playlists of the user and their songs.

use super::{AppState, SESSION_WAIT};
use crate::audio::playlist_edit::SongAt;
use crate::audio::reconnect::ConnectionPhase;
use crate::spotify::{PagedTracks, PlaylistSummary};
use tauri::State;

pub(super) fn forget_playlist_songs(state: &AppState, playlist_id: &str) {
    for prefix in [
        format!("playlist_tracks_v5:{playlist_id}:"),
        format!("playlist_tracks:{playlist_id}:"),
        "playlists_v2:".to_string(),
        "playlists:".to_string(),
    ] {
        let _ = state.cache.delete_by_prefix(&prefix);
    }
}

/// Returns false when the song is in the list already and `allow_repeat` is not set. `position`
/// puts it at a place in the whole list instead of at the end.
/// Returns the songs that were added. Without `allow_repeat` those already in the list are left out.
#[tauri::command]
pub async fn add_tracks_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_uris: Vec<String>,
    allow_repeat: bool,
) -> Result<Vec<String>, String> {
    let added = state
        .audio
        .add_playlist_tracks(&playlist_id, track_uris.clone(), allow_repeat)
        .await;
    let added = match added {
        Ok(added) => added,
        Err(direct) => {
            log::warn!("add to playlist: {direct}");
            // Spotify's Web API takes a hundred at a time.
            for uris in track_uris.chunks(100) {
                state
                    .spotify
                    .add_tracks_to_playlist(&playlist_id, uris)
                    .await
                    .map_err(|_| format!("Şarkı listeye eklenemedi: {direct}"))?;
            }
            track_uris
        }
    };
    forget_playlist_songs(&state, &playlist_id);
    Ok(added)
}

/// Returns the places the songs had in the whole list, for `put_back_playlist_tracks`.
#[tauri::command]
pub async fn remove_tracks_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    songs: Vec<SongAt>,
) -> Result<Vec<usize>, String> {
    let places = state.audio.remove_playlist_tracks(&playlist_id, &songs).await?;
    forget_playlist_songs(&state, &playlist_id);
    Ok(places)
}

#[tauri::command]
pub async fn put_back_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    songs: Vec<SongAt>,
) -> Result<(), String> {
    state.audio.put_back_playlist_tracks(&playlist_id, songs).await?;
    forget_playlist_songs(&state, &playlist_id);
    Ok(())
}

#[tauri::command]
pub async fn create_playlist(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    is_public: Option<bool>,
) -> Result<PlaylistSummary, String> {
    new_playlist(&state, &name, description.as_deref().unwrap_or(""), is_public).await
}

async fn set_visibility(
    state: &AppState,
    playlist_id: &str,
    name: &str,
    desc: &str,
    public: bool,
) -> Result<(), String> {
    let Err(first) = state.audio.show_on_profile(playlist_id, public).await else {
        return Ok(());
    };
    log::info!("playlist visibility, first way: {first}");
    let second = state.spotify.update_playlist_details(playlist_id, name, desc, Some(public)).await;
    second.map_err(|e| e.to_string())
}

pub async fn new_playlist(
    state: &AppState,
    name: &str,
    desc: &str,
    is_public: Option<bool>,
) -> Result<PlaylistSummary, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Çalma listesi adı boş olamaz".to_string());
    }
    let created = match state.audio.spclient_create_playlist(trimmed, desc).await {
        Ok(pl) => {
            if let Some(pub_flag) = is_public {
                // Best-effort visibility sync without blocking creation on Web API rate limits
                let _ = set_visibility(state, &pl.id, trimmed, desc, pub_flag).await;
            }
            pl
        }
        Err(_) => {
            let user_id = if let Some(sess) = state.audio.session().await {
                sess.username()
            } else {
                "me".to_string()
            };
            state
                .spotify
                .create_playlist(&user_id, trimmed, desc, is_public.unwrap_or(false))
                .await
                .map_err(|e| e.to_string())?
        }
    };
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(created)
}

#[tauri::command]
pub async fn update_playlist_details(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
    description: Option<String>,
    is_public: Option<bool>,
) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Çalma listesi adı boş olamaz".to_string());
    }
    let desc = description.as_deref().unwrap_or("");
    if state
        .audio
        .spclient_update_playlist_details(&playlist_id, trimmed, desc)
        .await
        .is_ok()
    {
        if let Some(public) = is_public {
            if let Err(e) = set_visibility(&state, &playlist_id, trimmed, desc, public).await {
                log::warn!("playlist visibility: {e}");
                let _ = state.cache.delete_by_prefix("playlists_v2:");
                return Err("Ad ve açıklama kaydedildi, ama Spotify gizlilik ayarını değiştirmedi. Biraz sonra yeniden dene.".to_string());
            }
        }
    } else {
        state
            .spotify
            .update_playlist_details(&playlist_id, trimmed, desc, is_public)
            .await
            .map_err(|e| e.to_string())?;
    }
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

#[tauri::command]
pub async fn upload_playlist_cover(
    state: State<'_, AppState>,
    playlist_id: String,
    image_base64: String,
) -> Result<Option<String>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use image::codecs::jpeg::JpegEncoder;

    let jpeg_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let raw_b64 = image_base64
            .split_once(',')
            .map(|(_, data)| data)
            .unwrap_or(&image_base64)
            .trim();
        let decoded = STANDARD
            .decode(raw_b64.as_bytes())
            .map_err(|_| "Görsel verisi okunamadı.".to_string())?;

        let img = image::load_from_memory(&decoded)
            .map_err(|_| "Desteklenmeyen görsel formatı (JPG veya PNG seçin).".to_string())?;

        // Center-crop to square and resize to 512x512 so it always stays well under Spotify's 256 KB limit.
        let (w, h) = (img.width(), img.height());
        let side = w.min(h);
        let cropped = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
        let resized = cropped.resize_exact(512, 512, image::imageops::FilterType::Lanczos3);
        let rgb = resized.to_rgb8();

        let mut jpeg_bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, 84);
        encoder
            .encode_image(&rgb)
            .map_err(|e| format!("JPEG dönüştürme hatası: {e}"))?;

        if jpeg_bytes.len() > 250_000 {
            jpeg_bytes.clear();
            let mut encoder_low = JpegEncoder::new_with_quality(&mut jpeg_bytes, 68);
            encoder_low
                .encode_image(&rgb)
                .map_err(|e| format!("JPEG sıkıştırma hatası: {e}"))?;
        }
        Ok(jpeg_bytes)
    })
    .await
    .map_err(|e| e.to_string())??;

    let cover = match state
        .audio
        .spclient_upload_playlist_cover(&playlist_id, &jpeg_bytes)
        .await
    {
        Ok(url) => Some(url),
        Err(direct) => {
            log::warn!("playlist cover: {direct}");
            // This way does not tell the new address.
            state
                .spotify
                .upload_playlist_cover_jpeg(&playlist_id, &STANDARD.encode(&jpeg_bytes))
                .await
                .map_err(|_| format!("Kapak kaydedilemedi: {direct}"))?;
            None
        }
    };

    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(cover)
}

#[tauri::command]
pub async fn remove_playlist_cover(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<(), String> {
    state.audio.spclient_remove_playlist_cover(&playlist_id).await?;
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

#[tauri::command]
pub async fn set_playlist_collaborative(
    state: State<'_, AppState>,
    playlist_id: String,
    collaborative: bool,
) -> Result<(), String> {
    state
        .audio
        .spclient_set_playlist_collaborative(&playlist_id, collaborative)
        .await?;
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}

/// Moves the songs next to `target`: behind it when they go down, else before it.
#[tauri::command]
pub async fn move_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    songs: Vec<SongAt>,
    target: SongAt,
    down: bool,
) -> Result<(), String> {
    let moved = state.audio.move_playlist_tracks(&playlist_id, &songs, &target, down).await;
    forget_playlist_songs(&state, &playlist_id);
    moved
}

#[tauri::command]
pub async fn get_playlist_people(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<Vec<crate::spotify::ProfilePerson>, String> {
    state.audio.playlist_people(&playlist_id).await
}

#[tauri::command]
pub async fn get_user_playlists(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<Vec<PlaylistSummary>, String> {
    let lim = limit.unwrap_or(40).clamp(1, 50);
    let off = offset.unwrap_or(0);
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("playlists_v2:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<Vec<PlaylistSummary>>(&cache_key) {
            if !cached.is_empty() {
                return Ok(cached);
            }
        }
    }

    // Prefer internal SpClient rootlist (zero Web API 429 rate limits!).
    if state.audio.is_running().await {
        if let Ok(playlists) = state
            .audio
            .fetch_spclient_playlists(lim as usize, off as usize)
            .await
        {
            let ttl = if playlists.is_empty() { 60 } else { 300 };
            let _ = state.cache.set_cached_json(&cache_key, &playlists, ttl);
            return Ok(playlists);
        }
    }

    state
        .spotify
        .get_user_playlists(lim, off, force)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_playlist_folders(
    state: State<'_, AppState>,
) -> Result<Vec<crate::audio::folders::SpotifyFolder>, String> {
    state.audio.playlist_folders().await
}

/// `id` is made in Spox the first time: sixteen hexadecimal digits, as Spotify's own apps do it.
#[tauri::command]
pub async fn save_folder_to_spotify(
    state: State<'_, AppState>,
    id: String,
    name: String,
    playlist_ids: Vec<String>,
) -> Result<(), String> {
    if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Klasör kimliği geçersiz".to_string());
    }
    state.audio.save_folder(&id, &name, &playlist_ids).await
}

/// The playlists of the folder stay in the library.
#[tauri::command]
pub async fn remove_folder_from_spotify(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.audio.remove_folder(&id).await
}

/// Right after the start the engine still connects, and the other way refuses most lists. Without
/// the internet there is nothing to wait for, and the page shows what is downloaded.
async fn connected_soon(state: &AppState) -> bool {
    let until = tokio::time::Instant::now() + SESSION_WAIT;
    while !state.audio.is_running().await {
        let phase = state.audio.status().await.connection;
        let hopeless = matches!(
            phase,
            ConnectionPhase::WaitingNetwork | ConnectionPhase::NotPremium | ConnectionPhase::Failed
        );
        if hopeless || tokio::time::Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    true
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    limit: Option<u32>,
    offset: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<PagedTracks, String> {
    let lim = limit.unwrap_or(100).clamp(1, 100) as usize;
    let off = offset.unwrap_or(0) as usize;
    let force = force_refresh.unwrap_or(false);
    let cache_key = format!("playlist_tracks_v5:{playlist_id}:{lim}:{off}");

    if !force {
        if let Ok(Some(cached)) = state.cache.get_cached_json::<PagedTracks>(&cache_key) {
            return Ok(cached);
        }
    }

    // Prefer internal SpClient playlist + batched extended-metadata (zero Web API 429!).
    let mut dropped = false;
    for again in [false, true] {
        if again {
            // The connection may just have dropped. A new one is there within a few seconds.
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
        if !connected_soon(&state).await {
            dropped = true;
            break;
        }
        match state.audio.fetch_spclient_playlist_tracks(&playlist_id, lim, off).await {
            Ok(page) => {
                let expected = page.total.saturating_sub(off).min(lim);
                if expected == 0 || page.items.len() * 2 >= expected {
                    let ttl = if page.items.is_empty() { 60 } else { 300 };
                    let _ = state.cache.set_cached_json(&cache_key, &page, ttl);
                }
                return Ok(page);
            }
            Err(e) => {
                log::warn!("songs of playlist {playlist_id}: {e}");
                dropped = true;
            }
        }
    }

    let songs = state.spotify.get_playlist_tracks(&playlist_id, lim as u32, off as u32, force).await;
    songs.map_err(|e| {
        log::warn!("songs of playlist {playlist_id}, second way: {e}");
        // This way knows few lists of other people, so its answer says nothing about the list.
        if dropped {
            "Spotify bağlantısı henüz hazır değil. Birazdan yeniden dene.".to_string()
        } else {
            e.to_string()
        }
    })
}

#[tauri::command]
pub async fn set_playlist_followed(
    state: State<'_, AppState>,
    playlist_id: String,
    followed: bool,
) -> Result<(), String> {
    state
        .audio
        .spclient_set_playlist_followed(&playlist_id, followed)
        .await?;
    let _ = state.cache.delete_by_prefix("playlists_v2:");
    let _ = state.cache.delete_by_prefix("playlists:");
    Ok(())
}
