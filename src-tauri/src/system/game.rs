//! Game mode: while a game fills the screen Spox drops its effects and, if wanted, plays more
//! quietly. Both come back when the game is gone. Off until the user turns it on.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::AppState;

const SETTING_GAME_MODE: &str = "game_mode";
const GAME_EVENT: &str = "spox://game";
const LOOK_EVERY: Duration = Duration::from_secs(4);

static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameMode {
    enabled: bool,
    /// How much of the volume is left in a game, in percent.
    volume: u8,
}

impl Default for GameMode {
    fn default() -> Self {
        Self { enabled: false, volume: 100 }
    }
}

/// What the volume was, and what the game made of it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lowered {
    before: u8,
    now: u8,
}

fn lower(before: u8, percent: u8) -> Option<Lowered> {
    let now = ((u32::from(before) * u32::from(percent.min(100)) / 100) as u8).max(1);
    (now < before).then_some(Lowered { before, now })
}

/// A volume the user chose during the game stays.
fn restored(lowered: Lowered, current: u8) -> Option<u8> {
    (current == lowered.now).then_some(lowered.before)
}

impl AppState {
    fn game_mode(&self) -> GameMode {
        let saved = self.cache.get_setting(SETTING_GAME_MODE).ok().flatten();
        saved.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default()
    }

    async fn own_volume(&self) -> u8 {
        if self.soloist.is_active() {
            self.soloist.volume()
        } else {
            self.audio.status().await.volume_percent
        }
    }

    async fn set_own_volume(&self, volume: u8) {
        let result = if self.soloist.is_active() {
            self.soloist.set_volume(volume).await
        } else {
            self.audio.set_volume(volume).await.map_err(|e| e.to_string())
        };
        if let Err(e) = result {
            log::warn!("volume for a game: {e}");
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameNews {
    running: bool,
    /// Set when the page has to change the volume, because the sound comes from it.
    volume: Option<u8>,
}

/// Looks for a game for as long as Spox is open.
pub async fn watch(app: AppHandle) {
    let mut lowered: Option<Lowered> = None;
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        let state = app.state::<AppState>();
        let was = RUNNING.load(Ordering::Relaxed);
        let mode = state.game_mode();
        let running = mode.enabled && fills_the_screen();
        if running == was {
            continue;
        }
        RUNNING.store(running, Ordering::Relaxed);
        let in_page = state.system.is_web_sdk_playing();
        let _ = app.emit(GAME_EVENT, GameNews { running, volume: in_page.then_some(mode.volume) });
        if let Some(lowered) = lowered.take().filter(|_| !running) {
            if let Some(volume) = restored(lowered, state.own_volume().await) {
                state.set_own_volume(volume).await;
            }
        } else if running && !in_page {
            lowered = lower(state.own_volume().await, mode.volume);
            if let Some(lowered) = lowered {
                state.set_own_volume(lowered.now).await;
            }
        }
    }
}

/// Programs that fill the screen without being a game.
#[cfg(any(windows, test))]
const NOT_GAMES: [&str; 40] = [
    "360chrome", "applicationframehost", "arc", "brave", "browser", "chrome", "chromium", "code", "cursor",
    "discord", "explorer", "firefox", "iexplore", "librewolf", "lockapp", "microsoft.media.player", "mpc-be64",
    "mpc-hc", "mpc-hc64", "mpv", "msedge", "mstsc", "obs64", "opera", "photos", "plex", "potplayermini",
    "potplayermini64", "powerpnt", "searchhost", "slideshow", "spotify", "stremio", "teams", "thorium",
    "vivaldi", "vlc", "windowsterminal", "zen", "zoom",
];

#[cfg(any(windows, test))]
fn may_be_a_game(path: &str) -> bool {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    let name = file.strip_suffix(".exe").unwrap_or(&file);
    !name.is_empty() && !NOT_GAMES.contains(&name)
}

#[cfg(windows)]
fn fills_the_screen() -> bool {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsZoomed,
    };

    // SAFETY: The calls only read, into memory of this function that is as large as they are told.
    unsafe {
        if SHQueryUserNotificationState().is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN) {
            return true;
        }
        let window = GetForegroundWindow();
        // A maximized window covers everything too when the taskbar hides itself.
        if window.is_invalid() || IsZoomed(window).as_bool() {
            return false;
        }
        let mut rect = RECT::default();
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let screen = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(window, &mut rect).is_err() || !GetMonitorInfoW(screen, &mut monitor).as_bool() {
            return false;
        }
        let whole = monitor.rcMonitor;
        if rect.left > whole.left || rect.top > whole.top || rect.right < whole.right || rect.bottom < whole.bottom {
            return false;
        }
        let mut process_id = 0;
        GetWindowThreadProcessId(window, Some(&mut process_id));
        if process_id == 0 || process_id == std::process::id() {
            return false;
        }
        // Some anti-cheat drivers do not let anyone look. Then it is a game for sure.
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) else {
            return true;
        };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        read.is_ok() && may_be_a_game(&String::from_utf16_lossy(&path[..length as usize]))
    }
}

#[cfg(not(windows))]
fn fills_the_screen() -> bool {
    false
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameModeState {
    #[serde(flatten)]
    mode: GameMode,
    running: bool,
}

#[tauri::command]
pub fn get_game_mode(state: State<'_, AppState>) -> GameModeState {
    GameModeState { mode: state.game_mode(), running: RUNNING.load(Ordering::Relaxed) }
}

#[tauri::command]
pub fn set_game_mode(state: State<'_, AppState>, mode: GameMode) -> Result<(), String> {
    let json = serde_json::to_string(&mode).map_err(|e| e.to_string())?;
    state.cache.set_setting(SETTING_GAME_MODE, &json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_comes_back_unless_the_user_changed_it() {
        let lowered = lower(80, 50).unwrap();
        assert_eq!(lowered, Lowered { before: 80, now: 40 });
        assert_eq!(restored(lowered, 40), Some(80));
        assert_eq!(restored(lowered, 65), None);
    }

    #[test]
    fn nothing_is_lowered_without_need() {
        assert_eq!(lower(80, 100), None);
        assert_eq!(lower(0, 50), None);
        // Quiet, but never off.
        assert_eq!(lower(2, 25), Some(Lowered { before: 2, now: 1 }));
        assert_eq!(lower(1, 50), None);
    }

    #[test]
    fn a_film_is_not_a_game() {
        assert!(!may_be_a_game(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        assert!(!may_be_a_game(r"C:\Program Files\VideoLAN\VLC\VLC.exe"));
        assert!(may_be_a_game(r"D:\Steam\steamapps\common\Game\game.exe"));
        assert!(NOT_GAMES.is_sorted());
    }

    #[test]
    fn it_is_off_by_default() {
        assert_eq!(serde_json::from_str::<GameMode>("{}").unwrap(), GameMode { enabled: false, volume: 100 });
    }
}
