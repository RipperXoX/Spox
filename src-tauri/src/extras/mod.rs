//! Extras module: lyrics, Discord Rich Presence, & lightweight Rust album-cover tint.

pub mod along;
pub mod discord;
pub mod kick;
pub mod lastfm;
pub mod lyrics;
pub mod obs;
pub mod obs_link;
pub mod requests;
pub mod twitch;

use crate::cache::CacheStore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const TINT_TTL_SECS: i64 = 30 * 24 * 3600;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverTint {
    pub r: u8,
    pub g: u8,
    pub b: u8,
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
