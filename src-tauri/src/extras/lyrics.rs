//! The words of a song. Spotify has a time for each line, LRCLIB for many songs one for each word.
//! The words come first, when they are surely of the same recording.

use crate::audio::LocalAudioEngine;
use crate::cache::CacheStore;
use crate::spotify::TrackItem;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

const GET_URL: &str = "https://lrclib.net/api/get";
const SEARCH_URL: &str = "https://lrclib.net/api/search";
const TTL_SECS: i64 = 7 * 24 * 3600;
/// For answers that may be better the next time.
const SHORT_TTL_SECS: i64 = 1800;
/// Lines of Spotify are there by then, so the words must not hold them up for long.
const SEARCH_LIMIT: Duration = Duration::from_millis(3500);
/// Another recording of the song is mostly longer or shorter than this.
const SAME_LENGTH_SECS: f64 = 2.0;
/// How far the same line may be apart in Spotify and LRCLIB.
const SAME_TIME_MS: u64 = 1300;
/// People tap the lines a little differently. More than this is another start of the recording.
const OTHER_START_MS: i64 = 250;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
    /// When each word is sung. Empty when only the line has a time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricWord {
    pub time_ms: u64,
    /// With the space behind it.
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub found: bool,
    pub instrumental: bool,
    pub synced: Vec<LyricLine>,
    pub plain: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibResponse {
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    duration: Option<f64>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
    #[serde(default)]
    has_word_sync: bool,
    /// YAML with a time for each word.
    #[serde(rename = "lyricsfile")]
    word_file: Option<String>,
}

impl LrcLibResponse {
    fn has_text(text: &Option<String>) -> bool {
        text.as_ref().is_some_and(|t| !t.trim().is_empty())
    }

    fn is_off_by(&self, seconds: f64) -> Option<f64> {
        self.duration.map(|d| (d - seconds).abs())
    }

    fn into_result(self) -> LyricsResult {
        let synced = self.synced_lyrics.as_deref().map(parse_lrc_lines).unwrap_or_default();
        LyricsResult {
            found: self.instrumental || !synced.is_empty() || self.plain_lyrics.is_some(),
            instrumental: self.instrumental,
            synced,
            plain: self.plain_lyrics,
        }
    }
}

#[derive(Deserialize)]
struct WordFile {
    #[serde(default)]
    lines: Vec<WordFileLine>,
}

#[derive(Deserialize)]
struct WordFileLine {
    #[serde(default)]
    text: String,
    start_ms: u64,
    #[serde(default)]
    words: Vec<WordFileWord>,
}

#[derive(Deserialize)]
struct WordFileWord {
    text: String,
    start_ms: u64,
}

fn parse_word_file(raw: &str) -> Vec<LyricLine> {
    let Ok(file) = serde_yaml_ng::from_str::<WordFile>(raw) else { return Vec::new() };
    let mut lines: Vec<LyricLine> = file
        .lines
        .into_iter()
        .map(|line| {
            let words: Vec<LyricWord> = line
                .words
                .into_iter()
                .map(|w| LyricWord { time_ms: w.start_ms, text: w.text })
                .collect();
            // Words that do not add up to the line would show something else than what is sung.
            let joined: String = words.iter().map(|w| w.text.as_str()).collect();
            let fits = normalized(&joined) == normalized(&line.text)
                && words.windows(2).all(|pair| pair[0].time_ms <= pair[1].time_ms);
            LyricLine {
                time_ms: line.start_ms,
                text: line.text.trim().to_string(),
                words: if fits { words } else { Vec::new() },
            }
        })
        .collect();
    lines.sort_by_key(|line| line.time_ms);
    lines
}

fn normalized(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// How much later than in Spotify the words are sung, or `None` when they do not run along: a live
/// version or another cut.
fn later_than(words: &[LyricLine], spotify: &[LyricLine]) -> Option<i64> {
    let lines: Vec<(String, u64)> =
        spotify.iter().map(|l| (normalized(&l.text), l.time_ms)).filter(|(t, _)| !t.is_empty()).collect();
    let mut apart: Vec<i64> = words
        .iter()
        .map(|l| (normalized(&l.text), l.time_ms))
        .filter(|(text, _)| !text.is_empty())
        .filter_map(|(text, at)| {
            lines
                .iter()
                .filter(|(other, _)| other.contains(text.as_str()) || text.contains(other.as_str()))
                .map(|(_, time)| at as i64 - *time as i64)
                .min_by_key(|apart| apart.abs())
                .filter(|apart| apart.unsigned_abs() <= SAME_TIME_MS)
        })
        .collect();
    if apart.len() * 2 < words.len().min(lines.len()).max(1) {
        return None;
    }
    apart.sort_unstable();
    Some(apart[apart.len() / 2])
}

fn shift(lines: &mut [LyricLine], later_ms: i64) {
    let times = lines
        .iter_mut()
        .flat_map(|line| std::iter::once(&mut line.time_ms).chain(line.words.iter_mut().map(|w| &mut w.time_ms)));
    times.for_each(|time| *time = time.saturating_add_signed(-later_ms));
}

/// The lines with a time for each word, when one of the answers has them for this recording.
fn with_words(
    candidates: &[LrcLibResponse],
    seconds: f64,
    spotify: Option<&LyricsResult>,
) -> Option<LyricsResult> {
    let mut fitting: Vec<&LrcLibResponse> = candidates
        .iter()
        .filter(|c| c.has_word_sync && c.is_off_by(seconds).is_some_and(|off| off <= SAME_LENGTH_SECS))
        .collect();
    fitting.sort_by(|a, b| a.is_off_by(seconds).partial_cmp(&b.is_off_by(seconds)).unwrap_or(std::cmp::Ordering::Equal));
    let spotify = spotify.map(|s| s.synced.as_slice()).filter(|lines| !lines.is_empty());
    fitting.into_iter().find_map(|c| {
        let mut synced = parse_word_file(c.word_file.as_deref()?);
        let sung = synced.iter().filter(|line| line.words.len() > 1).count();
        if sung * 2 < synced.len().max(1) {
            return None;
        }
        if let Some(lines) = spotify {
            let later = later_than(&synced, lines)?;
            if later.abs() >= OTHER_START_MS {
                shift(&mut synced, later);
            }
        }
        Some(LyricsResult { found: true, instrumental: false, synced, plain: c.plain_lyrics.clone() })
    })
}

/// The best answer without times for the words: one with times for the lines, near in length.
fn best_of(candidates: Vec<LrcLibResponse>, seconds: f64) -> Option<LyricsResult> {
    candidates
        .into_iter()
        .filter(|c| {
            c.instrumental
                || LrcLibResponse::has_text(&c.synced_lyrics)
                || LrcLibResponse::has_text(&c.plain_lyrics)
        })
        .filter(|c| seconds <= 1.0 || c.is_off_by(seconds).is_none_or(|off| off <= 18.0))
        .max_by_key(|c| {
            let has_times = if LrcLibResponse::has_text(&c.synced_lyrics) { 1000 } else { 0 };
            has_times - c.is_off_by(seconds).map_or(10, |off| off as i64)
        })
        .map(LrcLibResponse::into_result)
        .filter(|result| result.found)
}

/// What the lyrics are looked up with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Song {
    /// Known for songs of Spotify.
    pub id: Option<String>,
    pub name: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
}

impl From<&TrackItem> for Song {
    fn from(track: &TrackItem) -> Self {
        Self {
            id: Some(track.id.clone()),
            name: track.name.clone(),
            artist: track.artists.first().cloned().unwrap_or_default(),
            album: track.album_name.clone(),
            duration_ms: track.duration_ms,
        }
    }
}

#[derive(Clone)]
pub struct LyricsFinder {
    pub http: Client,
    pub cache: Arc<CacheStore>,
    pub audio: Arc<LocalAudioEngine>,
}

impl LyricsFinder {
    pub async fn find(&self, song: &Song) -> LyricsResult {
        let seconds = song.duration_ms / 1000;
        let key = format!(
            "lyrics_v4:{}:{}:{seconds}",
            song.artist.trim().to_lowercase(),
            song.name.trim().to_lowercase(),
        );
        if let Ok(Some(cached)) = self.cache.get_cached_json::<LyricsResult>(&key) {
            return cached;
        }
        let (result, ttl) = self.look_up(song, seconds).await;
        let _ = self.cache.set_cached_json(&key, &result, ttl);
        result
    }

    async fn look_up(&self, song: &Song, seconds: u64) -> (LyricsResult, i64) {
        let title = clean_track_title(&song.name);
        let artist = song.artist.split(',').next().unwrap_or(&song.artist).trim();
        let spotify = async {
            match song.id.as_deref() {
                Some(id) if !id.is_empty() => self.audio.fetch_spclient_lyrics(id).await,
                _ => None,
            }
        };
        let search = async {
            tokio::time::timeout(SEARCH_LIMIT, self.search(&format!("{title} {artist}"))).await.ok().flatten()
        };
        let (spotify, candidates) = tokio::join!(spotify, search);
        let spotify = spotify.filter(|s| s.found);
        let ttl = if candidates.is_some() { TTL_SECS } else { SHORT_TTL_SECS };
        let candidates = candidates.unwrap_or_default();

        if let Some(words) = with_words(&candidates, seconds as f64, spotify.as_ref()) {
            return (words, TTL_SECS);
        }
        if let Some(lines) = spotify {
            return (lines, ttl);
        }
        if let Some(exact) = self.exact(song, seconds).await {
            return (exact, TTL_SECS);
        }
        // Handles other album names, Turkish letters, "(Remastered)" and the like.
        if let Some(near) = best_of(candidates, seconds as f64) {
            return (near, TTL_SECS);
        }
        if let Some(plain) = self.plain(artist, &title).await {
            return (plain, TTL_SECS);
        }
        (LyricsResult::default(), SHORT_TTL_SECS)
    }

    async fn search(&self, query: &str) -> Option<Vec<LrcLibResponse>> {
        let answer = self.http.get(SEARCH_URL).query(&[("q", query.trim())]).send().await.ok()?;
        answer.error_for_status().ok()?.json().await.ok()
    }

    async fn exact(&self, song: &Song, seconds: u64) -> Option<LyricsResult> {
        let answer = self
            .http
            .get(GET_URL)
            .query(&[
                ("track_name", song.name.as_str()),
                ("artist_name", &song.artist),
                ("album_name", &song.album),
                ("duration", &seconds.to_string()),
            ])
            .send()
            .await
            .ok()?;
        let answer: LrcLibResponse = answer.error_for_status().ok()?.json().await.ok()?;
        Some(answer.into_result()).filter(|result| result.found)
    }

    async fn plain(&self, artist: &str, title: &str) -> Option<LyricsResult> {
        if artist.is_empty() || title.is_empty() {
            return None;
        }
        let url = format!(
            "https://api.lyrics.ovh/v1/{}/{}",
            urlencoding_segment(artist),
            urlencoding_segment(title)
        );
        let answer = self.http.get(&url).send().await.ok()?.error_for_status().ok()?;
        let answer: serde_json::Value = answer.json().await.ok()?;
        let plain = answer.get("lyrics")?.as_str()?.trim().to_string();
        (!plain.is_empty())
            .then(|| LyricsResult { found: true, plain: Some(plain), ..LyricsResult::default() })
    }
}

fn clean_track_title(raw: &str) -> String {
    let mut s = raw.to_string();
    // Strip parenthetical/bracketed suffixes like "(Remastered 2011)", "(feat. ...)", "[Live]"
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let Some(start) = s.find(open) {
            if let Some(rel_end) = s[start..].find(close) {
                s.replace_range(start..=start + rel_end, " ");
            } else {
                break;
            }
        }
    }
    if let Some(idx) = s.find(" - ") {
        let suffix = s[idx + 3..].to_lowercase();
        if suffix.contains("remaster")
            || suffix.contains("live")
            || suffix.contains("akustik")
            || suffix.contains("acoustic")
            || suffix.contains("version")
            || suffix.contains("edit")
            || suffix.contains("single")
        {
            s.truncate(idx);
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn urlencoding_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Parses standard LRC `[mm:ss.xx] text` (including multi-timestamp chorus lines) into sorted millisecond timestamps.
fn parse_lrc_lines(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(close_idx) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close_idx];
            if let Some(time_ms) = parse_lrc_timestamp(tag) {
                timestamps.push(time_ms);
                rest = rest[close_idx + 1..].trim_start();
            } else {
                break;
            }
        }
        if !timestamps.is_empty() {
            let text = rest.trim();
            for time_ms in timestamps {
                lines.push(LyricLine {
                    time_ms,
                    text: text.to_string(),
                    words: Vec::new(),
                });
            }
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (min_str, rest) = tag.split_once(':')?;
    let mins: u64 = min_str.parse().ok()?;
    let (sec_str, frac_str) = match rest.split_once('.') {
        Some((s, f)) => (s, f),
        None => (rest, "0"),
    };
    if !frac_str.is_ascii() {
        return None;
    }
    let secs: u64 = sec_str.parse().ok()?;
    let frac_ms: u64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<u64>().ok()? * 100,
        2 => frac_str.parse::<u64>().ok()? * 10,
        _ => frac_str.get(..3)?.parse::<u64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "version: '1.0'
lines:
- text: Yeah
  start_ms: 14280
  end_ms: 15711
  words:
  - text: Yeah
    start_ms: 14319
- text: I've been tryna call
  start_ms: 27880
  words:
  - text: 'I''ve '
    start_ms: 27919
  - text: 'been '
    start_ms: 28308
  - text: 'tryna '
    start_ms: 28599
  - text: call
    start_ms: 28910
- text: something else
  start_ms: 30000
  words:
  - text: 'other '
    start_ms: 30000
  - text: words
    start_ms: 30100
";

    fn answer(duration: f64) -> LrcLibResponse {
        LrcLibResponse {
            duration: Some(duration),
            has_word_sync: true,
            word_file: Some(FILE.replace("something else", "other words")),
            ..LrcLibResponse::default()
        }
    }

    fn lines(text: &str) -> LyricsResult {
        LyricsResult { found: true, synced: parse_lrc_lines(text), ..LyricsResult::default() }
    }

    #[test]
    fn reads_the_time_of_each_word() {
        let lines = parse_word_file(FILE);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].words[0], LyricWord { time_ms: 27919, text: "I've ".into() });
        assert_eq!(lines[1].words.len(), 4);
        assert!(lines[2].words.is_empty(), "words that are not those of the line");
        assert!(parse_word_file("lines: [").is_empty());
    }

    #[test]
    fn takes_words_only_for_the_same_recording() {
        let found = |duration: f64, spotify: Option<&LyricsResult>| {
            with_words(&[answer(duration)], 203.0, spotify).is_some()
        };
        assert!(found(203.0, None) && found(201.5, None));
        assert!(!found(207.0, None));
        let same = lines("[00:14.00] Yeah\n[00:27.90] I've been tryna call\n[00:30.10] Other words");
        let later = lines("[00:20.00] Yeah\n[00:33.90] I've been tryna call\n[00:36.10] Other words");
        assert!(found(203.0, Some(&same)));
        assert!(!found(203.0, Some(&later)));
        // Without times Spotify cannot tell.
        let plain = LyricsResult { found: true, plain: Some("Yeah".into()), ..LyricsResult::default() };
        assert!(found(203.0, Some(&plain)));
    }

    #[test]
    fn words_of_a_recording_that_starts_later_are_moved() {
        let first_word = |spotify: &str| {
            let found = with_words(&[answer(203.0)], 203.0, Some(&lines(spotify))).unwrap();
            (found.synced[1].time_ms, found.synced[1].words[0].time_ms)
        };
        let plain = first_word("[00:14.20] Yeah\n[00:27.90] I've been tryna call\n[00:30.10] Other words");
        assert_eq!(plain.1, 27919);
        let moved = first_word("[00:13.50] Yeah\n[00:27.10] I've been tryna call\n[00:29.30] Other words");
        assert!((500..=1000).contains(&(plain.1 - moved.1)), "{moved:?}");
        assert_eq!(plain.1 - moved.1, plain.0 - moved.0);
    }

    #[test]
    fn prefers_lines_with_times_and_the_right_length() {
        let with = |duration, times: Option<&str>| LrcLibResponse {
            duration: Some(duration),
            synced_lyrics: times.map(str::to_string),
            plain_lyrics: Some("text".into()),
            ..LrcLibResponse::default()
        };
        let best = best_of(
            vec![with(200.0, None), with(206.0, Some("[00:01.00] far")), with(201.0, Some("[00:01.00] near")), with(300.0, Some("[00:01.00] no"))],
            200.0,
        );
        assert_eq!(best.unwrap().synced[0].text, "near");
        assert!(best_of(vec![with(300.0, None)], 200.0).is_none());
    }

    #[test]
    fn a_line_sung_again_has_all_its_times() {
        let lines = parse_lrc_lines("[00:10.5][01:02.25] again\n[ar: someone]\n[00:12] once");
        let times: Vec<_> = lines.iter().map(|l| (l.time_ms, l.text.as_str())).collect();
        assert_eq!(times, [(10_500, "again"), (12_000, "once"), (62_250, "again")]);
    }
}
