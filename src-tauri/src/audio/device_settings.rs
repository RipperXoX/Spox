//! The playback settings Spotify keeps on its servers for each device, as set in the device menu of
//! its own app.

use super::LocalAudioEngine;

impl LocalAudioEngine {
    pub async fn write_device_settings(
        &self,
        http: &reqwest::Client,
        settings: &serde_json::Value,
    ) -> Result<(), String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let failed = |e: librespot_core::Error| e.to_string();
        // Not sent by librespot itself: the service answers 404 to the query that adds.
        let url = format!(
            "{}/playback-settings/spotify.playbacksettings.PlaybackSettingsService/WriteDeviceValue",
            session.spclient().base_url().await.map_err(failed)?
        );
        let login = session.login5().auth_token().await.map_err(failed)?;
        let client_token = session.spclient().client_token().await.map_err(failed)?;
        http.post(url)
            .bearer_auth(&login.access_token)
            .header("client-token", client_token)
            .json(settings)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map(|_| ())
            .map_err(|e| e.without_url().to_string())
    }
}
