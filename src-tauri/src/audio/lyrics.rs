//! The words of a song as Spotify has them.

use super::{encode_path_segment, LocalAudioEngine};

impl LocalAudioEngine {
    /// Fetches Spotify's own synced lyrics (`color-lyrics/v2/track/{id}`) via internal SpClient.
    pub async fn fetch_spclient_lyrics(
        &self,
        track_id: &str,
    ) -> Option<crate::extras::lyrics::LyricsResult> {
        let session = self.session().await?;
        let clean_id = track_id.rsplit(':').next().unwrap_or(track_id).trim();
        if clean_id.is_empty() {
            return None;
        }
        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::ACCEPT,
            http::HeaderValue::from_static("application/json"),
        );
        headers.insert(
            http::header::HeaderName::from_static("app-platform"),
            http::HeaderValue::from_static("WebPlayer"),
        );
        let path = format!(
            "/color-lyrics/v2/track/{}?format=json&vocalRemoval=false&market=from_token",
            encode_path_segment(clean_id)
        );
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &path, Some(headers), None)
            .await
            .ok()?;
        let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let lyrics_obj = json.get("lyrics")?;
        let sync_type = lyrics_obj
            .get("syncType")
            .and_then(|v| v.as_str())
            .unwrap_or("UNSYNCED");
        let lines_arr = lyrics_obj.get("lines").and_then(|v| v.as_array())?;
        if lines_arr.is_empty() {
            return None;
        }

        if sync_type == "LINE_SYNCED" {
            let synced: Vec<crate::extras::lyrics::LyricLine> = lines_arr
                .iter()
                .filter_map(|line| {
                    let time_ms = line
                        .get("startTimeMs")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| line.get("startTimeMs").and_then(|v| v.as_u64()))?;
                    let text = line
                        .get("words")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    Some(crate::extras::lyrics::LyricLine { time_ms, text, words: Vec::new() })
                })
                .collect();
            if !synced.is_empty() {
                return Some(crate::extras::lyrics::LyricsResult {
                    found: true,
                    instrumental: false,
                    synced,
                    plain: None,
                });
            }
        }

        let plain = lines_arr
            .iter()
            .filter_map(|line| line.get("words").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        if !plain.trim().is_empty() {
            return Some(crate::extras::lyrics::LyricsResult {
                found: true,
                instrumental: false,
                synced: Vec::new(),
                plain: Some(plain),
            });
        }
        None
    }
}
