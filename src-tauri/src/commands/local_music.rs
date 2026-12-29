//! Music files of the user.

use super::AppState;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMusicFile {
    pub id: String,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub ext: String,
    pub size_bytes: u64,
    pub url: String,
}

pub fn resolve_local_music_folders(state: &AppState) -> Vec<String> {
    if let Ok(Some(raw)) = state
        .cache
        .get_setting(crate::cache::SETTING_LOCAL_MUSIC_FOLDERS)
    {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            return list
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    if let Some(music_dir) = dirs::audio_dir() {
        return vec![music_dir.to_string_lossy().to_string()];
    }
    Vec::new()
}

#[tauri::command]
pub fn get_local_music_folders(state: State<'_, AppState>) -> Vec<String> {
    resolve_local_music_folders(&state)
}

#[tauri::command]
pub fn set_local_music_folders(
    state: State<'_, AppState>,
    folders: Vec<String>,
) -> Result<Vec<String>, String> {
    let cleaned: Vec<String> = folders
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let json = serde_json::to_string(&cleaned).map_err(|e| e.to_string())?;
    state
        .cache
        .set_setting(crate::cache::SETTING_LOCAL_MUSIC_FOLDERS, &json)
        .map_err(|e| e.to_string())?;
    Ok(cleaned)
}

pub(super) fn scan_dir_audio(
    dir: &std::path::Path,
    depth: usize,
    out: &mut Vec<LocalMusicFile>,
    max_files: usize,
) {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    if depth > 3 || out.len() >= max_files {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= max_files {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            scan_dir_audio(&path, depth + 1, out, max_files);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "mp3" | "flac" | "wav" | "ogg" | "m4a") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::tr("Bilinmeyen Parça"))
            .trim()
            .to_string();
        let (artist, title) = if let Some((a, t)) = stem.split_once(" - ") {
            (a.trim().to_string(), t.trim().to_string())
        } else {
            (crate::i18n::tr("Yerel Dosya").to_string(), stem)
        };
        let path_str = path.to_string_lossy().to_string();
        let encoded = URL_SAFE_NO_PAD.encode(path_str.as_bytes());
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        // WebView2 serves custom schemes as `http://<scheme>.localhost`, WebKit as they are.
        let origin = if cfg!(windows) {
            "http://spox-local.localhost"
        } else {
            "spox-local://localhost"
        };
        out.push(LocalMusicFile {
            id: encoded.clone(),
            path: path_str,
            title,
            artist,
            ext: ext.to_uppercase(),
            size_bytes,
            url: format!("{origin}/{encoded}"),
        });
    }
}

#[tauri::command]
pub async fn scan_local_music_files(state: State<'_, AppState>) -> Result<Vec<LocalMusicFile>, String> {
    let folders = resolve_local_music_folders(&state);
    let files = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for folder in folders {
            scan_dir_audio(std::path::Path::new(&folder), 0, &mut out, 500);
        }
        out.sort_by_key(|a| a.title.to_lowercase());
        out
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(files)
}
