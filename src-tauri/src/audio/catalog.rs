//! Songs, albums, artists, shows and episodes as Spotify describes them.

use super::{LocalAudioEngine, RADIO_SONGS};
use crate::spotify::{
    AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, PodcastEpisode, PodcastShow, TrackItem,
};
use librespot_connect::{LoadRequest, LoadRequestOptions};
use librespot_core::{Session, SpotifyUri};
use librespot_core::spotify_id::SpotifyId;
use librespot_metadata::{
    Album as MetaAlbum, Artist as MetaArtist, Episode as MetaEpisode, Metadata, Show as MetaShow,
    Track as MetaTrack,
};
use librespot_metadata::audio::{AudioItem, UniqueFields};
use librespot_protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
use librespot_protocol::extension_kind::ExtensionKind;
use librespot_protocol::metadata::{
    Album as ProtoAlbum, Episode as ProtoEpisode, Show as ProtoShow, Track as ProtoTrack,
};
use protobuf::{EnumOrUnknown, Message};

impl LocalAudioEngine {
    /// Fetches a full Artist page (top tracks, albums, singles, related artists) with zero 429!
    pub async fn fetch_spclient_artist(&self, artist_id: &str) -> Result<ArtistDetail, String> {
        let session = self.open_session().await?;

        let uri = if artist_id.starts_with("spotify:artist:") {
            SpotifyUri::from_uri(artist_id).map_err(|e| e.to_string())?
        } else {
            let sid = SpotifyId::from_base62(artist_id).map_err(|e| e.to_string())?;
            SpotifyUri::Artist { id: sid }
        };

        let artist = MetaArtist::get(&session, &uri)
            .await
            .map_err(|e| e.to_string())?;

        let uri_str = artist.id.to_uri().unwrap_or_else(|_| artist_id.to_string());
        let id_str = uri_str.rsplit(':').next().unwrap_or(artist_id).to_string();

        let image_url = artist
            .portraits
            .iter()
            .max_by_key(|img| img.width)
            .or_else(|| artist.portrait_group.iter().max_by_key(|img| img.width))
            .map(|img| format!("https://i.scdn.co/image/{}", img.id));

        let country = session.country();
        let country_tracks = artist.top_tracks.for_country(&country);
        let mut seen_top = std::collections::HashSet::new();
        let top_uris: Vec<SpotifyUri> = if !country_tracks.is_empty() {
            country_tracks.iter().take(10).cloned().collect()
        } else {
            artist
                .top_tracks
                .iter()
                .flat_map(|ct| ct.tracks.iter())
                .filter(|u| u.to_uri().map(|s| seen_top.insert(s)).unwrap_or(false))
                .take(10)
                .cloned()
                .collect()
        };

        let album_uris: Vec<SpotifyUri> = artist
            .albums
            .iter()
            .filter_map(|g| g.first())
            .take(12)
            .cloned()
            .collect();

        let single_uris: Vec<SpotifyUri> = artist
            .singles
            .iter()
            .filter_map(|g| g.first())
            .take(12)
            .cloned()
            .collect();

        let (top_tracks, albums, singles) = tokio::join!(
            resolve_tracks_batch(&session, top_uris),
            fetch_album_summaries_batch(&session, album_uris),
            fetch_album_summaries_batch(&session, single_uris),
        );

        let related_artists: Vec<ArtistSummary> = artist
            .related
            .iter()
            .take(8)
            .filter_map(|rel| {
                let r_uri = rel.id.to_uri().ok()?;
                let r_id = r_uri.rsplit(':').next().unwrap_or(&r_uri).to_string();
                let r_img = rel
                    .portraits
                    .iter()
                    .min_by_key(|img| img.width)
                    .or_else(|| rel.portrait_group.iter().min_by_key(|img| img.width))
                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                Some(ArtistSummary {
                    id: r_id,
                    uri: r_uri,
                    name: rel.name.clone(),
                    image_url: r_img,
                })
            })
            .collect();

        Ok(ArtistDetail {
            id: id_str,
            uri: uri_str,
            name: artist.name,
            image_url,
            top_tracks: top_tracks.unwrap_or_default(),
            albums,
            singles,
            related_artists,
        })
    }

    pub(super) async fn fetch_artist_name(&self, uri: &str) -> Result<(String, Option<String>), String> {
        let session = self.open_session().await?;
        let uri = SpotifyUri::from_uri(uri).map_err(|e| e.to_string())?;
        let artist = MetaArtist::get(&session, &uri).await.map_err(|e| e.to_string())?;
        let image = artist
            .portraits
            .iter()
            .chain(artist.portrait_group.iter())
            .max_by_key(|image| image.width)
            .map(|image| format!("https://i.scdn.co/image/{}", image.id));
        Ok((artist.name, image))
    }

    /// Search often leaves the pictures out. What does not answer soon stays without one.
    pub async fn add_artist_pictures(&self, artists: &mut [ArtistSummary]) {
        const MOST: usize = 12;
        const PATIENCE: std::time::Duration = std::time::Duration::from_millis(2500);
        let missing = artists.iter_mut().filter(|artist| artist.image_url.is_none()).take(MOST);
        futures_util::future::join_all(missing.map(|artist| async {
            let found = tokio::time::timeout(PATIENCE, self.fetch_artist_name(&artist.uri)).await;
            if let Ok(Ok((_, image))) = found {
                artist.image_url = image;
            }
        }))
        .await;
    }

    /// Fetches a full Album page (cover, metadata, all disc tracks) with zero 429!
    pub async fn fetch_spclient_album(&self, album_id: &str) -> Result<AlbumDetail, String> {
        let session = self.open_session().await?;

        let uri = if album_id.starts_with("spotify:album:") {
            SpotifyUri::from_uri(album_id).map_err(|e| e.to_string())?
        } else {
            let sid = SpotifyId::from_base62(album_id).map_err(|e| e.to_string())?;
            SpotifyUri::Album { id: sid }
        };

        let album = MetaAlbum::get(&session, &uri)
            .await
            .map_err(|e| e.to_string())?;

        let uri_str = album.id.to_uri().unwrap_or_else(|_| album_id.to_string());
        let id_str = uri_str.rsplit(':').next().unwrap_or(album_id).to_string();

        let image_url = album
            .covers
            .iter()
            .max_by_key(|img| img.width)
            .or_else(|| album.cover_group.iter().max_by_key(|img| img.width))
            .map(|img| format!("https://i.scdn.co/image/{}", img.id));

        let artists: Vec<ArtistSummary> = album
            .artists
            .iter()
            .filter_map(|a| {
                let a_uri = a.id.to_uri().ok()?;
                let a_id = a_uri.rsplit(':').next().unwrap_or(&a_uri).to_string();
                Some(ArtistSummary {
                    id: a_id,
                    uri: a_uri,
                    name: a.name.clone(),
                    image_url: None,
                })
            })
            .collect();

        let track_uris: Vec<SpotifyUri> = album
            .discs
            .iter()
            .flat_map(|d| d.tracks.iter())
            .cloned()
            .collect();

        let tracks = resolve_tracks_batch(&session, track_uris).await?;
        let release_date = album.date.as_utc().year().to_string();

        Ok(AlbumDetail {
            id: id_str,
            uri: uri_str,
            name: album.name,
            artists,
            release_date,
            label: album.label,
            image_url,
            tracks,
        })
    }

    /// Songs that go with a song or an artist, chosen by Spotify.
    /// When `play_locally` is true and the local engine is running, loads and starts playback immediately.
    pub async fn start_or_fetch_radio(
        &self,
        seed_uri: &str,
        play_locally: bool,
    ) -> Result<Vec<TrackItem>, String> {
        let session = self.open_session().await?;

        let tracks: Vec<TrackItem> = if seed_uri.starts_with("spotify:artist:") {
            let radio = self.fetch_track_radio(seed_uri).await;
            if radio.is_empty() {
                self.fetch_spclient_artist(seed_uri).await?.top_tracks
            } else {
                radio
            }
        } else {
            let mut list = self.fetch_track_radio(seed_uri).await;
            if let Ok(parsed) = SpotifyUri::from_uri(seed_uri) {
                if let Ok(meta) = MetaTrack::get(&session, &parsed).await {
                    let seed_item = meta_track_to_item(meta);
                    list.retain(|t| t.uri != seed_item.uri);
                    list.insert(0, seed_item);
                }
            }
            list
        };

        if tracks.is_empty() {
            return Err("Bu içerik için benzer parça bulunamadı.".to_string());
        }

        if play_locally {
            let guard = self.runtime.read().await;
            if let Some(rt) = guard.as_ref() {
                let uris: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
                let already_active = {
                    let st = self.status.read().await;
                    st.is_playing || st.current_track_uri.is_some()
                };
                if !already_active {
                    let _ = rt.spirc.activate();
                }
                let req = LoadRequest::from_tracks(
                    uris,
                    LoadRequestOptions {
                        start_playing: true,
                        ..LoadRequestOptions::default()
                    },
                );
                rt.spirc
                    .load(req)
                    .map_err(|e| format!("Radyo başlatılamadı: {e}"))?;
            }
        }

        Ok(tracks)
    }

    /// Fetches a podcast show's episodes via internal SpClient `Show::get` + batched `EPISODE_V4` (zero 429!).
    pub async fn fetch_spclient_show_episodes(
        &self,
        show_id: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PodcastEpisode>, String> {
        let session = self.open_session().await?;

        let uri = if show_id.starts_with("spotify:show:") {
            SpotifyUri::from_uri(show_id).map_err(|e| e.to_string())?
        } else {
            let sid = SpotifyId::from_base62(show_id).map_err(|e| e.to_string())?;
            SpotifyUri::Show { id: sid }
        };

        let show = MetaShow::get(&session, &uri)
            .await
            .map_err(|e| e.to_string())?;

        let ep_uris: Vec<SpotifyUri> = show
            .episodes
            .iter()
            .skip(offset)
            .take(limit.clamp(1, 40))
            .cloned()
            .collect();

        Ok(fetch_episodes_batch(&session, ep_uris).await)
    }

    /// The radio Spotify makes for a song or an artist. Without one, the best known songs of the
    /// artist of that song.
    pub(super) async fn fetch_track_radio(&self, track_uri: &str) -> Vec<TrackItem> {
        let Some(session) = self.session().await else {
            return Vec::new();
        };

        // 1. Primary: Spotify's official Track Radio seed endpoint
        if let Some(playlist) = self.radio_playlist_id(&session, track_uri).await {
            if let Ok(paged) = self.fetch_spclient_playlist_tracks(&playlist, RADIO_SONGS, 0).await {
                use rand::seq::SliceRandom;
                let mut filtered: Vec<TrackItem> =
                    paged.items.into_iter().filter(|t| t.uri != track_uri).collect();
                filtered.shuffle(&mut rand::thread_rng());
                if !filtered.is_empty() {
                    return filtered;
                }
            }
        }

        // 2. Fallback: Seed track's primary artist top tracks + related artist top tracks
        let Ok(parsed_uri) = SpotifyUri::from_uri(track_uri) else {
            return Vec::new();
        };
        let Ok(meta_track) = MetaTrack::get(&session, &parsed_uri).await else {
            return Vec::new();
        };
        let Some(primary_artist_uri) = meta_track.artists.first().map(|a| a.id.to_uri()) else {
            return Vec::new();
        };
        let Ok(artist_uri_str) = primary_artist_uri else {
            return Vec::new();
        };
        let artist_id = artist_uri_str.rsplit(':').next().unwrap_or(&artist_uri_str);
        let Ok(artist_detail) = self.fetch_spclient_artist(artist_id).await else {
            return Vec::new();
        };

        artist_detail.top_tracks.into_iter().filter(|t| t.uri != track_uri).collect()
    }
}

pub(super) async fn fetch_shows_batch(session: &Session, uris: Vec<SpotifyUri>) -> Vec<PodcastShow> {
    let mut resolved = std::collections::HashMap::with_capacity(uris.len());
    for chunk in uris.chunks(30) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::SHOW_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();
        if entity_request.is_empty() {
            continue;
        }
        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };
        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
            for ext in res.extended_metadata {
                for data in ext.extension_data {
                    let entity_uri = data.entity_uri;
                    if let Some(any) = data.extension_data.into_option() {
                        if let Ok(proto) = ProtoShow::parse_from_bytes(&any.value) {
                            if let Ok(show) = MetaShow::try_from(&proto) {
                                let uri_str = if !entity_uri.is_empty() {
                                    entity_uri
                                } else {
                                    show.id.to_uri().unwrap_or_default()
                                };
                                let id_str =
                                    uri_str.rsplit(':').next().unwrap_or(&uri_str).to_string();
                                let image_url = show
                                    .covers
                                    .iter()
                                    .min_by_key(|img| img.width)
                                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                                if !uri_str.is_empty() {
                                    resolved.insert(
                                        uri_str.clone(),
                                        PodcastShow {
                                            id: id_str,
                                            uri: uri_str,
                                            name: show.name,
                                            publisher: show.publisher,
                                            description: show.description,
                                            total_episodes: show.episodes.len() as u32,
                                            image_url,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(uris.len());
    for uri in uris {
        if let Ok(key) = uri.to_uri() {
            if let Some(s) = resolved.get(&key) {
                out.push(s.clone());
            }
        }
    }
    out
}

pub(super) async fn fetch_episodes_batch(session: &Session, uris: Vec<SpotifyUri>) -> Vec<PodcastEpisode> {
    let mut resolved = std::collections::HashMap::with_capacity(uris.len());
    for chunk in uris.chunks(30) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::EPISODE_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();
        if entity_request.is_empty() {
            continue;
        }
        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };
        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
            for ext in res.extended_metadata {
                for data in ext.extension_data {
                    let entity_uri = data.entity_uri;
                    if let Some(any) = data.extension_data.into_option() {
                        if let Ok(proto) = ProtoEpisode::parse_from_bytes(&any.value) {
                            if let Ok(ep) = MetaEpisode::try_from(&proto) {
                                let uri_str = if !entity_uri.is_empty() {
                                    entity_uri
                                } else {
                                    ep.id.to_uri().unwrap_or_default()
                                };
                                let id_str =
                                    uri_str.rsplit(':').next().unwrap_or(&uri_str).to_string();
                                let image_url = ep
                                    .covers
                                    .iter()
                                    .min_by_key(|img| img.width)
                                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                                let dt = ep.publish_time.as_utc();
                                let release_date =
                                    format!("{:04}-{:02}-{:02}", dt.year(), u8::from(dt.month()), dt.day());
                                if !uri_str.is_empty() {
                                    resolved.insert(
                                        uri_str.clone(),
                                        PodcastEpisode {
                                            id: id_str,
                                            uri: uri_str,
                                            name: ep.name,
                                            description: ep.description,
                                            release_date,
                                            duration_ms: ep.duration.max(0) as u64,
                                            image_url,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(uris.len());
    for uri in uris {
        if let Ok(key) = uri.to_uri() {
            if let Some(ep) = resolved.get(&key) {
                out.push(ep.clone());
            }
        }
    }
    out
}

/// The date as far as Spotify knows it: "2026-05-03", "2026-05" or "2026".
pub(super) fn known_release_date(album: &ProtoAlbum) -> String {
    let date = &album.date;
    if date.year() <= 0 {
        return String::new();
    }
    let mut out = format!("{:04}", date.year());
    if date.month() > 0 {
        out += &format!("-{:02}", date.month());
        if date.day() > 0 {
            out += &format!("-{:02}", date.day());
        }
    }
    out
}

pub(super) async fn fetch_album_summaries_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Vec<AlbumSummary> {
    if uris.is_empty() {
        return Vec::new();
    }

    let mut resolved = std::collections::HashMap::with_capacity(uris.len());
    for chunk in uris.chunks(30) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::ALBUM_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();

        if entity_request.is_empty() {
            continue;
        }

        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };

        if let Ok(res) = session.spclient().get_extended_metadata(req).await {
            for ext in res.extended_metadata {
                for data in ext.extension_data {
                    let entity_uri = data.entity_uri;
                    if let Some(any) = data.extension_data.into_option() {
                        if let Ok(proto) = ProtoAlbum::parse_from_bytes(&any.value) {
                            if let Ok(album) = MetaAlbum::try_from(&proto) {
                                let uri_str = if !entity_uri.is_empty() {
                                    entity_uri
                                } else {
                                    album.id.to_uri().unwrap_or_default()
                                };
                                let id_str =
                                    uri_str.rsplit(':').next().unwrap_or(&uri_str).to_string();
                                let image_url = album
                                    .covers
                                    .iter()
                                    .max_by_key(|img| img.width)
                                    .or_else(|| album.cover_group.iter().max_by_key(|img| img.width))
                                    .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                                let artists =
                                    album.artists.iter().map(|a| a.name.clone()).collect();
                                let release_date = known_release_date(&proto);
                                if !uri_str.is_empty() {
                                    resolved.insert(
                                        uri_str.clone(),
                                        AlbumSummary {
                                            id: id_str,
                                            uri: uri_str,
                                            name: album.name,
                                            artists,
                                            release_date,
                                            image_url,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut ordered = Vec::with_capacity(uris.len());
    for uri in uris {
        if let Ok(key) = uri.to_uri() {
            if let Some(a) = resolved.get(&key) {
                ordered.push(a.clone());
            }
        }
    }
    ordered
}

/// Ultra-fast batched track metadata fetcher using Spotify's `extended-metadata` endpoint.
/// Resolves 50 tracks in ONE single protobuf HTTP request (~100ms, zero burst-drop!).
pub(super) async fn fetch_meta_tracks_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Result<Vec<MetaTrack>, String> {
    if uris.is_empty() {
        return Ok(Vec::new());
    }

    let mut resolved_map: std::collections::HashMap<String, MetaTrack> =
        std::collections::HashMap::with_capacity(uris.len());
    let mut batch_successes = 0usize;
    let mut last_batch_error: Option<String> = None;

    // Fetch in batches of 50 URIs per single HTTP request.
    for chunk in uris.chunks(50) {
        let entity_request: Vec<EntityRequest> = chunk
            .iter()
            .filter_map(|u| {
                Some(EntityRequest {
                    entity_uri: u.to_uri().ok()?,
                    query: vec![ExtensionQuery {
                        extension_kind: EnumOrUnknown::new(ExtensionKind::TRACK_V4),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            })
            .collect();

        if entity_request.is_empty() {
            continue;
        }

        let req = BatchedEntityRequest {
            entity_request,
            ..Default::default()
        };

        match session.spclient().get_extended_metadata(req).await {
            Ok(res) => {
                batch_successes += 1;
                for ext in res.extended_metadata {
                    for data in ext.extension_data {
                        let entity_uri = data.entity_uri;
                        if let Some(any) = data.extension_data.into_option() {
                            if let Ok(proto_track) = ProtoTrack::parse_from_bytes(&any.value) {
                                if let Ok(meta) = MetaTrack::try_from(&proto_track) {
                                    let key = if !entity_uri.is_empty() {
                                        entity_uri
                                    } else {
                                        meta.id.to_uri().unwrap_or_default()
                                    };
                                    if !key.is_empty() {
                                        resolved_map.insert(key, meta);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                last_batch_error = Some(e.to_string());
            }
        }
    }

    if batch_successes == 0 {
        if let Some(err) = last_batch_error {
            return Err(format!("Parça bilgileri alınamadı: {err}"));
        }
    }

    // Preserve exact playlist/collection ordering (including duplicate tracks);
    // fall back individually only for rare missing entries, stopping early on consecutive errors.
    let mut ordered = Vec::with_capacity(uris.len());
    let mut consecutive_fallback_errors = 0usize;
    for uri in uris {
        let Ok(key) = uri.to_uri() else { continue };
        if let Some(track) = resolved_map.get(&key) {
            ordered.push(track.clone());
        } else if consecutive_fallback_errors < 3 {
            match MetaTrack::get(session, &uri).await {
                Ok(track) => {
                    consecutive_fallback_errors = 0;
                    resolved_map.insert(key, track.clone());
                    ordered.push(track);
                }
                Err(_) => {
                    consecutive_fallback_errors += 1;
                }
            }
        }
    }
    Ok(ordered)
}

pub(super) async fn resolve_tracks_batch(
    session: &Session,
    uris: Vec<SpotifyUri>,
) -> Result<Vec<TrackItem>, String> {
    let raw = fetch_meta_tracks_batch(session, uris).await?;
    Ok(raw.into_iter().map(meta_track_to_item).collect())
}

pub(super) fn normalize_spotify_image_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return Some(trimmed.to_string());
    }
    if let Some(id) = trimmed.strip_prefix("spotify:image:") {
        return Some(format!("https://i.scdn.co/image/{id}"));
    }
    if let Some(id) = trimmed.strip_prefix("spotify:mosaic:") {
        return Some(format!("https://mosaic.scdn.co/300/{id}"));
    }
    None
}

pub(super) fn meta_track_to_item(track: MetaTrack) -> TrackItem {
    let uri = track.id.to_uri().unwrap_or_default();
    let id = uri
        .rsplit(':')
        .next()
        .unwrap_or(&uri)
        .to_string();

    let (artists, artist_uris): (Vec<String>, Vec<String>) = if !track.artists_with_role.is_empty()
    {
        (
            track
                .artists_with_role
                .iter()
                .map(|a| a.name.clone())
                .collect(),
            track
                .artists_with_role
                .iter()
                .filter_map(|a| a.id.to_uri().ok())
                .collect(),
        )
    } else {
        (
            track.artists.iter().map(|a| a.name.clone()).collect(),
            track
                .artists
                .iter()
                .filter_map(|a| a.id.to_uri().ok())
                .collect(),
        )
    };

    let album_uri = track.album.id.to_uri().ok();
    let album_image_url = track
        .album
        .covers
        .iter()
        .max_by_key(|img| img.width)
        .or_else(|| track.album.cover_group.iter().max_by_key(|img| img.width))
        .map(|img| format!("https://i.scdn.co/image/{}", img.id));

    TrackItem {
        id,
        uri,
        name: track.name,
        artists,
        artist_uris,
        album_name: track.album.name,
        album_uri,
        album_image_url,
        duration_ms: track.duration.max(0) as u64,
        explicit: track.is_explicit,
        added_by: None,
        added_by_id: None,
        added_at: None,
    }
}

pub(super) fn audio_item_to_track_item(item: &AudioItem) -> TrackItem {
    let id = item
        .uri
        .rsplit(':')
        .next()
        .unwrap_or(&item.uri)
        .to_string();

    let (artists, artist_uris, album_name) = match &item.unique_fields {
        UniqueFields::Track {
            artists,
            album,
            album_artists,
            ..
        } => {
            let names: Vec<String> = if !artists.is_empty() {
                artists.iter().map(|a| a.name.clone()).collect()
            } else {
                album_artists.clone()
            };
            let uris: Vec<String> = artists.iter().filter_map(|a| a.id.to_uri().ok()).collect();
            (names, uris, album.clone())
        }
        UniqueFields::Episode { show_name, .. } => {
            (vec![show_name.clone()], Vec::new(), show_name.clone())
        }
        UniqueFields::Local { artists, album, .. } => (
            artists.clone().into_iter().collect(),
            Vec::new(),
            album.clone().unwrap_or_default(),
        ),
    };

    let album_image_url = item
        .covers
        .iter()
        .max_by_key(|c| c.width)
        .map(|c| c.url.clone());

    TrackItem {
        id,
        uri: item.uri.clone(),
        name: item.name.clone(),
        artists,
        artist_uris,
        album_name,
        album_uri: None,
        album_image_url,
        duration_ms: u64::from(item.duration_ms),
        explicit: item.is_explicit,
        added_by: None,
        added_by_id: None,
        added_at: None,
    }
}
