//! The photo on the signed-in account's own profile. Setting one takes two requests: upload the
//! picture, then hand the token it gets to the profile.

use super::{encode_path_segment, LocalAudioEngine};

fn profile_image_path(username: &str, upload_token: Option<&str>) -> String {
    let user = encode_path_segment(username);
    match upload_token {
        // Spotify's own app puts the token in as it came.
        Some(token) => format!("/identity/v3/profile-image/{user}/{token}"),
        None => format!("/identity/v3/profile-image/{user}"),
    }
}

impl LocalAudioEngine {
    pub async fn spclient_set_profile_image(&self, jpeg_bytes: &[u8]) -> Result<(), String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let upload_token = self.upload_image("user-profile", jpeg_bytes).await?;
        session
            .spclient()
            .request(
                &http::Method::POST,
                &profile_image_path(&session.username(), Some(&upload_token)),
                None,
                None,
            )
            .await
            .map(|_| ())
            .map_err(|e| format!("fotoğraf profile eklenemedi ({e})"))
    }

    pub async fn spclient_remove_profile_image(&self) -> Result<(), String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        session
            .spclient()
            .request(
                &http::Method::DELETE,
                &profile_image_path(&session.username(), None),
                None,
                None,
            )
            .await
            .map(|_| ())
            .map_err(|e| format!("fotoğraf kaldırılamadı ({e})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_break_the_address() {
        assert_eq!(
            profile_image_path("a b/ç", Some("AbC1_-")),
            "/identity/v3/profile-image/a%20b%2F%C3%A7/AbC1_-"
        );
        assert_eq!(profile_image_path("me", None), "/identity/v3/profile-image/me");
    }
}
