//! The buttons below the window preview on the taskbar: previous, play or pause, next. The song
//! stands above it, as the title of the window.
//! Windows wants them from the thread of the window, so everything goes through its messages.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList,
    THBF_DISABLED, THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, GetSystemMetrics, PostMessageW, RegisterWindowMessageW, HICON,
    SM_CXSMICON, WM_COMMAND, WM_NCDESTROY, WM_SETTINGCHANGE,
};
use windows_core::w;

use crate::i18n::tr;

const SUBCLASS_ID: usize = 0x5350;
/// Each pixel is looked at this many times in each direction, for smooth edges.
const SAMPLES: u32 = 4;

/// The main window, or 0 while there is none.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static PLAYING: AtomicBool = AtomicBool::new(false);
static HAS_SONG: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();
/// Empty until the first song.
static TITLE: Mutex<String> = Mutex::new(String::new());

thread_local! {
    static BUTTONS: RefCell<Option<Buttons>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}

impl Glyph {
    /// Whether the shape covers this point. Both run from 0 to 1.
    fn covers(self, x: f32, y: f32) -> bool {
        // Points right, from its left side to its tip.
        let triangle = |x: f32, left: f32, tip: f32, half: f32| {
            x >= left && x <= tip && (y - 0.5).abs() <= half * (tip - x) / (tip - left)
        };
        let bar = |x: f32, left: f32, right: f32| x >= left && x <= right && (y - 0.5).abs() <= 0.34;
        match self {
            Self::Play => triangle(x, 0.24, 0.86, 0.38),
            Self::Pause => bar(x, 0.22, 0.41) || bar(x, 0.59, 0.78),
            Self::Next => triangle(x, 0.18, 0.68, 0.34) || bar(x, 0.69, 0.81),
            Self::Previous => Self::Next.covers(1.0 - x, y),
        }
    }

    /// How much of each pixel the shape covers, row by row.
    fn alpha(self, size: u32) -> Vec<u8> {
        let steps = size * SAMPLES;
        let at = |step: u32| (step as f32 + 0.5) / steps as f32;
        let mut alpha = Vec::with_capacity((size * size) as usize);
        for y in 0..size {
            for x in 0..size {
                let hits = (0..SAMPLES * SAMPLES)
                    .filter(|n| {
                        self.covers(at(x * SAMPLES + n % SAMPLES), at(y * SAMPLES + n / SAMPLES))
                    })
                    .count() as u32;
                alpha.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
            }
        }
        alpha
    }

    fn icon(self, light_taskbar: bool) -> windows_core::Result<HICON> {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
        let shade = if light_taskbar { 0x20 } else { 0xff };
        let pixels: Vec<u8> =
            self.alpha(size).into_iter().flat_map(|alpha| [shade, shade, shade, alpha]).collect();
        // Rows of one bit per pixel, filled up to 16 bits. All zero: the alpha above counts.
        let mask = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
        // SAFETY: both buffers have the size that Windows reads for these dimensions.
        unsafe {
            CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), pixels.as_ptr())
        }
    }
}

/// The numbers Windows sends back for a click.
fn action_of(button: u32) -> Option<&'static str> {
    match button {
        1 => Some("previous"),
        2 => Some("toggle"),
        3 => Some("next"),
        _ => None,
    }
}

/// The preview is light or dark like the taskbar, not like the apps.
fn is_taskbar_light() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `value` has the four bytes that `size` announces.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    read == ERROR_SUCCESS && value == 1
}

struct Icons {
    light_taskbar: bool,
    previous: HICON,
    play: HICON,
    pause: HICON,
    next: HICON,
}

impl Icons {
    fn draw(light_taskbar: bool) -> windows_core::Result<Self> {
        let icon = |glyph: Glyph| glyph.icon(light_taskbar);
        Ok(Self {
            light_taskbar,
            previous: icon(Glyph::Previous)?,
            play: icon(Glyph::Play)?,
            pause: icon(Glyph::Pause)?,
            next: icon(Glyph::Next)?,
        })
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        for icon in [self.previous, self.play, self.pause, self.next] {
            // SAFETY: made by `CreateIcon` and used by nothing else. The taskbar keeps a copy.
            let _ = unsafe { DestroyIcon(icon) };
        }
    }
}

struct Buttons {
    taskbar: ITaskbarList3,
    icons: Icons,
}

impl Buttons {
    fn new() -> windows_core::Result<Self> {
        // SAFETY: COM is ready on this thread, because the window toolkit needs it as well.
        let taskbar: ITaskbarList3 = unsafe {
            let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            taskbar.HrInit()?;
            taskbar
        };
        Ok(Self { taskbar, icons: Icons::draw(is_taskbar_light())? })
    }

    fn current(&self) -> [THUMBBUTTON; 3] {
        let has_song = HAS_SONG.load(Ordering::Relaxed);
        let button = |id: u32, icon: HICON, text: &str| {
            let mut tip = [0u16; 260];
            for (to, from) in tip.iter_mut().zip(text.encode_utf16()) {
                *to = from;
            }
            THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                hIcon: icon,
                szTip: tip,
                dwFlags: if has_song { THBF_ENABLED } else { THBF_DISABLED },
                ..Default::default()
            }
        };
        let middle = if PLAYING.load(Ordering::Relaxed) {
            button(2, self.icons.pause, tr("Duraklat"))
        } else {
            button(2, self.icons.play, tr("Oynat"))
        };
        [
            button(1, self.icons.previous, tr("Önceki şarkı")),
            middle,
            button(3, self.icons.next, tr("Sonraki şarkı")),
        ]
    }
}

fn show_buttons(hwnd: HWND, add: bool) {
    BUTTONS.with_borrow_mut(|buttons| {
        if buttons.is_none() {
            match Buttons::new() {
                Ok(new) => *buttons = Some(new),
                Err(e) => log::warn!("no taskbar buttons: {e}"),
            }
        }
        let Some(buttons) = buttons else { return };
        let now = buttons.current();
        // SAFETY: called on the thread of the window with icons that live on in `buttons`.
        unsafe {
            // Fails when the window has them already or is not on the taskbar yet. Both are fine.
            if add {
                let _ = buttons.taskbar.ThumbBarAddButtons(hwnd, &now);
            }
            let _ = buttons.taskbar.ThumbBarUpdateButtons(hwnd, &now);
        }
    });
}

fn redraw_for_theme() {
    BUTTONS.with_borrow_mut(|buttons| {
        let Some(buttons) = buttons else { return };
        let light = is_taskbar_light();
        if buttons.icons.light_taskbar != light {
            if let Ok(icons) = Icons::draw(light) {
                buttons.icons = icons;
            }
        }
    });
}

/// Sent by Windows once the window is on the taskbar, also after the taskbar was restarted.
fn button_created_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) })
}

/// Our own: the song was started or paused.
fn playback_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SpoxPlaybackChanged")) })
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_COMMAND if (wparam.0 >> 16) as u32 & 0xffff == THBN_CLICKED => {
            if let (Some(app), Some(action)) = (APP.get(), action_of(wparam.0 as u32 & 0xffff)) {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    super::dispatch_playback_action(&app, action).await;
                });
            }
            return LRESULT(0);
        }
        WM_SETTINGCHANGE => {
            redraw_for_theme();
            show_buttons(hwnd, false);
        }
        WM_NCDESTROY => {
            let _ = WINDOW.compare_exchange(hwnd.0 as isize, 0, Ordering::AcqRel, Ordering::Relaxed);
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID) };
        }
        message if message == button_created_message() => show_buttons(hwnd, true),
        message if message == playback_message() => show_buttons(hwnd, false),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Has to be called again for each new main window.
pub fn attach(app: &AppHandle, window: &WebviewWindow) {
    let _ = APP.set(app.clone());
    let title = TITLE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !title.is_empty() {
        let _ = window.set_title(&title);
    }
    let Ok(hwnd) = window.hwnd().map(|h| h.0 as isize) else {
        return;
    };
    let _ = window.run_on_main_thread(move || {
        let window = HWND(hwnd as *mut _);
        // SAFETY: on the thread of the window. The handler takes itself off when it closes.
        if unsafe { SetWindowSubclass(window, Some(on_message), SUBCLASS_ID, 0) }.as_bool() {
            WINDOW.store(hwnd, Ordering::Release);
            // The window may be on the taskbar already, and then Windows does not tell again.
            show_buttons(window, true);
        }
    });
}

/// Shows "pause" while a song plays, and no usable buttons without a song.
pub fn show_playback(has_song: bool, playing: bool) {
    let had_song = HAS_SONG.swap(has_song, Ordering::Relaxed);
    let was_playing = PLAYING.swap(playing, Ordering::Relaxed);
    let hwnd = WINDOW.load(Ordering::Acquire);
    if hwnd == 0 || (had_song, was_playing) == (has_song, playing) {
        return;
    }
    // SAFETY: a window that is gone only makes this fail.
    let _ = unsafe {
        PostMessageW(Some(HWND(hwnd as *mut _)), playback_message(), WPARAM(0), LPARAM(0))
    };
}

fn title_of(song: Option<&str>, artist: Option<&str>) -> String {
    match (song.filter(|s| !s.is_empty()), artist.filter(|a| !a.is_empty())) {
        (Some(song), Some(artist)) => format!("{song} – {artist}"),
        (Some(song), None) => song.to_string(),
        _ => "Spox".to_string(),
    }
}

/// Windows shows the title of the window above its preview.
pub fn show_song(song: Option<&str>, artist: Option<&str>) {
    let title = title_of(song, artist);
    {
        let mut shown = TITLE.lock().unwrap_or_else(|e| e.into_inner());
        if *shown == title {
            return;
        }
        shown.clone_from(&title);
    }
    if let Some(window) = APP.get().and_then(|app| app.get_webview_window("main")) {
        let _ = window.set_title(&title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_named_after_the_song() {
        assert_eq!(title_of(Some("İltimas"), Some("Sıla")), "İltimas – Sıla");
        assert_eq!(title_of(Some("İltimas"), Some("")), "İltimas");
        assert_eq!(title_of(None, None), "Spox");
    }

    #[test]
    fn the_shapes_look_like_their_buttons() {
        let size = 16;
        let at = |glyph: Glyph, x: usize, y: usize| glyph.alpha(size)[y * size as usize + x];
        // A pause sign is open in the middle, a play sign is not.
        assert_eq!((at(Glyph::Pause, 5, 8), at(Glyph::Pause, 8, 8)), (255, 0));
        assert_eq!(at(Glyph::Play, 8, 8), 255);
        // The bar is on the right for "next" and on the left for "previous".
        assert!(at(Glyph::Next, 12, 3) > at(Glyph::Next, 3, 3));
        assert!(at(Glyph::Previous, 3, 3) > at(Glyph::Previous, 12, 3));
        // Nothing touches the edge.
        for glyph in [Glyph::Previous, Glyph::Play, Glyph::Pause, Glyph::Next] {
            assert!((0..16).all(|i| at(glyph, 0, i) == 0 && at(glyph, 15, i) == 0));
        }
    }

    #[test]
    fn windows_takes_the_icons() {
        for light in [true, false] {
            assert!(Icons::draw(light).is_ok());
        }
    }
}
