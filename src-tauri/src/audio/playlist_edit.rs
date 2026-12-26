//! Songs of a playlist: adding, taking out and moving. Spotify addresses them by their place in
//! the whole list, which also holds episodes and local files that Spox does not show. So the list
//! is read first, and the song is found in it.

use super::LocalAudioEngine;
use librespot_core::spotify_id::SpotifyId;
use librespot_protocol::playlist4_external::{
    op::Kind as OpKind, Add, Delta, Item, ItemAttributes, ListChanges, Mov, Op, Rem,
    SelectedListContent,
};
use protobuf::{Message, MessageField};

struct Contents {
    endpoint: String,
    revision: Option<Vec<u8>>,
    uris: Vec<String>,
}

/// The song may be in the list more than once. The one nearest to where it was shown is meant.
fn place_of(uris: &[String], uri: &str, shown_at: usize) -> Result<usize, String> {
    (0..uris.len())
        .filter(|&i| uris[i] == uri)
        .min_by_key(|&i| i.abs_diff(shown_at))
        .ok_or_else(|| "Şarkı artık bu listede değil. Listeyi yenile.".to_string())
}

/// Moves `uri` to the place of `target`. Spotify counts the new place before the song is taken out,
/// so a song that goes down lands behind the target.
fn move_op(uris: &[String], uri: &str, from: usize, target: &str, to: usize) -> Result<Op, String> {
    let from_place = place_of(uris, uri, from)?;
    let target_place = place_of(uris, target, to)?;
    let to_index = if to > from { target_place + 1 } else { target_place };
    Ok(Op {
        kind: Some(OpKind::MOV.into()),
        mov: MessageField::some(Mov {
            from_index: Some(from_place as i32),
            length: Some(1),
            to_index: Some(to_index as i32),
            ..Default::default()
        }),
        ..Default::default()
    })
}

fn remove_op(uris: &[String], uri: &str, shown_at: usize) -> Result<(Op, usize), String> {
    let place = place_of(uris, uri, shown_at)?;
    let op = Op {
        kind: Some(OpKind::REM.into()),
        rem: MessageField::some(Rem {
            from_index: Some(place as i32),
            length: Some(1),
            ..Default::default()
        }),
        ..Default::default()
    };
    Ok((op, place))
}

fn add_op(uri: &str, place: Option<usize>) -> Op {
    let attributes = ItemAttributes {
        timestamp: Some(chrono::Utc::now().timestamp_millis()),
        ..Default::default()
    };
    let item = Item {
        uri: Some(uri.to_string()),
        attributes: MessageField::some(attributes),
        ..Default::default()
    };
    Op {
        kind: Some(OpKind::ADD.into()),
        add: MessageField::some(Add {
            from_index: place.map(|p| p as i32),
            add_last: place.is_none().then_some(true),
            items: vec![item],
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl LocalAudioEngine {
    async fn playlist_contents(&self, playlist_id: &str) -> Result<Contents, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let id = SpotifyId::from_base62(playlist_id).map_err(|e| e.to_string())?;
        let endpoint = format!("/playlist/v2/playlist/{}", id.to_base62().map_err(|e| e.to_string())?);
        let mut contents = Contents { endpoint, revision: None, uris: Vec::new() };
        loop {
            let path = format!("{}?from={}&length=500", contents.endpoint, contents.uris.len());
            let bytes = session
                .spclient()
                .request(&http::Method::GET, &path, None, None)
                .await
                .map_err(|e| e.to_string())?;
            let page = SelectedListContent::parse_from_bytes(&bytes).map_err(|e| e.to_string())?;
            let total = page.length().max(0) as usize;
            if contents.revision.is_some() && contents.revision != page.revision {
                return Err("Liste bu sırada değişti, yeniden dene.".to_string());
            }
            contents.revision = page.revision.clone();
            let before = contents.uris.len();
            contents.uris.extend(page.contents.items.iter().map(|item| item.uri().to_string()));
            if contents.uris.len() == before || contents.uris.len() >= total {
                return Ok(contents);
            }
        }
    }

    async fn change_playlist(&self, contents: Contents, op: Op) -> Result<(), String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let changes = ListChanges {
            base_revision: contents.revision,
            deltas: vec![Delta { ops: vec![op], ..Default::default() }],
            want_resulting_revisions: Some(false),
            want_sync_result: Some(false),
            ..Default::default()
        };
        session
            .spclient()
            .request_with_protobuf(
                &http::Method::POST,
                &format!("{}/changes", contents.endpoint),
                None,
                &changes,
            )
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Returns false, and changes nothing, when the song is in the list already.
    pub async fn add_playlist_track(
        &self,
        playlist_id: &str,
        track_uri: &str,
        place: Option<usize>,
        allow_repeat: bool,
    ) -> Result<bool, String> {
        let contents = self.playlist_contents(playlist_id).await?;
        if !allow_repeat && contents.uris.iter().any(|uri| uri == track_uri) {
            return Ok(false);
        }
        let place = place.map(|p| p.min(contents.uris.len()));
        self.change_playlist(contents, add_op(track_uri, place)).await?;
        Ok(true)
    }

    /// Returns the place the song had, to put it back there.
    pub async fn remove_playlist_track(
        &self,
        playlist_id: &str,
        track_uri: &str,
        shown_at: usize,
    ) -> Result<usize, String> {
        let contents = self.playlist_contents(playlist_id).await?;
        let (op, place) = remove_op(&contents.uris, track_uri, shown_at)?;
        self.change_playlist(contents, op).await?;
        Ok(place)
    }

    pub async fn move_playlist_track(
        &self,
        playlist_id: &str,
        track_uri: &str,
        from: usize,
        target_uri: &str,
        to: usize,
    ) -> Result<(), String> {
        let contents = self.playlist_contents(playlist_id).await?;
        let op = move_op(&contents.uris, track_uri, from, target_uri, to)?;
        self.change_playlist(contents, op).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &str) -> Vec<String> {
        names.chars().map(|c| c.to_string()).collect()
    }

    /// What Spotify does with a move.
    fn apply(mut uris: Vec<String>, op: &Op) -> String {
        let (from, to) = (op.mov.from_index() as usize, op.mov.to_index() as usize);
        let item = uris.remove(from);
        uris.insert(if to > from { to - 1 } else { to }, item);
        uris.concat()
    }

    #[test]
    fn moves_down_up_and_by_one() {
        let uris = list("abcd");
        assert_eq!(apply(uris.clone(), &move_op(&uris, "a", 0, "c", 2).unwrap()), "bcad");
        assert_eq!(apply(uris.clone(), &move_op(&uris, "a", 0, "b", 1).unwrap()), "bacd");
        assert_eq!(apply(uris.clone(), &move_op(&uris, "d", 3, "b", 1).unwrap()), "adbc");
    }

    #[test]
    fn items_that_are_not_shown_do_not_shift_the_move() {
        // "x" stands for episodes and local files. Shown is a b c d.
        let uris = list("xaxbcd");
        assert_eq!(apply(uris.clone(), &move_op(&uris, "b", 1, "d", 3).unwrap()), "xaxcdb");
        assert_eq!(apply(uris.clone(), &move_op(&uris, "d", 3, "a", 0).unwrap()), "xdaxbc");
    }

    #[test]
    fn removes_the_repeat_that_was_pointed_at() {
        let uris = list("abab");
        assert_eq!(remove_op(&uris, "a", 2).unwrap().1, 2);
        assert_eq!(remove_op(&uris, "a", 0).unwrap().1, 0);
        assert!(remove_op(&uris, "z", 0).is_err());
    }
}
