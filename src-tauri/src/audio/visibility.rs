//! Whether a playlist shows on the profile. Spotify keeps this with its entry in the library of
//! the owner, not in the playlist.

use super::playlist_edit::Contents;
use super::LocalAudioEngine;
use librespot_protocol::playlist4_external::{
    op::Kind as OpKind, ItemAttributes, ItemAttributesPartialState, Op, SelectedListContent,
    UpdateItemAttributes,
};
use protobuf::{Message, MessageField};

fn show_op(place: usize, public: bool) -> Op {
    let values = ItemAttributes { public: Some(public), ..Default::default() };
    Op {
        kind: Some(OpKind::UPDATE_ITEM_ATTRIBUTES.into()),
        update_item_attributes: MessageField::some(UpdateItemAttributes {
            index: Some(place as i32),
            new_attributes: MessageField::some(ItemAttributesPartialState {
                values: MessageField::some(values),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn place_in(uris: &[String], playlist_id: &str) -> Option<usize> {
    uris.iter().position(|uri| uri.rsplit_once("playlist:").is_some_and(|(_, id)| id == playlist_id))
}

impl LocalAudioEngine {
    pub async fn show_on_profile(&self, playlist_id: &str, public: bool) -> Result<(), String> {
        let library: Contents = self.library().await?;
        let place = place_in(&library.uris, playlist_id).ok_or("Liste kitaplıkta değil")?;
        self.change_playlist(library, vec![show_op(place, public)]).await?;

        // Spotify can accept a change that it then leaves out.
        let session = self.open_session().await?;
        let path = format!(
            "/playlist/v2/user/{}/rootlist?decorate=revision,attributes&from={place}&length=1",
            session.username()
        );
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &path, None, None)
            .await
            .map_err(|e| e.to_string())?;
        let page = SelectedListContent::parse_from_bytes(&bytes).map_err(|e| e.to_string())?;
        let changed = page.contents.items.first().is_some_and(|item| {
            place_in(&[item.uri().to_string()], playlist_id).is_some() && item.attributes.public() == public
        });
        changed.then_some(()).ok_or_else(|| "Spotify değişikliği uygulamadı".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_playlist_between_the_folders() {
        let uris = ["spotify:start-group:1:a", "spotify:user:me:playlist:x", "spotify:playlist:y"].map(String::from);
        assert_eq!(place_in(&uris, "x"), Some(1));
        assert_eq!(place_in(&uris, "y"), Some(2));
        assert_eq!(place_in(&uris, "a"), None);
    }

    #[test]
    fn a_hidden_playlist_is_said_and_not_left_out() {
        let op = Op::parse_from_bytes(&show_op(3, false).write_to_bytes().unwrap()).unwrap();
        assert_eq!(op.update_item_attributes.index(), 3);
        assert_eq!(op.update_item_attributes.new_attributes.values.public, Some(false));
    }
}
