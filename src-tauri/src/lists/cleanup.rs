//! Finds what is too much in a playlist: the same song twice, other versions of it, and songs that
//! cannot be played. Only looks. The user decides what goes.

use std::collections::HashMap;

use serde::Serialize;
use tauri::State;

use crate::audio::playlist_songs::ListedSong;
use crate::commands::AppState;

const SAME_LENGTH_MS: u64 = 2_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundSong {
    /// Its place in the whole list.
    at: usize,
    #[serde(flatten)]
    song: ListedSong,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    checked: usize,
    /// The same recording, each time with the first one in front.
    repeats: Vec<Vec<FoundSong>>,
    /// Live, remix, remaster and the like of one song.
    versions: Vec<Vec<FoundSong>>,
    unplayable: Vec<FoundSong>,
}

fn plain(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The name without what tells versions apart: "Song (Live)" and "Song - 2011 Remaster" are "song".
fn base_name(name: &str) -> String {
    let mut depth = 0usize;
    let outside: String = name
        .split(" - ")
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|c| match c {
            '(' | '[' => {
                depth += 1;
                false
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect();
    let base = plain(&outside);
    if base.is_empty() { plain(name) } else { base }
}

fn is_same(a: &ListedSong, b: &ListedSong) -> bool {
    let recording = a.isrc.is_some() && a.isrc == b.isrc;
    let named_alike = !a.name.is_empty()
        && plain(&a.name) == plain(&b.name)
        && a.artists.first() == b.artists.first()
        && a.duration_ms.abs_diff(b.duration_ms) <= SAME_LENGTH_MS;
    a.uri == b.uri || recording || named_alike
}

pub fn find(songs: &[ListedSong]) -> Findings {
    let found = |at: usize| FoundSong { at, song: songs[at].clone() };
    // Songs that can be the same at all share one of these, so not each is held against each.
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (at, song) in songs.iter().enumerate() {
        let artist = song.artists.first().map(|a| plain(a)).unwrap_or_default();
        let mut keys = vec![format!("uri:{}", song.uri)];
        keys.extend(song.isrc.as_ref().map(|isrc| format!("isrc:{isrc}")));
        if !song.name.is_empty() {
            keys.push(format!("name:{artist}:{}", plain(&song.name)));
        }
        let cluster = keys
            .iter()
            .filter_map(|key| by_key.get(key))
            .flatten()
            .copied()
            .find(|&c| clusters[c].iter().any(|&other| is_same(&songs[other], song)))
            .unwrap_or_else(|| {
                clusters.push(Vec::new());
                clusters.len() - 1
            });
        clusters[cluster].push(at);
        for key in keys {
            let known = by_key.entry(key).or_default();
            if !known.contains(&cluster) {
                known.push(cluster);
            }
        }
    }

    let mut order: Vec<String> = Vec::new();
    let mut versions: HashMap<String, Vec<usize>> = HashMap::new();
    for cluster in &clusters {
        let song = &songs[cluster[0]];
        let Some(artist) = song.artists.first().filter(|_| !song.name.is_empty()) else { continue };
        let key = format!("{}:{}", plain(artist), base_name(&song.name));
        let group = versions.entry(key.clone()).or_default();
        if group.is_empty() {
            order.push(key);
        }
        group.push(cluster[0]);
    }

    Findings {
        checked: songs.len(),
        repeats: clusters
            .iter()
            .filter(|cluster| cluster.len() > 1)
            .map(|cluster| cluster.iter().map(|&at| found(at)).collect())
            .collect(),
        versions: order
            .iter()
            .map(|key| &versions[key])
            .filter(|group| group.len() > 1)
            .map(|group| group.iter().map(|&at| found(at)).collect())
            .collect(),
        unplayable: (0..songs.len()).filter(|&at| !songs[at].playable).map(found).collect(),
    }
}

#[tauri::command]
pub async fn find_playlist_clutter(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<Findings, String> {
    Ok(find(&state.audio.listed_songs(&playlist_id).await?.songs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(uri: &str, name: &str, artist: &str, seconds: u64) -> ListedSong {
        ListedSong {
            uri: uri.into(),
            name: name.into(),
            artists: vec![artist.into()],
            duration_ms: seconds * 1000,
            playable: true,
            ..ListedSong::default()
        }
    }

    fn places(groups: &[Vec<FoundSong>]) -> Vec<Vec<usize>> {
        groups.iter().map(|group| group.iter().map(|song| song.at).collect()).collect()
    }

    #[test]
    fn finds_the_same_song_under_another_address() {
        let mut single = song("c", "Other name on the single", "A", 300);
        let mut album = song("d", "Song three", "A", 250);
        single.isrc = Some("X1".into());
        album.isrc = Some("X1".into());
        let songs = [
            song("a", "Song", "A", 200),
            song("b", "Song", "A", 201),
            song("a", "Song", "A", 200),
            single,
            album,
            song("e", "Song", "Someone else", 200),
        ];
        let found = find(&songs);
        assert_eq!(places(&found.repeats), [vec![0, 1, 2], vec![3, 4]]);
        assert!(found.versions.is_empty());
        assert_eq!(found.checked, 6);
    }

    #[test]
    fn keeps_versions_apart_from_repeats() {
        let songs = [
            song("a", "Song", "A", 200),
            song("b", "Song (Live)", "A", 260),
            song("c", "Song - 2011 Remaster", "A", 200),
            song("d", "Song - 2011 Remaster", "A", 200),
            song("e", "Another", "A", 200),
        ];
        let found = find(&songs);
        assert_eq!(places(&found.repeats), [vec![2, 3]]);
        assert_eq!(places(&found.versions), [vec![0, 1, 2]]);
    }

    #[test]
    fn a_song_without_a_name_is_only_the_same_as_itself() {
        let mut gone = ListedSong { uri: "x".into(), ..ListedSong::default() };
        gone.playable = false;
        let episode = ListedSong { uri: "spotify:episode:1".into(), playable: true, ..ListedSong::default() };
        let found = find(&[gone, episode]);
        assert!(found.repeats.is_empty() && found.versions.is_empty());
        assert_eq!(found.unplayable.len(), 1);
    }

    #[test]
    fn a_name_that_is_only_brackets_stays() {
        assert_eq!(base_name("(Intro)"), "intro");
        assert_eq!(base_name("Şarkı [Remix] (feat. B)"), "şarkı");
    }
}
