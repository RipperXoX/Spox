//! Extras module: LRCLIB synced lyrics, Discord Rich Presence, & lightweight Rust album-cover tint.

pub mod discord;

use crate::cache::CacheStore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const LRCLIB_GET_URL: &str = "https://lrclib.net/api/get";
const LYRICS_TTL_SECS: i64 = 7 * 24 * 3600;
const TINT_TTL_SECS: i64 = 30 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub found: bool,
    pub instrumental: bool,
    pub synced: Vec<LyricLine>,
    pub plain: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverTint {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibResponse {
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

pub async fn fetch_lyrics(
    http: &Client,
    cache: &Arc<CacheStore>,
    track_name: &str,
    artist_name: &str,
    album_name: &str,
    duration_ms: u64,
) -> Result<LyricsResult, String> {
    let duration_secs = duration_ms / 1000;
    let cache_key = format!(
        "lyrics:{}:{}:{}",
        artist_name.trim().to_lowercase(),
        track_name.trim().to_lowercase(),
        duration_secs
    );

    if let Ok(Some(cached)) = cache.get_cached_json::<LyricsResult>(&cache_key) {
        return Ok(cached);
    }

    let resp = http
        .get(LRCLIB_GET_URL)
        .query(&[
            ("track_name", track_name),
            ("artist_name", artist_name),
            ("album_name", album_name),
            ("duration", &duration_secs.to_string()),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if resp.status().as_u16() == 404 {
        let empty = LyricsResult {
            found: false,
            instrumental: false,
            synced: Vec::new(),
            plain: None,
        };
        let _ = cache.set_cached_json(&cache_key, &empty, 3600);
        return Ok(empty);
    }

    if !resp.status().is_success() {
        return Err(format!("LRCLIB yanıt hatası: {}", resp.status()));
    }

    let raw: LrcLibResponse = resp.json().await.map_err(|e| e.to_string())?;
    let synced = raw
        .synced_lyrics
        .as_deref()
        .map(parse_lrc_lines)
        .unwrap_or_default();

    let result = LyricsResult {
        found: raw.instrumental || !synced.is_empty() || raw.plain_lyrics.is_some(),
        instrumental: raw.instrumental,
        synced,
        plain: raw.plain_lyrics,
    };

    let _ = cache.set_cached_json(&cache_key, &result, LYRICS_TTL_SECS);
    Ok(result)
}

/// Parses standard LRC `[mm:ss.xx] text` (including multi-timestamp chorus lines) into sorted millisecond timestamps.
pub fn parse_lrc_lines(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(close_idx) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close_idx];
            if let Some(time_ms) = parse_lrc_timestamp(tag) {
                timestamps.push(time_ms);
                rest = rest[close_idx + 1..].trim_start();
            } else {
                break;
            }
        }
        if !timestamps.is_empty() {
            let text = rest.trim();
            for time_ms in timestamps {
                lines.push(LyricLine {
                    time_ms,
                    text: text.to_string(),
                });
            }
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (min_str, rest) = tag.split_once(':')?;
    let mins: u64 = min_str.parse().ok()?;
    let (sec_str, frac_str) = match rest.split_once('.') {
        Some((s, f)) => (s, f),
        None => (rest, "0"),
    };
    if !frac_str.is_ascii() {
        return None;
    }
    let secs: u64 = sec_str.parse().ok()?;
    let frac_ms: u64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<u64>().ok()? * 100,
        2 => frac_str.parse::<u64>().ok()? * 10,
        _ => frac_str.get(..3)?.parse::<u64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

/// Extracts a soft, muted ambient tint from a small album cover thumbnail (zero JS canvas cost).
pub async fn extract_cover_tint(
    http: &Client,
    cache: &Arc<CacheStore>,
    image_url: &str,
) -> Result<CoverTint, String> {
    let cache_key = format!("cover_tint:{image_url}");
    if let Ok(Some(cached)) = cache.get_cached_json::<CoverTint>(&cache_key) {
        return Ok(cached);
    }

    let (bytes, _) = cache
        .get_or_fetch_cover(http, image_url)
        .await
        .map_err(|e| e.to_string())?;

    let tint = tokio::task::spawn_blocking(move || compute_muted_tint(&bytes))
        .await
        .map_err(|e| e.to_string())??;

    let _ = cache.set_cached_json(&cache_key, &tint, TINT_TTL_SECS);
    Ok(tint)
}

fn compute_muted_tint(bytes: &[u8]) -> Result<CoverTint, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .thumbnail(24, 24)
        .to_rgb8();

    let mut r_acc: u64 = 0;
    let mut g_acc: u64 = 0;
    let mut b_acc: u64 = 0;
    let mut weight_acc: u64 = 0;

    for px in img.pixels() {
        let [r, g, b] = px.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = u64::from(max - min);
        let lum = (u64::from(r) * 299 + u64::from(g) * 587 + u64::from(b) * 114) / 1000;
        // Skip near-black and washed-out white pixels; gently prefer mildly chromatic regions.
        if !(24..=230).contains(&lum) {
            continue;
        }
        let weight = 1 + sat / 16;
        r_acc += u64::from(r) * weight;
        g_acc += u64::from(g) * weight;
        b_acc += u64::from(b) * weight;
        weight_acc += weight;
    }

    if weight_acc == 0 {
        return Ok(CoverTint {
            r: 120,
            g: 130,
            b: 145,
        });
    }

    let avg_r = (r_acc / weight_acc) as f32;
    let avg_g = (g_acc / weight_acc) as f32;
    let avg_b = (b_acc / weight_acc) as f32;

    // Soften / desaturate slightly toward neutral gray so UI always stays calm and refined.
    let gray = avg_r * 0.299 + avg_g * 0.587 + avg_b * 0.114;
    let blend = 0.65;
    let soft_r = (avg_r * blend + gray * (1.0 - blend)).clamp(45.0, 210.0) as u8;
    let soft_g = (avg_g * blend + gray * (1.0 - blend)).clamp(45.0, 210.0) as u8;
    let soft_b = (avg_b * blend + gray * (1.0 - blend)).clamp(45.0, 210.0) as u8;

    Ok(CoverTint {
        r: soft_r,
        g: soft_g,
        b: soft_b,
    })
}
