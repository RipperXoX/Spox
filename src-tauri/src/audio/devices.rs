//! The devices of the user, what plays on them, and telling them what to do.

use super::{
    AudioError, LOCAL_DEVICE_NAME, LocalAudioEngine, meta_track_to_item,
    normalize_spotify_image_url, resolve_tracks_batch,
};
use super::ask::{access_token, SPCLIENT};
use super::links::playlist_address;
use crate::spotify::{SpotifyDevice, TrackItem};
use librespot_core::SpotifyUri;
use librespot_metadata::{Metadata, Track as MetaTrack};
use serde_json::{json, Value};

fn active_device(cluster: &Value) -> Option<&str> {
    cluster.get("active_device_id")?.as_str().filter(|id| !id.is_empty())
}

fn read_device(id: &str, device: &Value, is_active: bool) -> SpotifyDevice {
    let text = |key: &str| device.get(key).and_then(Value::as_str);
    let raw_type = text("device_type").unwrap_or("COMPUTER");
    let device_type = match raw_type.to_ascii_uppercase().as_str() {
        "SMARTPHONE" | "PHONE" => crate::i18n::tr("Telefon"),
        "TABLET" => "Tablet",
        "COMPUTER" => crate::i18n::tr("Bilgisayar"),
        "SPEAKER" | "CAST_AUDIO" => crate::i18n::tr("Hoparlör"),
        "TV" | "CAST_VIDEO" => "TV",
        "GAME_CONSOLE" => crate::i18n::tr("Konsol"),
        _ => raw_type,
    };
    let volume = device.get("volume").and_then(Value::as_u64);
    SpotifyDevice {
        id: Some(id.to_string()),
        name: text("name").unwrap_or(crate::i18n::tr("Spotify Cihazı")).to_string(),
        device_type: device_type.to_string(),
        is_active,
        volume_percent: volume.map(|volume| ((volume * 100) / 65535).min(100) as u8),
    }
}

/// The songs to play, named after the list they are from or else after the first of them.
fn songs_context(uris: &[String], songs_from: Option<&str>) -> Value {
    let tracks: Vec<Value> = uris.iter().map(|uri| json!({ "uri": uri })).collect();
    let name = songs_from.filter(|_| uris.len() > 1).unwrap_or(&uris[0]);
    json!({ "uri": name, "pages": [{ "tracks": tracks }] })
}

impl LocalAudioEngine {
    /// Transfers active Spotify Connect playback (from phone or main Spotify app) directly to Spox.
    pub async fn transfer_here(&self) -> Result<(), AudioError> {
        let guard = self.runtime.read().await;
        let rt = guard.as_ref().ok_or(AudioError::NotRunning)?;
        rt.spirc
            .transfer(None)
            .map_err(|e| AudioError::ControlFailed(e.to_string()))
    }

    /// Fetches all active Spotify Connect devices (Phone, PC Spotify, Web Player, TV, etc.)
    /// via zero-429 internal SpClient `connect-state/v1/cluster`.
    pub async fn fetch_spclient_devices(&self) -> Result<Vec<SpotifyDevice>, String> {
        let session = self.open_session().await?;
        let json = self.cluster().await?;
        let active_id = json
            .get("active_device_id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let our_id = session.device_id();

        let mut out = Vec::new();
        if let Some(devices_obj) = json.get("devices").and_then(|v| v.as_object()) {
            for (dev_id, dev) in devices_obj {
                if dev_id == our_id {
                    continue;
                }
                let device = read_device(dev_id, dev, dev_id == active_id);
                if !device.name.eq_ignore_ascii_case(LOCAL_DEVICE_NAME) {
                    out.push(device);
                }
            }
        }
        out.sort_by(|a, b| b.is_active.cmp(&a.is_active).then_with(|| a.name.cmp(&b.name)));
        Ok(out)
    }

    /// Transfers active Spotify Connect playback to another device via zero-429 SpClient.
    pub async fn spclient_transfer_playback(
        &self,
        target_device_id: &str,
        play: bool,
    ) -> Result<(), String> {
        let session = self.open_session().await?;
        let token = access_token(&session).await?;
        let client = &self.http;

        // Resolve the currently active Connect device ID from cluster so transfer works
        // even when another device (e.g. Web SDK or phone) was previously active.
        let mut from_id = session.device_id().to_string();
        if let Some(active) = self.cluster().await.ok().as_ref().and_then(active_device) {
            from_id = active.to_string();
        }

        let url = format!(
            "{SPCLIENT}/connect-state/v1/connect/transfer/from/{from_id}/to/{target_device_id}"
        );
        let body = json!({
            "transfer_options": {
                "restore_paused": if play { "resume" } else { "pause" }
            }
        });
        let resp = client
            .post(&url)
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if resp.status().is_success() {
            return Ok(());
        }
        // Retry once with minimal payload (some mobile Spotify Connect clients reject restore_paused).
        let retry = client
            .post(&url)
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&json!({ "transfer_options": {} }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !retry.status().is_success() {
            return Err(format!("connect-state transfer {}", retry.status()));
        }
        Ok(())
    }

    /// Sends playback control commands (pause/resume/next/prev/seek/volume/shuffle/repeat)
    /// to any active or specified Spotify Connect device via zero-429 SpClient.
    pub async fn spclient_device_command(
        &self,
        target_device_id: Option<&str>,
        action: &str,
        value: Option<u64>,
    ) -> Result<(), String> {
        let session = self.open_session().await?;
        let token = access_token(&session).await?;
        let from_id = session.device_id();
        let client = &self.http;

        let target_id = if let Some(tid) = target_device_id.filter(|s| !s.is_empty()) {
            tid.to_string()
        } else {
            active_device(&self.cluster().await?)
                .ok_or_else(|| "Aktif Spotify Connect cihazı bulunamadı".to_string())?
                .to_string()
        };

        if action == "volume" {
            let pct = value.unwrap_or(70).min(100);
            let vol_u16 = ((pct * 65535) / 100).min(65535) as u32;
            let url = format!(
                "{SPCLIENT}/connect-state/v1/connect/volume/from/{from_id}/to/{target_id}"
            );
            let resp = client
                .put(&url)
                .bearer_auth(&token)
                .header("Accept", "application/json")
                .json(&json!({ "volume": vol_u16 }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("connect-state volume {}", resp.status()));
            }
            return Ok(());
        }

        let command = match action {
            "pause" => json!({ "endpoint": "pause" }),
            "resume" => json!({ "endpoint": "resume" }),
            "next" => json!({ "endpoint": "skip_next" }),
            "prev" => json!({ "endpoint": "skip_prev" }),
            "seek" => json!({
                "endpoint": "seek_to",
                "value": value.unwrap_or(0)
            }),
            "shuffle_on" => json!({ "endpoint": "set_shuffling_context", "value": true }),
            "shuffle_off" => json!({ "endpoint": "set_shuffling_context", "value": false }),
            "repeat_off" => json!({ "endpoint": "set_options", "repeating_context": false, "repeating_track": false }),
            "repeat_context" => json!({ "endpoint": "set_options", "repeating_context": true, "repeating_track": false }),
            "repeat_track" => json!({ "endpoint": "set_options", "repeating_context": false, "repeating_track": true }),
            other => return Err(format!("Desteklenmeyen komut: {other}")),
        };

        self.send_player_command(&target_id, command)
            .await
            .map_err(|e| format!("{action}: {e}"))
    }

    /// Tells a device what to do. That may be Spox itself. A guest of a Jam tells all of its players.
    pub(super) async fn send_player_command(
        &self,
        device: &str,
        mut command: Value,
    ) -> Result<(), String> {
        if let Some(jam) = self.jam_for(&command) {
            return self.tell_jam(&jam, command).await;
        }
        let session = self.open_session().await?;
        let token = access_token(&session).await?;
        // librespot, and so Spox, ignores a command without this part.
        let command_id = format!("{:032x}", rand::random::<u128>());
        command["logging_params"] = json!({ "command_id": command_id });
        let resp = self
            .http
            .post(format!(
                "{SPCLIENT}/connect-state/v1/player/command/from/{}/to/{device}",
                session.device_id()
            ))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&json!({ "command": command }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("connect-state cmd {}", resp.status()));
        }
        Ok(())
    }

    /// Reads current Spotify Connect cluster playback state & upcoming queue via zero-429 SpClient.
    pub async fn spclient_get_cluster_playback_and_queue(
        &self,
    ) -> Result<(Option<crate::spotify::PlaybackState>, Vec<TrackItem>), String> {
        let session = self.open_session().await?;
        let json = self.cluster().await?;
        let active_id = json
            .get("active_device_id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if active_id.is_empty() {
            return Ok((None, Vec::new()));
        }

        let device = json
            .get("devices")
            .and_then(|devices| devices.get(active_id))
            .map(|device| read_device(active_id, device, true));

        let ps = match json.get("player_state") {
            Some(v) if v.is_object() => v,
            _ => return Ok((None, Vec::new())),
        };

        // Resolve upcoming queue tracks (up to 15) via zero-429 batched extended metadata.
        let next_uris: Vec<SpotifyUri> = ps
            .get("next_tracks")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.get("uri").and_then(|u| u.as_str()))
                    .filter(|u| u.starts_with("spotify:track:"))
                    .take(15)
                    .filter_map(|u| SpotifyUri::from_uri(u).ok())
                    .collect()
            })
            .unwrap_or_default();
        let queue_items = if next_uris.is_empty() {
            Vec::new()
        } else {
            resolve_tracks_batch(&session, next_uris)
                .await
                .unwrap_or_default()
        };

        let track_obj = match ps.get("track") {
            Some(v) if v.is_object() => v,
            _ => return Ok((None, queue_items)),
        };
        let uri = track_obj
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if uri.is_empty() {
            return Ok((None, queue_items));
        }

        let parse_u64 = |v: Option<&Value>| -> u64 {
            v.and_then(|x| {
                x.as_u64()
                    .or_else(|| x.as_i64().map(|n| n.max(0) as u64))
                    .or_else(|| x.as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .unwrap_or(0)
        };
        let duration_ms = parse_u64(ps.get("duration"));
        let base_pos = parse_u64(ps.get("position_as_of_timestamp"));
        let ts = parse_u64(ps.get("timestamp"));
        let is_paused = ps.get("is_paused").and_then(|v| v.as_bool()).unwrap_or(true);
        let is_playing = ps
            .get("is_playing")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            && !is_paused;
        let progress_ms = if is_playing && ts > 0 {
            let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
            let computed = base_pos.saturating_add(now_ms.saturating_sub(ts));
            if duration_ms > 0 {
                computed.min(duration_ms)
            } else {
                computed
            }
        } else {
            base_pos
        };

        let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
        let meta = track_obj.get("metadata");
        let name = meta
            .and_then(|m| m.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Parça")
            .to_string();
        let artist_name = meta
            .and_then(|m| m.get("artist_name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let artist_uri = meta
            .and_then(|m| m.get("artist_uri"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let album_name = meta
            .and_then(|m| m.get("album_title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let album_uri = meta
            .and_then(|m| m.get("album_uri"))
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let raw_img = meta
            .and_then(|m| {
                m.get("image_xlarge_url")
                    .or_else(|| m.get("image_large_url"))
                    .or_else(|| m.get("image_url"))
            })
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let album_image_url = normalize_spotify_image_url(raw_img);

        let mut track_item = TrackItem {
            id,
            uri: uri.clone(),
            name,
            artists: if artist_name.is_empty() {
                Vec::new()
            } else {
                vec![artist_name]
            },
            artist_uris: if artist_uri.is_empty() {
                Vec::new()
            } else {
                vec![artist_uri]
            },
            album_name,
            album_uri,
            album_image_url,
            duration_ms,
            explicit: false,
            added_by: None,
            added_by_id: None,
            added_at: None,
        };

        if (track_item.name == "Parça"
            || track_item.artists.is_empty()
            || track_item.album_image_url.is_none())
            && uri.starts_with("spotify:track:")
        {
            if let Ok(parsed_uri) = SpotifyUri::from_uri(&uri) {
                if let Ok(meta_track) = MetaTrack::get(&session, &parsed_uri).await {
                    let resolved = meta_track_to_item(meta_track);
                    if track_item.duration_ms == 0 {
                        track_item.duration_ms = resolved.duration_ms;
                    }
                    track_item.name = resolved.name;
                    track_item.artists = resolved.artists;
                    track_item.artist_uris = resolved.artist_uris;
                    track_item.album_name = resolved.album_name;
                    track_item.album_uri = resolved.album_uri;
                    track_item.album_image_url = resolved.album_image_url;
                    track_item.explicit = resolved.explicit;
                }
            }
        }

        Ok((
            Some(crate::spotify::PlaybackState {
                is_playing,
                progress_ms,
                device,
                track: Some(track_item),
            }),
            queue_items,
        ))
    }

    /// Starts playback of a context or track on a specific Spotify Connect device (e.g. Web Playback SDK)
    /// via zero-429 SpClient `connect-state/v1/player/command`.
    /// When `track_uris` are a list in the order the user sorted it, `songs_from` is the address of
    /// that list, for those who see what is playing.
    #[allow(clippy::too_many_arguments)]
    pub async fn spclient_play_on_device(
        &self,
        target_device_id: &str,
        context_uri: Option<&str>,
        track_uris: Option<&[String]>,
        offset_uri: Option<&str>,
        position_ms: Option<u32>,
        songs_from: Option<&str>,
    ) -> Result<(), String> {
        let (context_uri, songs_from) = (context_uri.map(playlist_address), songs_from.map(playlist_address));
        let (context_uri, songs_from) = (context_uri.as_deref(), songs_from.as_deref());
        let picked = offset_uri.or_else(|| track_uris?.first().map(String::as_str));
        self.blocked.starts(context_uri, picked);
        let session = self.open_session().await?;
        let token = access_token(&session).await?;
        let from_id = session.device_id();
        let url = format!(
            "{SPCLIENT}/connect-state/v1/player/command/from/{from_id}/to/{target_device_id}"
        );

        let mut command = if let Some(ctx) = context_uri {
            let mut cmd = json!({
                "endpoint": "play",
                "context": {
                    "uri": ctx,
                    "url": format!("context://{ctx}")
                }
            });
            if let Some(off) = offset_uri {
                cmd["options"] = json!({
                    "skip_to": { "track_uri": off }
                });
            }
            cmd
        } else if let Some(uris) = track_uris.filter(|u| !u.is_empty()) {
            json!({
                "endpoint": "play",
                "context": songs_context(uris, songs_from),
                "options": offset_uri
                    .map_or_else(|| json!({}), |uri| json!({ "skip_to": { "track_uri": uri } }))
            })
        } else {
            json!({ "endpoint": "resume" })
        };
        if let Some(position) = position_ms.filter(|_| command["endpoint"] == "play") {
            command["options"]["seek_to"] = position.into();
        }

        let body = json!({ "command": command });
        let resp = self.http
            .post(&url)
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("connect-state play {st}: {txt}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_songs_keep_their_order_and_name_their_list() {
        let uris = ["spotify:track:b".to_string(), "spotify:track:a".to_string()];
        let context = songs_context(&uris, Some("spotify:playlist:p"));
        assert_eq!(context["uri"], "spotify:playlist:p");
        assert_eq!(
            context["pages"][0]["tracks"],
            json!([{ "uri": "spotify:track:b" }, { "uri": "spotify:track:a" }])
        );
        assert_eq!(songs_context(&uris, None)["uri"], "spotify:track:b");
        assert_eq!(songs_context(&uris[..1], Some("spotify:playlist:p"))["uri"], "spotify:track:b");
    }
}
