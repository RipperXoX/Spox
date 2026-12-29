//! Copies of the user's playlists. Spox makes one by itself when a list has changed, shows what
//! became different, and brings an old state back as a new list. What is there is never replaced.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::audio::playlist_songs::{ListedPlaylist, ListedSong};
use crate::cache::snapshots::Snapshot;
use crate::commands::AppState;
use crate::spotify::PlaylistSummary;

pub const SETTING_BACKUPS: &str = "playlist_backups";
const FIRST_AFTER: Duration = Duration::from_secs(3 * 60);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Between two lists, so that Spotify is not asked for all of them at once.
const PAUSE: Duration = Duration::from_millis(1_500);
const FORMAT: &str = "spox-playlist";

/// The file. Other programs can read it as well.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportedPlaylist {
    format: String,
    version: u32,
    name: String,
    exported_at: String,
    songs: Vec<ListedSong>,
}

/// A copy and how it differs from the one before.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotView {
    id: i64,
    taken_at: i64,
    count: usize,
    first: bool,
    added: Vec<ListedSong>,
    removed: Vec<ListedSong>,
    /// The songs stayed, their order did not.
    moved: bool,
}

fn difference(before: &[ListedSong], after: &[ListedSong]) -> (Vec<ListedSong>, Vec<ListedSong>, bool) {
    let missing_in = |here: &[ListedSong], there: &[ListedSong]| {
        let mut left: HashMap<&str, usize> = HashMap::new();
        for song in there {
            *left.entry(&song.uri).or_default() += 1;
        }
        let gone = here.iter().filter(|song| match left.get_mut(song.uri.as_str()) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        });
        gone.cloned().collect::<Vec<_>>()
    };
    let added = missing_in(after, before);
    let removed = missing_in(before, after);
    let moved = added.is_empty()
        && removed.is_empty()
        && before.iter().map(|s| &s.uri).ne(after.iter().map(|s| &s.uri));
    (added, removed, moved)
}

/// Newest first, as `snapshots` are.
fn with_changes(snapshots: Vec<Snapshot>) -> Vec<SnapshotView> {
    let view = |i: usize| {
        let now = &snapshots[i];
        let before = snapshots.get(i + 1);
        let (added, removed, moved) =
            before.map_or_else(Default::default, |before| difference(&before.songs, &now.songs));
        SnapshotView {
            id: now.id,
            taken_at: now.taken_at,
            count: now.songs.len(),
            first: before.is_none(),
            added,
            removed,
            moved,
        }
    };
    (0..snapshots.len()).map(view).collect()
}

fn csv_field(text: &str) -> String {
    // A spreadsheet would run a name that begins like a formula.
    let text = if text.starts_with(['=', '+', '-', '@']) { format!("'{text}") } else { text.to_string() };
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn to_csv(songs: &[ListedSong]) -> String {
    // Excel only reads other letters than the English ones with this mark in front.
    let mut csv = String::from("\u{feff}Name,Artists,Album,Duration,Added,Link\r\n");
    for song in songs {
        let seconds = song.duration_ms / 1000;
        let added = song.added_at.and_then(|at| Local.timestamp_millis_opt(at).single());
        let link = match song.uri.strip_prefix("spotify:").and_then(|rest| rest.split_once(':')) {
            Some((kind, id)) if kind != "local" => format!("https://open.spotify.com/{kind}/{id}"),
            _ => song.uri.clone(),
        };
        let fields = [
            song.name.clone(),
            song.artists.join(", "),
            song.album.clone(),
            format!("{}:{:02}", seconds / 60, seconds % 60),
            added.map(|at| at.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            link,
        ];
        csv.push_str(&fields.iter().map(|field| csv_field(field)).collect::<Vec<_>>().join(","));
        csv.push_str("\r\n");
    }
    csv
}

fn to_json(name: &str, songs: Vec<ListedSong>) -> Result<String, String> {
    let playlist = ExportedPlaylist {
        format: FORMAT.to_string(),
        version: 1,
        name: name.to_string(),
        exported_at: Local::now().to_rfc3339(),
        songs,
    };
    serde_json::to_string_pretty(&playlist).map_err(|e| e.to_string())
}

fn from_json(text: &str) -> Result<ExportedPlaylist, String> {
    let read: ExportedPlaylist = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|_| "Bu dosya bir Spox liste yedeği değil.".to_string())?;
    if read.format != FORMAT {
        return Err("Bu dosya bir Spox liste yedeği değil.".to_string());
    }
    Ok(read)
}

fn file_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c })
        .take(80)
        .collect();
    let plain = plain.trim().trim_end_matches('.').trim();
    if plain.is_empty() { crate::i18n::tr("Liste").to_string() } else { plain.to_string() }
}

/// A free name in the download folder.
pub fn new_file(name: &str, ending: &str) -> Result<PathBuf, String> {
    let folder = dirs::download_dir().ok_or("İndirilenler klasörü bulunamadı.")?;
    let name = file_name(name);
    (1..1000)
        .map(|n| if n == 1 { format!("{name}.{ending}") } else { format!("{name} ({n}).{ending}") })
        .map(|file| folder.join(file))
        .find(|path| !path.exists())
        .ok_or_else(|| "Dosya adı bulunamadı.".to_string())
}

/// What a playlist can be made of. Songs that are only on another computer cannot be put in.
fn restorable(songs: &[ListedSong]) -> Vec<String> {
    let kept = |song: &&ListedSong| {
        song.uri.starts_with("spotify:track:") || song.uri.starts_with("spotify:episode:")
    };
    songs.iter().filter(kept).map(|song| song.uri.clone()).collect()
}

impl AppState {
    fn keeps_backups(&self) -> bool {
        self.cache.get_setting(SETTING_BACKUPS).ok().flatten().is_none_or(|v| v != "0")
    }

    /// Takes a copy unless the newest one already is what the list is now.
    async fn back_up(&self, id: &str, name: &str) -> Result<(), String> {
        let revision = self.audio.playlist_revision(id).await?;
        if self.cache.newest_revision(id).as_deref() == Some(&revision) {
            return Ok(());
        }
        let ListedPlaylist { revision, songs } = self.audio.listed_songs(id).await?;
        self.cache.add_snapshot(id, name, &revision, &songs).map_err(|e| e.to_string())
    }

    async fn restore(&self, name: &str, songs: &[ListedSong]) -> Result<RestoredPlaylist, String> {
        let uris = restorable(songs);
        if uris.is_empty() {
            return Err("Yedekte geri yüklenebilecek şarkı yok.".to_string());
        }
        let playlist = crate::commands::playlists::new_playlist(self, name, "", None).await?;
        let skipped = songs.len() - uris.len();
        let mut restored = RestoredPlaylist { playlist, added: uris.len(), skipped, problem: None };
        if let Err((added, problem)) = super::fill(&self.audio, &restored.playlist.id, &uris).await {
            restored.added = added;
            restored.problem = Some(problem);
        }
        restored.playlist.track_count = restored.added as u32;
        Ok(restored)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredPlaylist {
    playlist: PlaylistSummary,
    added: usize,
    /// Files from another computer.
    skipped: usize,
    /// Why not all songs got in.
    problem: Option<String>,
}

/// Looks at the user's own lists now and then for as long as Spox is open.
pub async fn keep_backups(app: AppHandle) {
    tokio::time::sleep(FIRST_AFTER).await;
    loop {
        let state = app.state::<AppState>();
        if state.keeps_backups() && state.audio.wait_until_running(EVERY).await {
            if let Err(e) = back_up_all(&state).await {
                log::warn!("playlist backups: {e}");
            }
        }
        tokio::time::sleep(EVERY).await;
    }
}

async fn back_up_all(state: &AppState) -> Result<(), String> {
    let me = state.audio.session().await.ok_or("Yerel oturum aktif değil")?.username();
    let lists = state.audio.fetch_spclient_playlists(1_000, 0).await?;
    for list in lists.into_iter().filter(|list| list.owner_name == me) {
        if let Err(e) = state.back_up(&list.id, &list.name).await {
            log::warn!("playlist backup: {e}");
        }
        tokio::time::sleep(PAUSE).await;
    }
    Ok(())
}

/// The copies of a list with their changes. Takes one of its state now first.
#[tauri::command]
pub async fn get_playlist_snapshots(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
    fresh: bool,
) -> Result<Vec<SnapshotView>, String> {
    if fresh {
        state.back_up(&playlist_id, &name).await?;
    }
    Ok(with_changes(state.cache.snapshots(&playlist_id).map_err(|e| e.to_string())?))
}

/// Every list with a copy, also those that are gone from Spotify.
#[tauri::command]
pub fn get_backed_up_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<crate::cache::snapshots::BackedUp>, String> {
    state.cache.backed_up().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_playlist_backups_enabled(state: State<'_, AppState>) -> bool {
    state.keeps_backups()
}

#[tauri::command]
pub fn set_playlist_backups_enabled(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    let value = if enabled { "1" } else { "0" };
    state.cache.set_setting(SETTING_BACKUPS, value).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_playlist_snapshot(
    state: State<'_, AppState>,
    snapshot_id: i64,
) -> Result<RestoredPlaylist, String> {
    let snapshot = state
        .cache
        .snapshot(snapshot_id)
        .map_err(|e| e.to_string())?
        .ok_or("Bu yedek artık yok.")?;
    let day = Local.timestamp_opt(snapshot.taken_at, 0).single().unwrap_or_else(Local::now);
    state.restore(&format!("{} ({})", snapshot.name, day.format("%d.%m.%Y")), &snapshot.songs).await
}

#[tauri::command]
pub async fn restore_playlist_file(
    state: State<'_, AppState>,
    text: String,
) -> Result<RestoredPlaylist, String> {
    let file = from_json(&text)?;
    state.restore(&file.name, &file.songs).await
}

/// Writes the list into the download folder and returns the path.
#[tauri::command]
pub async fn export_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
    csv: bool,
) -> Result<String, String> {
    let songs = state.audio.listed_songs(&playlist_id).await?.songs;
    let (text, ending) = if csv { (to_csv(&songs), "csv") } else { (to_json(&name, songs)?, "json") };
    let path = new_file(&name, ending)?;
    std::fs::write(&path, text).map_err(|e| format!("Dosya kaydedilemedi: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

/// Shows a file that Spox has put into the download folder.
#[tauri::command]
pub fn show_downloaded_file(path: String) -> Result<(), String> {
    let folder = dirs::download_dir().ok_or("İndirilenler klasörü bulunamadı.")?;
    let path = PathBuf::from(path);
    if path.parent() != Some(folder.as_path()) || !path.is_file() {
        return Err("Dosya artık İndirilenler klasöründe değil.".to_string());
    }
    let mut command = if cfg!(windows) {
        let mut explorer = std::process::Command::new("explorer.exe");
        explorer.arg("/select,").arg(&path);
        explorer
    } else {
        let mut finder = std::process::Command::new("/usr/bin/open");
        finder.arg("-R").arg(&path);
        finder
    };
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> ListedSong {
        ListedSong {
            uri: format!("spotify:track:{id}"),
            name: format!("Şarkı \"{id}\", canlı"),
            artists: vec!["Bir".into(), "İki".into()],
            album: "=1+1".into(),
            duration_ms: 185_000,
            added_at: Some(1_700_000_000_000),
            ..ListedSong::default()
        }
    }

    fn songs(ids: &str) -> Vec<ListedSong> {
        ids.chars().map(|c| song(&c.to_string())).collect()
    }

    fn ids(songs: &[ListedSong]) -> String {
        songs.iter().filter_map(|s| s.uri.chars().last()).collect()
    }

    #[test]
    fn the_file_brings_back_the_same_songs_in_the_same_order() {
        let list = songs("cabaz");
        let read = from_json(&to_json("Yol: 1", list.clone()).unwrap()).unwrap();
        assert_eq!((read.name.as_str(), &read.songs), ("Yol: 1", &list));
        assert_eq!(restorable(&read.songs).len(), 5);
        assert!(from_json("{}").is_err() && from_json("[1]").is_err());
        assert!(from_json(r#"{"format":"x","version":1,"name":"","exportedAt":"","songs":[]}"#).is_err());
    }

    #[test]
    fn tells_what_became_different() {
        let told = |before: &str, after: &str| {
            let (added, removed, moved) = difference(&songs(before), &songs(after));
            (ids(&added), ids(&removed), moved)
        };
        assert_eq!(told("abc", "abc"), (String::new(), String::new(), false));
        assert_eq!(told("abc", "acb"), (String::new(), String::new(), true));
        assert_eq!(told("abc", "bcd"), ("d".into(), "a".into(), false));
        // One of two went.
        assert_eq!(told("aab", "ab"), (String::new(), "a".into(), false));
    }

    #[test]
    fn a_table_keeps_commas_and_quotes_and_runs_nothing() {
        let csv = to_csv(&songs("a"));
        let row = csv.lines().nth(1).unwrap();
        assert!(row.starts_with("\"Şarkı \"\"a\"\", canlı\",\"Bir, İki\",\"'=1+1\",\"3:05\",\"2023-11-"));
        assert!(row.ends_with("\"https://open.spotify.com/track/a\""));
    }

    #[test]
    fn files_get_a_name_every_system_takes() {
        assert_eq!(file_name("AC/DC: en iyiler?"), "AC DC  en iyiler");
        assert_eq!(file_name("..."), "Liste");
        assert_eq!(file_name("🎧 Yaz"), "🎧 Yaz");
    }

    #[test]
    fn local_files_stay_out_of_a_restored_list() {
        let mut list = songs("a");
        list.push(ListedSong { uri: "spotify:local:x:y:z:1".into(), ..ListedSong::default() });
        assert_eq!(restorable(&list), ["spotify:track:a"]);
    }
}
