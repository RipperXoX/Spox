//! The playlists of the user: reading them, making one, and taking one in or out.

use super::{LocalAudioEngine, normalize_spotify_image_url, resolve_tracks_batch};
use super::ask::{access_token, SPCLIENT};
use crate::spotify::{PagedTracks, PlaylistSummary};
use futures_util::StreamExt;
use librespot_core::SpotifyUri;
use librespot_core::spotify_id::SpotifyId;
use librespot_metadata::{Metadata, Playlist as MetaPlaylist, Track as MetaTrack};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

impl LocalAudioEngine {
    /// Fetches the user's playlists via internal SpClient rootlist + Playlist metadata (zero 429).
    pub async fn fetch_spclient_playlists(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PlaylistSummary>, String> {
        let session = self.open_session().await?;

        // Fetch rootlist pages advancing past folder markers (`start-group` / `end-group`)
        // and accepting both `spotify:playlist:{id}` and legacy `spotify:user:{user}:playlist:{id}`.
        let target_end = offset.saturating_add(limit);
        let mut collected_uris: Vec<SpotifyUri> = Vec::with_capacity(limit);
        let mut seen_uris = std::collections::HashSet::new();
        let mut raw_offset = 0usize;
        let chunk_size = 100usize;
        for _ in 0..10 {
            let raw = session
                .spclient()
                .get_rootlist(raw_offset, Some(chunk_size))
                .await
                .map_err(|e| e.to_string())?;
            let rootlist =
                SelectedListContent::parse_from_bytes(&raw).map_err(|e| e.to_string())?;
            let items = &rootlist.contents.items;
            for item in items {
                let uri_str = item.uri();
                if let Ok(parsed) = SpotifyUri::from_uri(uri_str) {
                    if matches!(parsed, SpotifyUri::Playlist { .. }) {
                        if let Ok(canon) = parsed.to_uri() {
                            if seen_uris.insert(canon) {
                                collected_uris.push(parsed);
                            }
                        }
                    }
                }
            }
            let truncated = rootlist.contents.truncated();
            if collected_uris.len() >= target_end || !truncated || items.is_empty() {
                break;
            }
            raw_offset = raw_offset.saturating_add(items.len());
        }

        let uris: Vec<SpotifyUri> = collected_uris
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect();

        let sem = Arc::new(Semaphore::new(6));
        let mut handles = Vec::with_capacity(uris.len());

        for uri in uris {
            let sess = session.clone();
            let permit_sem = Arc::clone(&sem);
            handles.push(tokio::spawn(async move {
                let _permit = permit_sem.acquire().await.ok()?;
                let pl = match MetaPlaylist::get(&sess, &uri).await {
                    Ok(pl) => pl,
                    // Without a second try the playlist would be missing from the library.
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        MetaPlaylist::get(&sess, &uri).await.ok()?
                    }
                };
                let track_sample: Vec<SpotifyUri> = pl
                    .tracks()
                    .filter(|u| matches!(u, SpotifyUri::Track { .. }))
                    .take(8)
                    .cloned()
                    .collect();

                let mut summary = meta_playlist_to_summary(pl);

                // If the playlist has no custom cover image, synthesize a 2x2 mosaic from its first 4 unique track covers.
                if summary.image_url.is_none() && !track_sample.is_empty() {
                    let mut mosaic = Vec::with_capacity(4);
                    for track_uri in track_sample {
                        if mosaic.len() >= 4 {
                            break;
                        }
                        if let Ok(track) = MetaTrack::get(&sess, &track_uri).await {
                            let cover = track
                                .album
                                .covers
                                .iter()
                                .max_by_key(|img| img.width)
                                .or_else(|| track.album.cover_group.iter().max_by_key(|img| img.width))
                                .map(|img| format!("https://i.scdn.co/image/{}", img.id));
                            if let Some(url) = cover {
                                if !mosaic.contains(&url) {
                                    mosaic.push(url);
                                }
                            }
                        }
                    }
                    if mosaic.len() == 1 {
                        summary.image_url = mosaic.pop();
                    } else if mosaic.len() >= 2 {
                        summary.mosaic_urls = mosaic;
                    }
                }

                Some(summary)
            }));
        }

        let mut playlists = Vec::new();
        for handle in handles {
            if let Ok(Some(summary)) = handle.await {
                playlists.push(summary);
            }
        }

        Ok(playlists)
    }

    /// Fetches tracks of a playlist with real server-side pagination (handles >100 tracks, zero 429).
    pub async fn fetch_spclient_playlist_tracks(
        &self,
        playlist_id: &str,
        limit: usize,
        offset: usize,
    ) -> Result<PagedTracks, String> {
        let session = self.open_session().await?;

        let clean_id = playlist_id.rsplit(':').next().unwrap_or(playlist_id);
        let spotify_id = SpotifyId::from_base62(clean_id).map_err(|e| e.to_string())?;
        let base62 = spotify_id.to_base62().map_err(|e| e.to_string())?;
        let clamped_limit = limit.clamp(1, 100);

        let endpoint = format!("/playlist/v2/playlist/{base62}?from={offset}&length={clamped_limit}");
        let raw = session
            .spclient()
            .request(&http::Method::GET, &endpoint, None, None)
            .await
            .map_err(|e| e.to_string())?;

        let pl = SelectedListContent::parse_from_bytes(&raw).map_err(|e| e.to_string())?;
        let raw_items_len = pl.contents.items.len();
        let total = (pl.length().max(0) as usize).max(offset.saturating_add(raw_items_len));
        let truncated = pl.contents.truncated();

        let mut added_by_map: HashMap<String, String> = HashMap::new();
        let mut page_uris: Vec<SpotifyUri> = Vec::with_capacity(pl.contents.items.len());
        // A song can be in the list twice, so these are taken in the order of the list.
        let mut added_at: HashMap<String, std::collections::VecDeque<i64>> = HashMap::new();
        for item in &pl.contents.items {
            if let Ok(u) = SpotifyUri::from_uri(item.uri()) {
                if matches!(u, SpotifyUri::Track { .. }) {
                    let added_by = item.attributes.added_by().trim();
                    if let Ok(canon) = u.to_uri() {
                        added_at.entry(canon.clone()).or_default().push_back(item.attributes.timestamp());
                        if !added_by.is_empty() {
                            added_by_map.entry(canon).or_insert_with(|| added_by.to_string());
                        }
                    }
                    page_uris.push(u);
                }
            }
        }

        // Show who added a song by name instead of by account id.
        let unique_users: std::collections::HashSet<String> =
            added_by_map.values().cloned().collect();
        let display_names: HashMap<String, String> = futures_util::stream::iter(unique_users)
            .map(|username| {
                let session = session.clone();
                async move {
                    let name = self.display_name(&session, &username).await?;
                    Some((username, name))
                }
            })
            .buffer_unordered(6)
            .filter_map(|named| async move { named })
            .collect()
            .await;

        let mut items = resolve_tracks_batch(&session, page_uris).await?;
        for t in &mut items {
            t.added_at = added_at
                .get_mut(&t.uri)
                .and_then(std::collections::VecDeque::pop_front)
                .filter(|&at| at > 0);
            if let Some(who) = added_by_map.get(&t.uri) {
                let resolved = display_names
                    .get(who)
                    .cloned()
                    .unwrap_or_else(|| who.clone());
                t.added_by = Some(resolved);
                t.added_by_id = Some(who.clone());
            }
        }
        let has_more = truncated || offset.saturating_add(raw_items_len) < total;

        Ok(PagedTracks {
            items,
            total,
            offset,
            has_more,
            next_offset: offset + raw_items_len,
        })
    }

    /// Adds or removes (follows / unfollows / deletes) a playlist from the user's rootlist
    /// via zero-429 SpClient `playlist4`.
    pub async fn spclient_set_playlist_followed(
        &self,
        playlist_id: &str,
        follow: bool,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Add, Delta, Item, ItemAttributes, ListChanges, Op, Rem,
        };

        let session = self.open_session().await?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let clean_id = playlist_id.rsplit(':').next().unwrap_or(playlist_id);
        let playlist_uri = format!("spotify:playlist:{clean_id}");

        let token = access_token(&session).await?;

        let mut root_item = Item::new();
        root_item.uri = Some(playlist_uri);
        if follow {
            let mut item_attrs = ItemAttributes::new();
            item_attrs.timestamp = Some(chrono::Utc::now().timestamp_millis());
            root_item.attributes = protobuf::MessageField::some(item_attrs);
        }

        let mut root_op = Op::new();
        if follow {
            let mut add = Add::new();
            add.add_first = Some(true);
            add.items.push(root_item);
            root_op.kind = Some(OpKind::ADD.into());
            root_op.add = protobuf::MessageField::some(add);
        } else {
            let mut rem = Rem::new();
            rem.items.push(root_item);
            rem.items_as_key = Some(true);
            root_op.kind = Some(OpKind::REM.into());
            root_op.rem = protobuf::MessageField::some(rem);
        }

        let mut root_delta = Delta::new();
        root_delta.ops.push(root_op);

        let mut root_changes = ListChanges::new();
        root_changes.deltas.push(root_delta);
        root_changes.want_resulting_revisions = Some(false);
        root_changes.want_sync_result = Some(false);

        let root_base =
            format!("{SPCLIENT}/playlist/v2/user/{username}/rootlist");
        if let Ok(rev_resp) = self
            .http
            .get(format!("{root_base}?from=0&length=0"))
            .bearer_auth(&token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        root_changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = root_changes.write_to_bytes().map_err(|e| e.to_string())?;
        let resp = self
            .http
            .post(format!("{root_base}/changes"))
            .bearer_auth(&token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient rootlist update {st}: {txt}"));
        }
        Ok(())
    }

    /// Creates a new Spotify playlist via zero-rate-limit SpClient `playlist4` protobuf
    /// (`POST /playlist/v2/playlist` + `POST /playlist/v2/user/{username}/rootlist/changes`).
    pub async fn spclient_create_playlist(
        &self,
        name: &str,
        description: &str,
    ) -> Result<PlaylistSummary, String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Add, CreateListReply, Delta, Item, ItemAttributes, ListAttributes,
            ListAttributesPartialState, ListChanges, Op, UpdateListAttributes,
        };
        use protobuf::Message as _;

        let session = self.open_session().await?;
        let username = session.username();
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let token = access_token(&session).await?;

        let mut attrs = ListAttributes::new();
        attrs.name = Some(name.to_string());
        if !description.is_empty() {
            attrs.description = Some(description.to_string());
        }
        let mut partial = ListAttributesPartialState::new();
        partial.values = protobuf::MessageField::some(attrs);
        let mut upd = UpdateListAttributes::new();
        upd.new_attributes = protobuf::MessageField::some(partial);

        let mut op = Op::new();
        op.kind = Some(OpKind::UPDATE_LIST_ATTRIBUTES.into());
        op.update_list_attributes = protobuf::MessageField::some(upd);

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let client = &self.http;
        let resp = client
            .post(format!("{SPCLIENT}/playlist/v2/playlist"))
            .bearer_auth(&token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient create_playlist {st}: {txt}"));
        }

        let reply_bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        let reply = CreateListReply::parse_from_bytes(&reply_bytes).map_err(|e| e.to_string())?;
        let playlist_uri = reply
            .uri
            .filter(|u| !u.is_empty())
            .ok_or_else(|| "Oluşturulan çalma listesi URI alınamadı".to_string())?;
        let playlist_id = playlist_uri
            .rsplit(':')
            .next()
            .unwrap_or(&playlist_uri)
            .to_string();

        // Attach the new playlist to the user's rootlist so it appears in their library immediately.
        let mut root_item = Item::new();
        root_item.uri = Some(playlist_uri.clone());
        let mut item_attrs = ItemAttributes::new();
        item_attrs.timestamp = Some(chrono::Utc::now().timestamp_millis());
        root_item.attributes = protobuf::MessageField::some(item_attrs);

        let mut add = Add::new();
        add.add_first = Some(true);
        add.items.push(root_item);

        let mut root_op = Op::new();
        root_op.kind = Some(OpKind::ADD.into());
        root_op.add = protobuf::MessageField::some(add);

        let mut root_delta = Delta::new();
        root_delta.ops.push(root_op);

        let mut root_changes = ListChanges::new();
        root_changes.deltas.push(root_delta);
        root_changes.want_resulting_revisions = Some(false);
        root_changes.want_sync_result = Some(false);

        if let Ok(root_body) = root_changes.write_to_bytes() {
            let root_base =
                format!("{SPCLIENT}/playlist/v2/user/{username}/rootlist");
            if let Ok(rev_resp) = client
                .get(format!("{root_base}?from=0&length=0"))
                .bearer_auth(&token)
                .header("Accept", "application/x-protobuf")
                .send()
                .await
            {
                if let Ok(rev_bytes) = rev_resp.bytes().await {
                    if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                        if let Some(rev) = sel.revision {
                            root_changes.base_revision = Some(rev);
                        }
                    }
                }
            }
            let final_root_body = root_changes.write_to_bytes().unwrap_or(root_body);
            let root_url = format!("{root_base}/changes");
            let _ = client
                .post(&root_url)
                .bearer_auth(&token)
                .header("Content-Type", "application/x-protobuf")
                .header("Accept", "application/x-protobuf")
                .body(final_root_body)
                .send()
                .await;
        }

        self.give_name(&playlist_id, name, description).await;

        Ok(PlaylistSummary {
            id: playlist_id,
            uri: playlist_uri,
            name: name.to_string(),
            description: description.to_string(),
            image_url: None,
            mosaic_urls: Vec::new(),
            track_count: 0,
            owner_name: username,
            collaborative: false,
        })
    }

    /// Spotify can make a list without taking over its name, and it would then stand in every app
    /// without one. So the name is read back, and written the way a later change is when it is missing.
    async fn give_name(&self, playlist_id: &str, name: &str, description: &str) {
        for wait in [0, 700, 2000] {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            match self.name_on_spotify(playlist_id).await {
                Ok(there) if there == name => return,
                Ok(_) => log::info!("a new playlist has no name yet"),
                Err(e) => log::warn!("name of a new playlist: {e}"),
            }
            if let Err(e) = self.spclient_update_playlist_details(playlist_id, name, description).await {
                log::warn!("could not name a new playlist: {e}");
            }
        }
    }

    async fn name_on_spotify(&self, playlist_id: &str) -> Result<String, String> {
        let session = self.open_session().await?;
        let endpoint = format!("/playlist/v2/playlist/{playlist_id}?from=0&length=0");
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &endpoint, None, None)
            .await
            .map_err(|e| e.to_string())?;
        let list = SelectedListContent::parse_from_bytes(&bytes).map_err(|e| e.to_string())?;
        Ok(list.attributes.name().to_string())
    }

    /// Toggles collaborative (katkıya açık) mode on a playlist via zero-429 SpClient `playlist4`.
    pub async fn spclient_set_playlist_collaborative(
        &self,
        playlist_id: &str,
        collaborative: bool,
    ) -> Result<(), String> {
        use librespot_protocol::playlist4_external::{
            op::Kind as OpKind, Delta, ListAttributes, ListAttributesPartialState, ListChanges, Op,
            UpdateListAttributes,
        };
        use protobuf::Message as _;

        let session = self.open_session().await?;
        let token = access_token(&session).await?;

        let mut attrs = ListAttributes::new();
        attrs.collaborative = Some(collaborative);

        let mut partial = ListAttributesPartialState::new();
        partial.values = protobuf::MessageField::some(attrs);

        let mut upd = UpdateListAttributes::new();
        upd.new_attributes = protobuf::MessageField::some(partial);

        let mut op = Op::new();
        op.kind = Some(OpKind::UPDATE_LIST_ATTRIBUTES.into());
        op.update_list_attributes = protobuf::MessageField::some(upd);

        let mut delta = Delta::new();
        delta.ops.push(op);

        let mut changes = ListChanges::new();
        changes.deltas.push(delta);
        changes.want_resulting_revisions = Some(false);
        changes.want_sync_result = Some(false);

        let client = &self.http;
        let pl_base = format!("{SPCLIENT}/playlist/v2/playlist/{playlist_id}");
        if let Ok(rev_resp) = client
            .get(format!("{pl_base}?from=0&length=0"))
            .bearer_auth(&token)
            .header("Accept", "application/x-protobuf")
            .send()
            .await
        {
            if let Ok(rev_bytes) = rev_resp.bytes().await {
                if let Ok(sel) = SelectedListContent::parse_from_bytes(&rev_bytes) {
                    if let Some(rev) = sel.revision {
                        changes.base_revision = Some(rev);
                    }
                }
            }
        }

        let body = changes.write_to_bytes().map_err(|e| e.to_string())?;
        let url = format!("{pl_base}/changes");
        let resp = client
            .post(&url)
            .bearer_auth(&token)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("SpClient set_collaborative {st}: {txt}"));
        }
        Ok(())
    }
}

pub(super) fn meta_playlist_to_summary(pl: MetaPlaylist) -> PlaylistSummary {
    let (id_str, owner_name) = match &pl.id {
        SpotifyUri::Playlist { id, user } => (
            id.to_base62().unwrap_or_default(),
            user.clone().unwrap_or_else(|| "Spotify".to_string()),
        ),
        _ => (String::new(), "Spotify".to_string()),
    };

    let uri = pl.id.to_uri().unwrap_or_else(|_| format!("spotify:playlist:{id_str}"));

    let image_url = pl
        .attributes
        .picture_sizes
        .first()
        .and_then(|p| normalize_spotify_image_url(&p.url))
        .or_else(|| {
            pl.attributes
                .format_attributes
                .get("image_url")
                .and_then(|u| normalize_spotify_image_url(u))
        })
        .or_else(|| {
            if pl.attributes.picture.is_empty() {
                None
            } else {
                let hex: String = pl
                    .attributes
                    .picture
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                Some(format!("https://i.scdn.co/image/{hex}"))
            }
        });

    PlaylistSummary {
        id: id_str,
        uri,
        name: pl.attributes.name,
        description: pl.attributes.description,
        owner_name,
        track_count: pl.length.max(0) as u32,
        image_url,
        mosaic_urls: Vec::new(),
        collaborative: pl.attributes.is_collaborative,
    }
}
