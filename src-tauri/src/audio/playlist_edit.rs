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
use serde::Deserialize;

pub(super) struct Contents {
    endpoint: String,
    revision: Option<Vec<u8>>,
    pub(super) uris: Vec<String>,
    /// In Unix milliseconds, 0 when Spotify does not know.
    pub(super) added_at: Vec<i64>,
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Contents {
    pub(super) fn revision_text(&self) -> String {
        self.revision.as_deref().map(hex).unwrap_or_default()
    }
}

/// The song may be in the list more than once. The one nearest to where it was shown is meant.
fn place_of(uris: &[String], uri: &str, shown_at: usize) -> Result<usize, String> {
    (0..uris.len())
        .filter(|&i| uris[i] == uri)
        .min_by_key(|&i| i.abs_diff(shown_at))
        .ok_or_else(|| "Şarkı artık bu listede değil. Listeyi yenile.".to_string())
}

/// A song and the row it is shown at, or the place it should get.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SongAt {
    pub uri: String,
    pub at: usize,
}

/// The places of the songs in the order of the list. Each song gets a place of its own, also when
/// the same one was picked twice.
fn places_of(uris: &[String], songs: &[SongAt]) -> Result<Vec<usize>, String> {
    let mut left = uris.to_vec();
    let mut places = Vec::with_capacity(songs.len());
    for song in songs {
        let place = place_of(&left, &song.uri, song.at)?;
        left[place].clear();
        places.push(place);
    }
    places.sort_unstable();
    Ok(places)
}

pub(super) fn move_op(from: usize, to: usize) -> Op {
    Op {
        kind: Some(OpKind::MOV.into()),
        mov: MessageField::some(Mov {
            from_index: Some(from as i32),
            length: Some(1),
            to_index: Some(to as i32),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Moves the songs together next to `target`: behind it when they go down, else before it. Each
/// step counts the places as the one before it left them, and its new place before the song is
/// taken out.
fn move_ops(uris: &[String], songs: &[SongAt], target: &SongAt, down: bool) -> Result<Vec<Op>, String> {
    let places = places_of(uris, songs)?;
    let target = place_of(uris, &target.uri, target.at)?;
    let mut gap = if down { target + 1 } else { target };
    let mut order: Vec<usize> = (0..uris.len()).collect();
    let mut ops = Vec::new();
    for place in places {
        let from = order.iter().position(|&p| p == place).unwrap_or(place);
        if from != gap && from + 1 != gap {
            ops.push(move_op(from, gap));
        }
        let song = order.remove(from);
        let to = if from < gap { gap - 1 } else { gap };
        order.insert(to, song);
        gap = to + 1;
    }
    Ok(ops)
}

/// From the last one up, so that no place changes before its turn.
pub(super) fn remove_ops(places: &[usize]) -> Vec<Op> {
    let remove = |&place: &usize| Op {
        kind: Some(OpKind::REM.into()),
        rem: MessageField::some(Rem {
            from_index: Some(place as i32),
            length: Some(1),
            ..Default::default()
        }),
        ..Default::default()
    };
    places.iter().rev().map(remove).collect()
}

pub(super) fn add_op(uris: &[String], place: Option<usize>) -> Op {
    let attributes = ItemAttributes {
        timestamp: Some(chrono::Utc::now().timestamp_millis()),
        ..Default::default()
    };
    let item = |uri: &String| Item {
        uri: Some(uri.clone()),
        attributes: MessageField::some(attributes.clone()),
        ..Default::default()
    };
    Op {
        kind: Some(OpKind::ADD.into()),
        add: MessageField::some(Add {
            from_index: place.map(|p| p as i32),
            add_last: place.is_none().then_some(true),
            items: uris.iter().map(item).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl LocalAudioEngine {
    pub(super) async fn playlist_contents(&self, playlist_id: &str) -> Result<Contents, String> {
        let id = SpotifyId::from_base62(playlist_id).map_err(|e| e.to_string())?;
        let endpoint = format!("/playlist/v2/playlist/{}", id.to_base62().map_err(|e| e.to_string())?);
        self.contents_of(endpoint, "").await
    }

    /// The revision alone.
    pub(super) async fn playlist_head(&self, playlist_id: &str) -> Result<Vec<u8>, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let id = SpotifyId::from_base62(playlist_id).map_err(|e| e.to_string())?;
        let id = id.to_base62().map_err(|e| e.to_string())?;
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &format!("/playlist/v2/playlist/{id}?from=0&length=1"), None, None)
            .await
            .map_err(|e| e.to_string())?;
        let head = SelectedListContent::parse_from_bytes(&bytes).map_err(|e| e.to_string())?;
        head.revision.ok_or_else(|| "Liste okunamadı".to_string())
    }

    pub(super) async fn contents_of(&self, endpoint: String, query: &str) -> Result<Contents, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let mut contents =
            Contents { endpoint, revision: None, uris: Vec::new(), added_at: Vec::new() };
        loop {
            let path = format!("{}?{query}from={}&length=500", contents.endpoint, contents.uris.len());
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
            contents.added_at.extend(page.contents.items.iter().map(|item| item.attributes.timestamp()));
            if contents.uris.len() == before || contents.uris.len() >= total {
                return Ok(contents);
            }
        }
    }

    pub(super) async fn change_playlist(&self, contents: Contents, ops: Vec<Op>) -> Result<(), String> {
        if ops.is_empty() {
            return Ok(());
        }
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let changes = ListChanges {
            base_revision: contents.revision,
            deltas: vec![Delta { ops, ..Default::default() }],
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

    /// Returns which of the songs were added. Without `allow_repeat` those already in the list are
    /// left out.
    pub async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        tracks: Vec<String>,
        allow_repeat: bool,
    ) -> Result<Vec<String>, String> {
        let contents = self.playlist_contents(playlist_id).await?;
        let mut added: Vec<String> = Vec::with_capacity(tracks.len());
        for uri in tracks {
            if allow_repeat || !(contents.uris.contains(&uri) || added.contains(&uri)) {
                added.push(uri);
            }
        }
        if !added.is_empty() {
            self.change_playlist(contents, vec![add_op(&added, None)]).await?;
        }
        Ok(added)
    }

    /// Makes these the songs of the list, in one step, so that it is never seen half done.
    pub async fn replace_playlist_tracks(&self, playlist_id: &str, uris: Vec<String>) -> Result<(), String> {
        let contents = self.playlist_contents(playlist_id).await?;
        if contents.uris == uris {
            return Ok(());
        }
        let places: Vec<usize> = (0..contents.uris.len()).collect();
        let mut ops = remove_ops(&places);
        ops.push(add_op(&uris, None));
        self.change_playlist(contents, ops).await
    }

    /// Puts songs back to where they were, which `remove_playlist_tracks` told.
    pub async fn put_back_playlist_tracks(
        &self,
        playlist_id: &str,
        mut songs: Vec<SongAt>,
    ) -> Result<(), String> {
        let contents = self.playlist_contents(playlist_id).await?;
        songs.sort_by_key(|song| song.at);
        let len = contents.uris.len();
        let ops = songs
            .iter()
            .enumerate()
            .map(|(before, song)| add_op(std::slice::from_ref(&song.uri), Some(song.at.min(len + before))))
            .collect();
        self.change_playlist(contents, ops).await
    }

    /// Returns the places the songs had, from the top of the list down.
    pub async fn remove_playlist_tracks(
        &self,
        playlist_id: &str,
        songs: &[SongAt],
    ) -> Result<Vec<usize>, String> {
        let contents = self.playlist_contents(playlist_id).await?;
        let places = places_of(&contents.uris, songs)?;
        self.change_playlist(contents, remove_ops(&places)).await?;
        Ok(places)
    }

    pub async fn move_playlist_tracks(
        &self,
        playlist_id: &str,
        songs: &[SongAt],
        target: &SongAt,
        down: bool,
    ) -> Result<(), String> {
        let contents = self.playlist_contents(playlist_id).await?;
        let ops = move_ops(&contents.uris, songs, target, down)?;
        self.change_playlist(contents, ops).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &str) -> Vec<String> {
        names.chars().map(|c| c.to_string()).collect()
    }

    /// "a0 c2" are the song a shown at 0 and the song c shown at 2.
    fn songs(text: &str) -> Vec<SongAt> {
        text.split(' ')
            .map(|s| SongAt { uri: s[..1].to_string(), at: s[1..].parse().unwrap() })
            .collect()
    }

    /// What Spotify does with these changes.
    fn apply(names: &str, ops: &[Op]) -> String {
        let mut uris = list(names);
        for op in ops {
            if op.mov.is_some() {
                let (from, to) = (op.mov.from_index() as usize, op.mov.to_index() as usize);
                let item = uris.remove(from);
                uris.insert(if to > from { to - 1 } else { to }, item);
            } else if op.rem.is_some() {
                uris.remove(op.rem.from_index() as usize);
            } else {
                let at = if op.add.add_last() { uris.len() } else { op.add.from_index() as usize };
                for (i, item) in op.add.items.iter().enumerate() {
                    uris.insert(at + i, item.uri().to_string());
                }
            }
        }
        uris.concat()
    }

    fn moved(names: &str, picked: &str, target: &str, down: bool) -> String {
        apply(names, &move_ops(&list(names), &songs(picked), &songs(target)[0], down).unwrap())
    }

    #[test]
    fn moves_down_up_and_by_one() {
        assert_eq!(moved("abcd", "a0", "c2", true), "bcad");
        assert_eq!(moved("abcd", "a0", "b1", true), "bacd");
        assert_eq!(moved("abcd", "d3", "b1", false), "adbc");
    }

    #[test]
    fn items_that_are_not_shown_do_not_shift_the_move() {
        // "x" stands for episodes and local files. Shown is a b c d.
        assert_eq!(moved("xaxbcd", "b1", "d3", true), "xaxcdb");
        assert_eq!(moved("xaxbcd", "d3", "a0", false), "xdaxbc");
    }

    #[test]
    fn several_songs_move_together_and_keep_their_order() {
        assert_eq!(moved("abcdef", "a0 c2", "e4", true), "bdeacf");
        assert_eq!(moved("abcdef", "f5 d3", "b1", false), "adfbce");
        assert_eq!(moved("abcdef", "b1 e4", "c2", true), "acbedf");
        assert_eq!(moved("abcdef", "b1 c2", "d3", false), "abcdef");
        assert_eq!(moved("axaxa", "a0 a2", "x3", true), "xxaaa");
    }

    #[test]
    fn removes_the_repeats_that_were_pointed_at_and_puts_them_back() {
        let uris = list("abab");
        assert_eq!(places_of(&uris, &songs("a2")).unwrap(), [2]);
        assert_eq!(places_of(&uris, &songs("a0")).unwrap(), [0]);
        assert_eq!(places_of(&uris, &songs("a2 a2")).unwrap(), [0, 2]);
        assert!(places_of(&uris, &songs("z0")).is_err());

        let places = places_of(&list("abcabc"), &songs("c5 a0 b1")).unwrap();
        assert_eq!(apply("abcabc", &remove_ops(&places)), "cab");
        let back = [("a", 0), ("b", 1), ("c", 5)].map(|(uri, at)| add_op(&list(uri), Some(at)));
        assert_eq!(apply("cab", &back), "abcabc");
        assert_eq!(apply("ab", &[add_op(&list("cd"), None)]), "abcd");
    }
}
