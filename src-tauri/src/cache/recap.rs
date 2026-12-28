//! Spox Özeti: what a week, a month or a year of listening came to. Counts with the same rules as
//! the activity page, so that both tell the same.

use super::history::{self, Play};
use crate::commands::AppState;
use crate::spotify::{TopArtist, TopTrack};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use tauri::State;

const TOP: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Span {
    Week,
    Month,
    Year,
}

/// The first day, and the first one after it. `back` is how many spans ago.
fn days_of(span: Span, back: u32, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    match span {
        Span::Week => {
            let monday = today.checked_sub_days(Days::new(u64::from(today.weekday().num_days_from_monday())))?;
            let first = monday.checked_sub_days(Days::new(7 * u64::from(back)))?;
            Some((first, first.checked_add_days(Days::new(7))?))
        }
        Span::Month => {
            let first = today.with_day(1)?.checked_sub_months(Months::new(back))?;
            Some((first, first.checked_add_months(Months::new(1))?))
        }
        Span::Year => {
            let year = today.year() - i32::try_from(back).ok()?;
            Some((NaiveDate::from_ymd_opt(year, 1, 1)?, NaiveDate::from_ymd_opt(year + 1, 1, 1)?))
        }
    }
}

fn midnight(day: NaiveDate) -> i64 {
    let at = day.and_hms_opt(0, 0, 0).and_then(|at| Local.from_local_datetime(&at).earliest());
    at.map_or(0, |at| at.timestamp())
}

fn local(play: &Play) -> Option<DateTime<Local>> {
    Some(DateTime::from_timestamp(play.played_at, 0)?.with_timezone(&Local))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recap {
    first_day: String,
    last_day: String,
    /// There is something to see further back.
    has_earlier: bool,
    minutes: u64,
    plays: usize,
    artists: usize,
    /// Different songs.
    songs: usize,
    top_tracks: Vec<TopTrack>,
    top_artists: Vec<TopArtist>,
    /// Seconds heard in songs that began in each hour of the day.
    by_hour: Vec<u64>,
    active_days: usize,
    /// Days in a row with music.
    longest_streak: usize,
}

/// The most days in a row. `days` are in order, each once.
fn longest_streak(days: &[NaiveDate]) -> usize {
    let mut longest = 0;
    let mut run = 0;
    let mut before: Option<NaiveDate> = None;
    for &day in days {
        run = if before.and_then(|b| b.succ_opt()) == Some(day) { run + 1 } else { 1 };
        longest = longest.max(run);
        before = Some(day);
    }
    longest
}

fn recap(plays: &[Play], first: NaiveDate, end: NaiveDate, has_earlier: bool) -> Recap {
    let summary = history::summarize(plays, TOP);
    let mut by_hour = vec![0; 24];
    for play in plays {
        if let Some(at) = local(play) {
            by_hour[at.hour() as usize] += play.heard_ms.unwrap_or(play.track.duration_ms);
        }
    }
    let mut days: Vec<NaiveDate> =
        history::really_heard(plays).filter_map(local).map(|at| at.date_naive()).collect();
    days.sort_unstable();
    days.dedup();
    let songs: std::collections::HashSet<&str> =
        history::really_heard(plays).map(|play| play.track.uri.as_str()).collect();
    Recap {
        first_day: first.to_string(),
        last_day: end.pred_opt().unwrap_or(end).to_string(),
        has_earlier,
        minutes: summary.minutes,
        plays: summary.plays,
        artists: summary.artists,
        songs: songs.len(),
        top_tracks: summary.top_tracks,
        top_artists: summary.top_artists,
        by_hour: by_hour.into_iter().map(|ms: u64| ms / 1000).collect(),
        active_days: days.len(),
        longest_streak: longest_streak(&days),
    }
}

#[tauri::command]
pub fn get_recap(state: State<'_, AppState>, span: Span, back: u32) -> Result<Recap, String> {
    let (first, end) = days_of(span, back, Local::now().date_naive()).ok_or("Bu dönem gösterilemiyor.")?;
    let (start, stop) = (midnight(first), midnight(end));
    let mut plays = state.cache.plays_since(start);
    history::estimate_missing(&mut plays);
    plays.retain(|play| play.played_at < stop);
    Ok(recap(&plays, first, end, state.cache.has_plays_before(start)))
}

/// Puts the picture of the page into the download folder.
#[tauri::command]
pub fn save_recap_image(name: String, png: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(png).map_err(|e| e.to_string())?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("Görsel hazırlanamadı.".to_string());
    }
    let path = crate::lists::backup::new_file(&name, "png")?;
    std::fs::write(&path, bytes).map_err(|e| format!("Dosya kaydedilemedi: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spotify::TrackItem;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn play(name: &str, at: &str, minutes: u64) -> Play {
        let track = TrackItem {
            uri: format!("spotify:track:{name}"),
            name: name.to_string(),
            artists: vec![format!("artist {name}")],
            duration_ms: 240_000,
            ..TrackItem::default()
        };
        let at = at.parse::<chrono::NaiveDateTime>().unwrap();
        let played_at = Local.from_local_datetime(&at).unwrap().timestamp();
        Play { track, played_at, heard_ms: Some(minutes * 60_000) }
    }

    #[test]
    fn weeks_begin_on_monday_and_months_have_their_own_length() {
        let days = |span, back, today: &str| {
            let (first, end) = days_of(span, back, day(today)).unwrap();
            format!("{first} {end}")
        };
        assert_eq!(days(Span::Week, 0, "2026-12-28"), "2026-12-28 2027-01-04");
        assert_eq!(days(Span::Week, 1, "2027-01-03"), "2026-12-21 2026-12-28");
        assert_eq!(days(Span::Month, 1, "2026-03-31"), "2026-02-01 2026-03-01");
        assert_eq!(days(Span::Year, 2, "2026-03-31"), "2024-01-01 2025-01-01");
    }

    #[test]
    fn the_numbers_are_those_of_the_history() {
        let mut plays = vec![
            play("a", "2026-05-01T08:10:00", 4),
            play("a", "2026-05-02T23:50:00", 4),
            play("b", "2026-05-03T08:30:00", 3),
            play("b", "2026-05-06T08:30:00", 2),
        ];
        // Skipped: its time counts, the play and the day do not.
        plays.push(Play { heard_ms: Some(20_000), ..play("c", "2026-05-07T10:00:00", 0) });
        let recap = recap(&plays, day("2026-05-01"), day("2026-06-01"), false);
        assert_eq!((recap.plays, recap.songs, recap.artists, recap.minutes), (4, 2, 2, 13));
        assert_eq!((recap.active_days, recap.longest_streak), (4, 3));
        assert_eq!((recap.by_hour[8], recap.by_hour[23], recap.by_hour[10]), (540, 240, 20));
        assert_eq!(recap.by_hour.iter().sum::<u64>(), 800);
        assert_eq!(recap.last_day, "2026-05-31");
        assert_eq!(recap.top_tracks[0].track.name, "a");
    }

    #[test]
    fn nothing_heard_is_no_streak() {
        assert_eq!(longest_streak(&[]), 0);
        assert_eq!(longest_streak(&[day("2026-02-28"), day("2026-03-01"), day("2026-03-03")]), 2);
    }
}
