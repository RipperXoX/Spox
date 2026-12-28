//! Name, description and cover of a playlist. Setting a cover takes three requests: upload the
//! picture, register it for the playlist, and write the picture id it gets into the playlist.

use super::LocalAudioEngine;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use librespot_core::spotify_id::SpotifyId;
use librespot_protocol::playlist4_external::{
    op::Kind as OpKind, Delta, ListAttributeKind, ListAttributes, ListAttributesPartialState,
    ListChanges, Op, SelectedListContent, UpdateListAttributes,
};
use protobuf::{Message, MessageField};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn attribute_changes(
    values: ListAttributes,
    cleared: Vec<ListAttributeKind>,
    base_revision: Option<Vec<u8>>,
) -> ListChanges {
    let state = ListAttributesPartialState {
        values: MessageField::some(values),
        no_value: cleared.into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let update = UpdateListAttributes {
        new_attributes: MessageField::some(state),
        ..Default::default()
    };
    let op = Op {
        kind: Some(OpKind::UPDATE_LIST_ATTRIBUTES.into()),
        update_list_attributes: MessageField::some(update),
        ..Default::default()
    };
    ListChanges {
        base_revision,
        deltas: vec![Delta { ops: vec![op], ..Default::default() }],
        want_resulting_revisions: Some(false),
        want_sync_result: Some(false),
        ..Default::default()
    }
}

impl LocalAudioEngine {
    async fn change_playlist_attributes(
        &self,
        playlist_id: &str,
        values: ListAttributes,
        cleared: Vec<ListAttributeKind>,
    ) -> Result<(), String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let id = SpotifyId::from_base62(playlist_id).map_err(|e| e.to_string())?;
        let endpoint = format!("/playlist/v2/playlist/{}", id.to_base62().map_err(|e| e.to_string())?);
        let current = session
            .spclient()
            .request(&http::Method::GET, &format!("{endpoint}?from=0&length=0"), None, None)
            .await
            .map_err(|e| e.to_string())?;
        let revision = SelectedListContent::parse_from_bytes(&current)
            .map_err(|e| e.to_string())?
            .revision;
        session
            .spclient()
            .request_with_protobuf(
                &http::Method::POST,
                &format!("{endpoint}/changes"),
                None,
                &attribute_changes(values, cleared, revision),
            )
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub async fn spclient_update_playlist_details(
        &self,
        playlist_id: &str,
        name: &str,
        description: &str,
    ) -> Result<(), String> {
        let mut values = ListAttributes::new();
        values.set_name(name.to_string());
        let mut cleared = Vec::new();
        if description.is_empty() {
            cleared.push(ListAttributeKind::LIST_DESCRIPTION);
        } else {
            values.set_description(description.to_string());
        }
        self.change_playlist_attributes(playlist_id, values, cleared).await
    }

    /// Hands a picture to Spotify and returns the token that puts it to use. `kind` is what the
    /// picture is for: "playlist" or "user-profile".
    pub(super) async fn upload_image(&self, kind: &str, jpeg_bytes: &[u8]) -> Result<String, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let token = session
            .login5()
            .auth_token()
            .await
            .map_err(|e| format!("SpClient token alınamadı: {e}"))?;
        let client_token = session.spclient().client_token().await.map_err(|e| e.to_string())?;

        let uploaded = self
            .http
            .post(format!("https://image-upload.spotify.com/v4/{kind}"))
            .bearer_auth(&token.access_token)
            .header("client-token", client_token)
            .header("Content-Type", "image/jpeg")
            .header("Accept", "application/json")
            .body(jpeg_bytes.to_vec())
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !uploaded.status().is_success() {
            return Err(format!("görsel yüklenemedi ({})", uploaded.status()));
        }
        let uploaded: serde_json::Value = uploaded.json().await.map_err(|e| e.to_string())?;
        uploaded
            .get("uploadToken")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| "uploadToken alınamadı".to_string())
    }

    /// Returns the address of the new cover.
    pub async fn spclient_upload_playlist_cover(
        &self,
        playlist_id: &str,
        jpeg_bytes: &[u8],
    ) -> Result<String, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let upload_token = self.upload_image("playlist", jpeg_bytes).await?;

        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static("application/json;charset=UTF-8"),
        );
        let registered = session
            .spclient()
            .request_as_json(
                &http::Method::POST,
                &format!("/playlist/v2/playlist/{playlist_id}/register-image"),
                Some(headers),
                Some(&serde_json::json!({ "uploadToken": upload_token }).to_string()),
            )
            .await
            .map_err(|e| format!("görsel listeye tanıtılamadı ({e})"))?;
        let registered: serde_json::Value =
            serde_json::from_slice(&registered).map_err(|e| e.to_string())?;
        let picture = registered
            .get("picture")
            .and_then(|v| v.as_str())
            .and_then(|encoded| STANDARD.decode(encoded).ok())
            .filter(|picture| !picture.is_empty())
            .ok_or("Spotify görselin kimliğini vermedi")?;

        let url = format!("https://i.scdn.co/image/{}", hex(&picture));
        let mut values = ListAttributes::new();
        values.set_picture(picture);
        self.change_playlist_attributes(playlist_id, values, Vec::new()).await?;
        Ok(url)
    }

    /// Goes back to the cover Spotify makes from the first songs.
    pub async fn spclient_remove_playlist_cover(&self, playlist_id: &str) -> Result<(), String> {
        self.change_playlist_attributes(
            playlist_id,
            ListAttributes::new(),
            vec![ListAttributeKind::LIST_PICTURE],
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_id_becomes_a_cover_address() {
        assert_eq!(hex(&[0xab, 0x67, 0x70, 0x6c, 0x00]), "ab67706c00");
    }

    #[test]
    fn setting_a_cover_leaves_name_and_description_alone() {
        let mut values = ListAttributes::new();
        values.set_picture(vec![1, 2, 3]);
        let changes = attribute_changes(values, Vec::new(), Some(vec![9]));
        let bytes = changes.write_to_bytes().unwrap();
        let sent = ListChanges::parse_from_bytes(&bytes).unwrap();
        let state = &sent.deltas[0].ops[0].update_list_attributes.new_attributes;
        assert_eq!(state.values.picture(), [1, 2, 3]);
        assert!(!state.values.has_name() && !state.values.has_description());
        assert_eq!(sent.base_revision(), [9]);
    }

    #[test]
    fn removing_a_cover_names_only_the_picture() {
        let changes =
            attribute_changes(ListAttributes::new(), vec![ListAttributeKind::LIST_PICTURE], None);
        let state = &changes.deltas[0].ops[0].update_list_attributes.new_attributes;
        assert_eq!(state.no_value, [ListAttributeKind::LIST_PICTURE.into()]);
    }
}
