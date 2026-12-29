//! Music to wake up with. The time is kept here, because the page is gone while Spox is in the
//! tray. The page then plays it, since it knows which player the user has.

use crate::audio::reconnect::ResumePoint;
use crate::commands::AppState;
use crate::commands::playback::play_here;
use chrono::{DateTime, Datelike, Duration as Span, Local, NaiveDateTime, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Notify;

const SETTING: &str = "alarm";
const RING_EVENT: &str = "spox://alarm";
const CHANGED_EVENT: &str = "spox://alarm-changed";
/// Looked at this often, because a timer stands still while the computer sleeps.
const LOOK_EVERY: Duration = Duration::from_secs(20);
/// A computer that was off for longer than this has missed it.
const MAY_BE_LATE_MIN: i64 = 15;
/// The network takes a while to come back after sleep.
const WAKE_BEFORE_S: i64 = 90;
/// The page needs this long to open and to start the music. After that it is started without it.
const PAGE_GETS: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alarm {
    on: bool,
    hour: u32,
    minute: u32,
    /// 0 is Monday. Without any it rings once.
    days: Vec<u32>,
    uri: String,
    name: String,
    volume: u8,
    /// Starts quietly and gets louder.
    gentle: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlarmView {
    alarm: Option<Alarm>,
    /// Unix time in milliseconds.
    next_at: Option<i64>,
}

#[derive(Default)]
struct Clock {
    alarm: Option<Alarm>,
    due: Option<DateTime<Local>>,
    snoozed: Option<DateTime<Local>>,
    /// Not taken by the page yet.
    ringing: bool,
    /// The page has started the music, or the user turned it off.
    answered: bool,
}

#[derive(Default)]
pub struct AlarmClock {
    clock: Mutex<Clock>,
    changed: Notify,
}

fn next_ring(alarm: &Alarm, after: NaiveDateTime) -> Option<NaiveDateTime> {
    let time = NaiveTime::from_hms_opt(alarm.hour, alarm.minute, 0)?;
    (0..=7)
        .map(|days| (after.date() + Span::days(days)).and_time(time))
        .filter(|at| *at > after)
        .find(|at| alarm.days.is_empty() || alarm.days.contains(&at.weekday().num_days_from_monday()))
}

impl Clock {
    fn plan(&mut self, now: DateTime<Local>) {
        let alarm = self.alarm.as_ref().filter(|alarm| alarm.on);
        let next = alarm.and_then(|alarm| next_ring(alarm, now.naive_local()));
        // An hour that the change to summer time skips has no local time.
        self.due = next.and_then(|at| {
            Local.from_local_datetime(&at).earliest()
                .or_else(|| Local.from_local_datetime(&(at + Span::hours(1))).earliest())
        });
    }

    fn next(&self) -> Option<DateTime<Local>> {
        [self.due, self.snoozed].into_iter().flatten().min()
    }

    /// True when it is time now. The next time is set then.
    fn rings(&mut self, now: DateTime<Local>) -> bool {
        let Some(at) = self.next().filter(|at| *at <= now) else {
            return false;
        };
        self.snoozed = self.snoozed.filter(|at| *at > now);
        if self.due.is_some_and(|due| due <= now) {
            if let Some(alarm) = self.alarm.as_mut().filter(|alarm| alarm.days.is_empty()) {
                alarm.on = false;
            }
            self.plan(now);
        }
        now - at <= Span::minutes(MAY_BE_LATE_MIN)
    }

    fn view(&self) -> AlarmView {
        AlarmView { alarm: self.alarm.clone(), next_at: self.next().map(|at| at.timestamp_millis()) }
    }
}

impl AlarmClock {
    fn clock(&self) -> MutexGuard<'_, Clock> {
        self.clock.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn save(state: &AppState, clock: &Clock) {
    let json = serde_json::to_string(&clock.alarm).unwrap_or_default();
    if let Err(e) = state.cache.set_setting(SETTING, &json) {
        log::warn!("alarm not saved: {e}");
    }
}

#[tauri::command]
pub fn get_alarm(state: State<'_, AppState>) -> AlarmView {
    state.alarm.clock().view()
}

#[tauri::command]
pub fn set_alarm(state: State<'_, AppState>, alarm: Alarm) -> Result<AlarmView, String> {
    if alarm.hour > 23 || alarm.minute > 59 || !alarm.uri.starts_with("spotify:") {
        return Err("Alarmın saati ya da müziği eksik.".to_string());
    }
    let mut clock = state.alarm.clock();
    clock.alarm = Some(alarm);
    clock.snoozed = None;
    clock.plan(Local::now());
    save(&state, &clock);
    state.alarm.changed.notify_one();
    Ok(clock.view())
}

/// Rings again after some minutes.
#[tauri::command]
pub fn snooze_alarm(state: State<'_, AppState>, minutes: u32) -> AlarmView {
    let mut clock = state.alarm.clock();
    clock.snoozed = Some(Local::now() + Span::minutes(i64::from(minutes.clamp(1, 60))));
    state.alarm.changed.notify_one();
    clock.view()
}

/// The alarm that rings, once: a page that has only just opened did not hear of it.
#[tauri::command]
pub fn take_ringing_alarm(state: State<'_, AppState>) -> Option<Alarm> {
    let mut clock = state.alarm.clock();
    std::mem::take(&mut clock.ringing).then(|| clock.alarm.clone()).flatten()
}

/// The music plays, or the user does not want it any more.
#[tauri::command]
pub fn alarm_answered(state: State<'_, AppState>) {
    state.alarm.clock().answered = true;
}

/// Runs for the whole life of the app.
pub async fn keep(app: AppHandle) {
    let state = app.state::<AppState>();
    {
        let saved = state.cache.get_setting(SETTING).ok().flatten();
        let mut clock = state.alarm.clock();
        clock.alarm = saved.and_then(|json| serde_json::from_str(&json).ok()).flatten();
        clock.plan(Local::now());
    }
    let wake = wake::Waker::new();
    loop {
        let now = Local::now();
        let (rings, next) = {
            let mut clock = state.alarm.clock();
            let was_due = clock.next().is_some_and(|at| at <= now);
            let rings = clock.rings(now);
            if rings {
                (clock.ringing, clock.answered) = (true, false);
            }
            if was_due {
                save(&state, &clock);
                let _ = app.emit(CHANGED_EVENT, clock.view());
            }
            (rings, clock.next())
        };
        wake.set(next.map(|at| at - Span::seconds(WAKE_BEFORE_S)).filter(|at| *at > now));
        if rings {
            log::warn!("alarm rings");
            tauri::async_runtime::spawn(ring(app.clone()));
        }
        let left = next.and_then(|at| (at - Local::now()).to_std().ok()).unwrap_or(LOOK_EVERY);
        tokio::select! {
            () = state.alarm.changed.notified() => {}
            () = tokio::time::sleep(left.clamp(Duration::from_millis(200), LOOK_EVERY)) => {}
        }
    }
}

async fn ring(app: AppHandle) {
    let handle = app.clone();
    // Not on a thread of the runtime: making the window waits for the main thread.
    std::thread::spawn(move || {
        if let Err(e) = super::open_or_focus_main_window(&handle) {
            log::warn!("no window for the alarm: {e}");
        }
    });
    let _ = app.emit(RING_EVENT, ());
    tokio::time::sleep(PAGE_GETS).await;
    let state = app.state::<AppState>();
    let alarm = {
        let mut clock = state.alarm.clock();
        if clock.answered {
            return;
        }
        (clock.ringing, clock.answered) = (false, true);
        clock.alarm.clone()
    };
    let Some(alarm) = alarm.filter(|_| !state.soloist.is_active()) else { return };
    if state.audio.status().await.is_playing {
        return;
    }
    log::warn!("the page did not start the alarm");
    let music = ResumePoint {
        context_uri: Some(alarm.uri),
        uris: Vec::new(),
        track_uri: None,
        position_ms: 0,
        playing: true,
    };
    if let Err(e) = play_here(&app, &state, music, Some(true)).await {
        log::warn!("alarm: {e}");
    }
}

#[cfg(windows)]
mod wake {
    use chrono::{DateTime, Local};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer};

    /// Wakes the computer from sleep. Windows may be set up not to let programs do that.
    pub struct Waker(Option<isize>);

    impl Waker {
        /// Lives as long as Spox, so it is never closed.
        pub fn new() -> Self {
            let timer = unsafe { CreateWaitableTimerW(None, true, PCWSTR::null()) };
            Self(timer.ok().map(|timer| timer.0 as isize))
        }

        pub fn set(&self, at: Option<DateTime<Local>>) {
            let Some(timer) = self.0.map(|timer| HANDLE(timer as *mut _)) else { return };
            let done = match at {
                // In steps of 100 ns since the year 1601.
                Some(at) => {
                    let due = (at.timestamp_millis() + 11_644_473_600_000) * 10_000;
                    unsafe { SetWaitableTimer(timer, &due, 0, None, None, true) }
                }
                None => unsafe { CancelWaitableTimer(timer) },
            };
            if let Err(e) = done {
                log::debug!("wake timer: {e}");
            }
        }
    }
}

#[cfg(not(windows))]
mod wake {
    use chrono::{DateTime, Local};

    pub struct Waker;

    impl Waker {
        pub fn new() -> Self {
            Self
        }

        pub fn set(&self, _at: Option<DateTime<Local>>) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn alarm(hour: u32, minute: u32, days: &[u32]) -> Alarm {
        Alarm {
            on: true,
            hour,
            minute,
            days: days.to_vec(),
            uri: "spotify:playlist:p".into(),
            name: "P".into(),
            volume: 50,
            gentle: true,
        }
    }

    /// The 28th of December 2026 is a Monday.
    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(hour, minute, 0).unwrap()
    }

    #[test]
    fn finds_the_next_time() {
        assert_eq!(next_ring(&alarm(7, 30, &[]), at(28, 6, 0)), Some(at(28, 7, 30)));
        assert_eq!(next_ring(&alarm(7, 30, &[]), at(28, 7, 30)), Some(at(29, 7, 30)));
        assert_eq!(next_ring(&alarm(7, 30, &[0]), at(28, 6, 0)), Some(at(28, 7, 30)));
        let next_week = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap().and_hms_opt(7, 30, 0);
        assert_eq!(next_ring(&alarm(7, 30, &[0]), at(28, 8, 0)), next_week);
        assert_eq!(next_ring(&alarm(7, 30, &[2, 5]), at(28, 8, 0)), Some(at(30, 7, 30)));
        assert_eq!(next_ring(&alarm(24, 0, &[]), at(28, 8, 0)), None);
    }

    #[test]
    fn rings_once_or_on_its_days_and_not_long_after() {
        let local = |time| Local.from_local_datetime(&time).unwrap();
        let mut clock = Clock { alarm: Some(alarm(7, 30, &[])), ..Clock::default() };
        clock.plan(local(at(28, 6, 0)));
        assert!(!clock.rings(local(at(28, 7, 29))));
        assert!(clock.rings(local(at(28, 7, 31))));
        assert!(!clock.alarm.as_ref().unwrap().on && clock.next().is_none());

        clock.snoozed = Some(local(at(28, 7, 41)));
        assert!(!clock.rings(local(at(28, 7, 40))));
        assert!(clock.rings(local(at(28, 7, 41))) && clock.next().is_none());

        clock.alarm = Some(alarm(7, 30, &[0, 1]));
        clock.plan(local(at(28, 6, 0)));
        // The computer was off.
        assert!(!clock.rings(local(at(28, 9, 0))));
        assert_eq!(clock.next(), Some(local(at(29, 7, 30))));
        assert!(clock.alarm.as_ref().unwrap().on);
    }
}
