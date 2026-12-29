//! The profile of the user and of others.

use super::{encode_path_segment, LocalAudioEngine, normalize_spotify_image_url};
use crate::spotify::{PlaylistSummary, ProfilePerson, SpotifyUser, UserProfileView};
use serde::Deserialize;

impl LocalAudioEngine {
    /// Fetches the signed-in user's profile via internal SpClient (zero Web API rate limits).
    pub async fn fetch_spclient_user(&self) -> Result<SpotifyUser, String> {
        let session = self.open_session().await?;
        let username = session.username();

        #[derive(Deserialize)]
        struct SpProfile {
            name: Option<String>,
            image_url: Option<String>,
        }

        // An error must stay an error: the caller then keeps the name it already knows.
        let bytes = session
            .spclient()
            .get_user_profile(&username, None, None)
            .await
            .map_err(|e| e.to_string())?;
        let profile =
            serde_json::from_slice::<SpProfile>(&bytes).map_err(|e| e.to_string())?;

        Ok(SpotifyUser {
            display_name: profile
                .name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| username.clone()),
            id: username,
            email: None,
            product: Some("premium".to_string()),
            avatar_url: profile.image_url,
        })
    }

    /// Fetches Spotify Desktop's rich User Profile (followers count, following count, followers list,
    /// following list, and public playlists) via zero-rate-limit internal SpClient `user-profile-view/v3`.
    pub async fn fetch_spclient_user_profile(&self) -> Result<UserProfileView, String> {
        self.fetch_spclient_profile_for(None).await
    }

    pub async fn fetch_spclient_profile_for(
        &self,
        target_user: Option<&str>,
    ) -> Result<UserProfileView, String> {
        let session = self.open_session().await?;
        let username = match target_user.and_then(clean_spotify_user_id) {
            Some(u) => u,
            None => session.username(),
        };
        if username.is_empty() {
            return Err("Kullanıcı adı alınamadı".to_string());
        }
        let encoded_user = encode_path_segment(&username);

        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::ACCEPT,
            http::HeaderValue::from_static("application/json"),
        );

        let main_path = format!(
            "/user-profile-view/v3/profile/{encoded_user}?playlist_limit=30&artist_limit=15&episode_limit=0&market=from_token"
        );
        let main_bytes = session
            .spclient()
            .request(&http::Method::GET, &main_path, Some(headers.clone()), None)
            .await
            .map_err(|e| e.to_string())?;
        let main_json: serde_json::Value =
            serde_json::from_slice(&main_bytes).map_err(|e| e.to_string())?;

        let raw_name = main_json
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let has_uri = main_json
            .get("uri")
            .and_then(|v| v.as_str())
            .map(|u| u.starts_with("spotify:user:"))
            .unwrap_or(false);
        let name = raw_name.unwrap_or(&username).to_string();
        let image_url = main_json
            .get("image_url")
            .and_then(|v| v.as_str())
            .and_then(normalize_spotify_image_url);
        let followers_count = main_json
            .get("followers_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let following_count = main_json
            .get("following_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let has_public_playlists = main_json
            .get("public_playlists")
            .and_then(|v| v.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false);

        let is_placeholder_name = raw_name.is_none()
            || name.eq_ignore_ascii_case("Spotify User")
            || name.eq_ignore_ascii_case("Spotify Kullanıcısı");
        if target_user.is_some()
            && (!has_uri
                || (is_placeholder_name
                    && image_url.is_none()
                    && followers_count == 0
                    && following_count == 0
                    && !has_public_playlists))
        {
            return Err(format!("Kullanıcı profili bulunamadı: {username}"));
        }

        let public_playlists: Vec<PlaylistSummary> = main_json
            .get("public_playlists")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| {
                        let uri = p.get("uri")?.as_str()?.to_string();
                        let id = uri.rsplit(':').next().unwrap_or(&uri).to_string();
                        let pl_name = p.get("name")?.as_str()?.to_string();
                        let owner_name = p
                            .get("owner_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&name)
                            .to_string();
                        let img = p
                            .get("image_url")
                            .and_then(|v| v.as_str())
                            .and_then(normalize_spotify_image_url);
                        let followers = p
                            .get("followers_count")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        Some(PlaylistSummary {
                            id,
                            uri,
                            name: pl_name,
                            description: if followers > 0 {
                                crate::i18n::tr_with("{0} takipçi", &[&followers])
                            } else {
                                String::new()
                            },
                            owner_name,
                            track_count: 0,
                            image_url: img,
                            mosaic_urls: Vec::new(),
                            collaborative: false,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let parse_people = |bytes: &[u8]| -> Vec<ProfilePerson> {
            let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) else {
                return Vec::new();
            };
            val.get("profiles")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let uri = p.get("uri")?.as_str()?.to_string();
                            let pname = p.get("name")?.as_str()?.to_string();
                            let pimg = p
                                .get("image_url")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_spotify_image_url);
                            let is_artist = uri.starts_with("spotify:artist:");
                            Some(ProfilePerson {
                                uri,
                                name: pname,
                                image_url: pimg,
                                is_artist,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

        let following_path = format!(
            "/user-profile-view/v3/profile/{encoded_user}/following?market=from_token"
        );
        let followers_path = format!(
            "/user-profile-view/v3/profile/{encoded_user}/followers?market=from_token"
        );

        let (following_res, followers_res) = tokio::join!(
            session
                .spclient()
                .request(&http::Method::GET, &following_path, Some(headers.clone()), None),
            session
                .spclient()
                .request(&http::Method::GET, &followers_path, Some(headers), None),
        );

        let following = following_res
            .map(|b| parse_people(&b))
            .unwrap_or_default();
        let followers = followers_res
            .map(|b| parse_people(&b))
            .unwrap_or_default();

        Ok(UserProfileView {
            name,
            image_url,
            followers_count: followers_count.max(followers.len() as u64),
            following_count: following_count.max(following.len() as u64),
            public_playlists,
            followers,
            following,
        })
    }
}

pub(crate) fn clean_spotify_user_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let id = if let Some(rest) = trimmed.strip_prefix("spotify:user:") {
        rest.trim()
    } else if let Some(idx) = trimmed.find("open.spotify.com/user/") {
        let after = &trimmed[idx + "open.spotify.com/user/".len()..];
        after.split(&['?', '/', '#'][..]).next().unwrap_or("").trim()
    } else {
        trimmed
    };
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}
