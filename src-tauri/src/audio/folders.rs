//! Playlist folders made in Spotify's own apps. They are marks between the playlists of the
//! library: `spotify:start-group:<id>:<name>` and `spotify:end-group:<id>`.

use super::playlist_edit::{add_op, move_op, remove_ops, Contents};
use super::LocalAudioEngine;
use librespot_protocol::playlist4_external::{Op, SelectedListContent};
use protobuf::Message;
use serde::Serialize;

const PAGE: usize = 100;
const MAX_PAGES: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyFolder {
    pub id: String,
    pub name: String,
    pub playlist_ids: Vec<String>,
}

/// Names come as in a web form, with `+` for a space.
fn decode_name(raw: &str) -> String {
    url::form_urlencoded::parse(format!("name={raw}").as_bytes())
        .next()
        .map(|(_, name)| name.into_owned())
        .unwrap_or_default()
}

/// A playlist belongs to the innermost folder around it. Folders without playlists are left out.
fn read_folders<'a>(uris: impl IntoIterator<Item = &'a str>) -> Vec<SpotifyFolder> {
    let mut folders: Vec<SpotifyFolder> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for uri in uris {
        if let Some(mark) = uri.strip_prefix("spotify:start-group:") {
            let (id, name) = mark.split_once(':').unwrap_or((mark, ""));
            open.push(folders.len());
            folders.push(SpotifyFolder {
                id: id.to_string(),
                name: decode_name(name),
                playlist_ids: Vec::new(),
            });
        } else if uri.starts_with("spotify:end-group:") {
            open.pop();
        } else if let (Some(&folder), Some((_, id))) = (open.last(), uri.split_once("playlist:")) {
            folders[folder].playlist_ids.push(id.to_string());
        }
    }
    folders.retain(|folder| !folder.playlist_ids.is_empty());
    folders
}

fn starts(uri: &str, id: &str) -> bool {
    uri.strip_prefix("spotify:start-group:")
        .is_some_and(|mark| mark.split(':').next() == Some(id))
}

fn is_playlist(uri: &str, id: &str) -> bool {
    uri.rsplit_once("playlist:").is_some_and(|(_, own)| own == id)
}

/// The library as it is after the changes so far, and the changes that lead there.
struct Plan {
    uris: Vec<String>,
    ops: Vec<Op>,
}

impl Plan {
    fn marks(&self, id: &str) -> Option<(usize, usize)> {
        let start = self.uris.iter().position(|uri| starts(uri, id))?;
        let end = self.uris.iter().position(|uri| *uri == format!("spotify:end-group:{id}"))?;
        (start < end).then_some((start, end))
    }

    fn add(&mut self, uris: &[String], at: usize) {
        self.ops.push(add_op(uris, Some(at)));
        self.uris.splice(at..at, uris.iter().cloned());
    }

    fn remove(&mut self, places: &[usize]) {
        self.ops.extend(remove_ops(places));
        for &place in places.iter().rev() {
            self.uris.remove(place);
        }
    }

    /// `to` is counted before the playlist is taken out.
    fn shift(&mut self, from: usize, to: usize) {
        if from == to || from + 1 == to {
            return;
        }
        self.ops.push(move_op(from, to));
        let uri = self.uris.remove(from);
        self.uris.insert(if from < to { to - 1 } else { to }, uri);
    }

    /// The playlists of the folder itself, without those of folders in it.
    fn inside(&self, id: &str) -> Vec<usize> {
        let mut open: Vec<bool> = Vec::new();
        let mut places = Vec::new();
        for (place, uri) in self.uris.iter().enumerate() {
            if uri.starts_with("spotify:start-group:") {
                open.push(starts(uri, id));
            } else if uri.starts_with("spotify:end-group:") {
                open.pop();
            } else if open.last() == Some(&true) {
                places.push(place);
            }
        }
        places
    }
}

/// What makes the folder in Spotify look like the one in Spox. Playlists are only ever moved. A new
/// folder goes to the top.
fn plan_folder(uris: Vec<String>, id: &str, name: &str, playlists: &[String]) -> Result<Plan, String> {
    let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
    let start_mark = format!("spotify:start-group:{id}:{encoded}");
    let mut plan = Plan { uris, ops: Vec::new() };
    match plan.marks(id) {
        None => plan.add(&[start_mark, format!("spotify:end-group:{id}")], 0),
        Some((start, _)) if plan.uris[start] != start_mark => {
            plan.remove(&[start]);
            plan.add(&[start_mark], start);
        }
        Some(_) => {}
    }
    let broken = || "Spotify'daki klasör okunamadı".to_string();
    let wanted: Vec<&String> =
        playlists.iter().filter(|p| plan.uris.iter().any(|uri| is_playlist(uri, p))).collect();

    // Those taken out of the folder in Spox go right behind it.
    while let Some(place) = plan
        .inside(id)
        .into_iter()
        .find(|&place| !wanted.iter().any(|p| is_playlist(&plan.uris[place], p)))
    {
        let end = plan.marks(id).ok_or_else(broken)?.1;
        plan.shift(place, end + 1);
    }
    let is_right = |plan: &Plan| {
        let inside = plan.inside(id);
        inside.len() == wanted.len()
            && inside.iter().zip(&wanted).all(|(&place, p)| is_playlist(&plan.uris[place], p))
    };
    if !is_right(&plan) {
        for playlist in &wanted {
            let from = plan.uris.iter().position(|uri| is_playlist(uri, playlist)).ok_or_else(broken)?;
            let end = plan.marks(id).ok_or_else(broken)?.1;
            plan.shift(from, end);
        }
    }
    Ok(plan)
}

/// The library without the marks. This must never change.
fn playlists_of(uris: &[String]) -> Vec<&String> {
    let mut playlists: Vec<&String> = uris.iter().filter(|uri| !uri.contains("-group:")).collect();
    playlists.sort();
    playlists
}

impl LocalAudioEngine {
    async fn library(&self) -> Result<Contents, String> {
        let user = self.session().await.ok_or("Yerel oturum aktif değil")?.username();
        let query = "decorate=revision,attributes,length,owner,capabilities,status_code&";
        self.contents_of(format!("/playlist/v2/user/{user}/rootlist"), query).await
    }

    async fn change_library(&self, contents: Contents, plan: Plan) -> Result<(), String> {
        if playlists_of(&contents.uris) != playlists_of(&plan.uris) {
            return Err("Kitaplık değişmeden bırakıldı: klasör planı tutarsız".to_string());
        }
        self.change_playlist(contents, plan.ops).await
    }

    /// Makes the folder in Spotify, or makes it look like this again.
    pub async fn save_folder(&self, id: &str, name: &str, playlists: &[String]) -> Result<(), String> {
        let contents = self.library().await?;
        let plan = plan_folder(contents.uris.clone(), id, name, playlists)?;
        self.change_library(contents, plan).await
    }

    /// Takes the folder away in Spotify. Its playlists stay where they are.
    pub async fn remove_folder(&self, id: &str) -> Result<(), String> {
        let contents = self.library().await?;
        let mut plan = Plan { uris: contents.uris.clone(), ops: Vec::new() };
        if let Some((start, end)) = plan.marks(id) {
            plan.remove(&[start, end]);
        }
        self.change_library(contents, plan).await
    }

    pub async fn playlist_folders(&self) -> Result<Vec<SpotifyFolder>, String> {
        let session = self
            .session()
            .await
            .ok_or_else(|| "Yerel oturum aktif değil".to_string())?;
        let mut uris: Vec<String> = Vec::new();
        for _ in 0..MAX_PAGES {
            let raw = session
                .spclient()
                .get_rootlist(uris.len(), Some(PAGE))
                .await
                .map_err(|e| e.to_string())?;
            let page = SelectedListContent::parse_from_bytes(&raw).map_err(|e| e.to_string())?;
            uris.extend(page.contents.items.iter().map(|item| item.uri().to_string()));
            if !page.contents.truncated() || page.contents.items.is_empty() {
                break;
            }
        }
        Ok(read_folders(uris.iter().map(String::as_str)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "a <1 b >1" is the playlist a and a folder 1 with b in it.
    fn library(text: &str) -> Vec<String> {
        text.split(' ')
            .map(|word| match word.split_at(1) {
                ("<", id) => format!("spotify:start-group:{id}:Ad"),
                (">", id) => format!("spotify:end-group:{id}"),
                _ => format!("spotify:playlist:{word}"),
            })
            .collect()
    }

    fn planned(before: &str, id: &str, playlists: &str) -> String {
        let wanted: Vec<String> = playlists.split_whitespace().map(str::to_string).collect();
        let plan = plan_folder(library(before), id, "Ad", &wanted).unwrap();
        assert_eq!(playlists_of(&library(before)), playlists_of(&plan.uris));
        // What Spotify makes of the changes is what was planned.
        let mut uris = library(before);
        for op in &plan.ops {
            if op.mov.is_some() {
                let (from, to) = (op.mov.from_index() as usize, op.mov.to_index() as usize);
                let uri = uris.remove(from);
                uris.insert(if to > from { to - 1 } else { to }, uri);
            } else if op.rem.is_some() {
                uris.remove(op.rem.from_index() as usize);
            } else {
                let at = op.add.from_index() as usize;
                uris.splice(at..at, op.add.items.iter().map(|item| item.uri().to_string()));
            }
        }
        assert_eq!(uris, plan.uris);
        uris.iter()
            .map(|uri| {
                uri.replace("spotify:start-group:", "<")
                    .replace("spotify:end-group:", ">")
                    .replace("spotify:playlist:", "")
                    .replace(":Ad", "")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn makes_a_new_folder_on_top() {
        assert_eq!(planned("a b c", "1", "c a"), "<1 c a >1 b");
        assert_eq!(planned("a b", "1", ""), "<1 >1 a b");
        // A playlist that is not in the library any more is left out.
        assert_eq!(planned("a b", "1", "gone b"), "<1 b >1 a");
        // It comes out of the folder it was in.
        assert_eq!(planned("<2 a b >2 c", "1", "b c"), "<1 b c >1 <2 a >2");
    }

    #[test]
    fn changes_only_what_is_different_in_a_folder_that_is_there() {
        assert_eq!(planned("x <1 a b >1 c", "1", "a b"), "x <1 a b >1 c");
        assert!(plan_folder(library("x <1 a b >1"), "1", "Ad", &["a".into(), "b".into()]).unwrap().ops.is_empty());
        assert_eq!(planned("x <1 a b >1 c", "1", "a c"), "x <1 a c >1 b");
        assert_eq!(planned("x <1 a b >1 c", "1", "b a"), "x <1 b a >1 c");
        assert_eq!(planned("<1 a <2 b >2 >1 c", "1", "a c"), "<1 <2 b >2 a c >1");
    }

    #[test]
    fn a_new_name_replaces_the_mark_in_its_place() {
        let plan = plan_folder(library("x <1 a >1"), "1", "Spor & Koşu", &["a".into()]).unwrap();
        assert_eq!(plan.ops.len(), 2);
        let folders = read_folders(plan.uris.iter().map(String::as_str));
        assert_eq!((folders[0].name.as_str(), folders[0].id.as_str()), ("Spor & Koşu", "1"));
        assert_eq!(plan.uris[1], "spotify:start-group:1:Spor+%26+Ko%C5%9Fu");
    }

    #[test]
    fn reads_nested_folders() {
        let folders = read_folders([
            "spotify:playlist:a",
            "spotify:start-group:1:Spor+%26+Ko%C5%9Fu",
            "spotify:playlist:b",
            "spotify:start-group:2:Sabah",
            "spotify:user:someone:playlist:c",
            "spotify:end-group:2",
            "spotify:playlist:d",
            "spotify:end-group:1",
            "spotify:start-group:3:Bos",
            "spotify:end-group:3",
            "spotify:playlist:e",
        ]);
        let folder = |id: &str, name: &str, playlists: &[&str]| SpotifyFolder {
            id: id.into(),
            name: name.into(),
            playlist_ids: playlists.iter().map(|p| p.to_string()).collect(),
        };
        assert_eq!(
            folders,
            [folder("1", "Spor & Koşu", &["b", "d"]), folder("2", "Sabah", &["c"])]
        );
    }
}
