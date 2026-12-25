//! Keeps downloaded songs safe from librespot's cache.
//!
//! librespot deletes a cached file when it reaches the size limit, and also when Spotify refuses
//! the key for it. Downloads therefore have a second hard link next to the cache, which takes no
//! extra space. A link is named `<file id>.<track id>`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn links_dir(files_dir: &Path) -> PathBuf {
    files_dir.with_file_name("downloads")
}

/// The file id in a cache path (`files/ab/cdef…`).
fn file_id(cached: &Path) -> Option<String> {
    let prefix = cached.parent()?.file_name()?.to_str()?;
    Some(format!("{prefix}{}", cached.file_name()?.to_str()?))
}

fn links(files_dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let Ok(entries) = fs::read_dir(links_dir(files_dir)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let (id, _track) = name.to_str()?.split_once('.')?;
            let cached = files_dir.join(id.get(..2)?).join(id.get(2..)?);
            Some((entry.path(), cached))
        })
        .collect()
}

/// Protects a cached song and returns its size, or `None` if it is not in the cache.
pub(super) fn protect(cached: &Path, track_id: &str) -> Option<u64> {
    let size = fs::metadata(cached).ok().map(|m| m.len()).filter(|s| *s > 0)?;
    let files_dir = cached.parent()?.parent()?;
    let dir = links_dir(files_dir);
    let link = dir.join(format!("{}.{track_id}", file_id(cached)?));
    let linked = fs::create_dir_all(&dir).and_then(|()| {
        if is_newer(cached, &link) {
            fs::remove_file(&link)?;
        }
        if link.exists() {
            return Ok(());
        }
        fs::hard_link(cached, &link)
    });
    match linked {
        Ok(()) => {
            // Downloaded before in another quality.
            for (old, _) in links(files_dir) {
                if old != link && belongs_to(&old, track_id) {
                    let _ = fs::remove_file(old);
                }
            }
        }
        Err(e) => log::warn!("download is not protected: {e}"),
    }
    Some(size)
}

pub(super) fn protected_tracks(files_dir: &Path) -> HashSet<String> {
    links(files_dir)
        .iter()
        .filter_map(|(link, _)| Some(link.extension()?.to_str()?.to_string()))
        .collect()
}

fn belongs_to(link: &Path, track_id: &str) -> bool {
    link.extension().is_some_and(|id| id == track_id)
}

/// True when librespot fetched the song again because the first copy was damaged.
fn is_newer(cached: &Path, link: &Path) -> bool {
    let modified = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    match (modified(cached), modified(link)) {
        (Some(cached), Some(link)) => cached > link,
        _ => false,
    }
}

/// Takes downloads out of the cache, so they do not count towards its limit.
pub(super) fn detach(files_dir: &Path) {
    for (link, cached) in links(files_dir) {
        if is_newer(&cached, &link) && fs::remove_file(&link).is_ok() {
            let _ = fs::hard_link(&cached, &link);
        }
        // The song must exist outside the cache before it is removed there.
        if link.exists() {
            let _ = fs::remove_file(&cached);
        }
    }
}

/// Puts downloads (back) into the cache.
pub(super) fn attach(files_dir: &Path) {
    for (link, cached) in links(files_dir) {
        if !cached.exists() {
            if let Some(parent) = cached.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::hard_link(&link, &cached);
        }
    }
}

/// The song stays an ordinary cached file, until librespot needs the space.
pub(super) fn forget(files_dir: &Path, track_id: &str) {
    for (link, _) in links(files_dir) {
        if belongs_to(&link, track_id) {
            let _ = fs::remove_file(link);
        }
    }
}

pub(super) fn forget_all(files_dir: &Path) {
    for (link, _) in links(files_dir) {
        let _ = fs::remove_file(link);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Cache {
        root: PathBuf,
        files: PathBuf,
        song: PathBuf,
    }

    impl Cache {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("spox-test-{}-{name}", std::process::id()));
            let files = root.join("files");
            let song = files.join("ab").join("cdef");
            fs::create_dir_all(song.parent().unwrap()).unwrap();
            fs::write(&song, b"song").unwrap();
            Self { root, files, song }
        }
    }

    impl Drop for Cache {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_download_survives_deletion_from_the_cache() {
        let cache = Cache::new("survives");
        assert_eq!(protect(&cache.song, "Track1"), Some(4));
        assert!(protected_tracks(&cache.files).contains("Track1"));
        fs::remove_file(&cache.song).unwrap();
        attach(&cache.files);
        assert_eq!(fs::read(&cache.song).unwrap(), b"song");
    }

    #[test]
    fn a_missing_song_is_not_protected() {
        let cache = Cache::new("missing");
        assert_eq!(protect(&cache.files.join("ab").join("other"), "Track1"), None);
        assert!(!protected_tracks(&cache.files).contains("Track1"));
    }

    #[test]
    fn detaching_hides_only_downloads_from_the_limit() {
        let cache = Cache::new("detach");
        let other = cache.files.join("ab").join("other");
        fs::write(&other, b"cached").unwrap();
        protect(&cache.song, "Track1");
        detach(&cache.files);
        assert!(!cache.song.exists());
        assert!(other.exists());
        attach(&cache.files);
        assert_eq!(fs::read(&cache.song).unwrap(), b"song");
    }

    #[test]
    fn a_song_fetched_again_replaces_the_damaged_copy() {
        let cache = Cache::new("again");
        protect(&cache.song, "Track1");
        fs::remove_file(&cache.song).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(&cache.song, b"better").unwrap();
        detach(&cache.files);
        attach(&cache.files);
        assert_eq!(fs::read(&cache.song).unwrap(), b"better");
    }

    #[test]
    fn downloading_in_another_quality_keeps_only_the_new_file() {
        let cache = Cache::new("quality");
        let better = cache.files.join("ab").join("better");
        fs::write(&better, b"better").unwrap();
        protect(&cache.song, "Track1");
        protect(&better, "Track1");
        protect(&cache.song, "Track2");
        let mut names: Vec<_> = links(&cache.files)
            .iter()
            .map(|(link, _)| link.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        names.sort();
        assert_eq!(names, ["abbetter.Track1", "abcdef.Track2"]);
    }

    #[test]
    fn a_removed_download_stays_an_ordinary_cached_file() {
        let cache = Cache::new("forget");
        protect(&cache.song, "Track1");
        forget(&cache.files, "Track1");
        assert!(!protected_tracks(&cache.files).contains("Track1"));
        detach(&cache.files);
        assert!(cache.song.exists());
    }
}
