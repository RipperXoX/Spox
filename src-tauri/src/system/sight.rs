//! Tells the page when nobody can see it. WebView2 calls a page visible, and draws it at the full
//! rate of the screen, even while its window is minimized or lies behind others.

/// The edges of a window on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Area {
    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// What is left of this area next to `other`.
    fn without(self, other: Self) -> Vec<Self> {
        let top = other.top.clamp(self.top, self.bottom);
        let bottom = other.bottom.clamp(top, self.bottom);
        let left = other.left.clamp(self.left, self.right);
        let right = other.right.clamp(left, self.right);
        [
            Self { bottom: top, ..self },
            Self { top: bottom, ..self },
            Self { top, bottom, right: left, ..self },
            Self { top, bottom, left: right, ..self },
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect()
    }
}

/// Whether the areas above leave nothing of this one.
fn is_covered(area: Area, above: impl IntoIterator<Item = Area>) -> bool {
    let mut seen = vec![area];
    for other in above {
        seen = seen.into_iter().flat_map(|part| part.without(other)).collect();
        if seen.is_empty() {
            return true;
        }
    }
    false
}

#[cfg(windows)]
pub async fn watch(app: tauri::AppHandle) {
    use std::collections::HashMap;
    use std::time::Duration;
    use tauri::{Emitter, Manager};

    const LOOK_EVERY: Duration = Duration::from_millis(500);

    #[derive(Clone, serde::Serialize)]
    struct Sight<'a> {
        window: &'a str,
        hidden: bool,
    }

    let mut known: HashMap<String, bool> = HashMap::new();
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        let windows = app.webview_windows();
        known.retain(|label, _| windows.contains_key(label));
        for (label, window) in &windows {
            let Ok(handle) = window.hwnd() else { continue };
            let hidden = is_out_of_sight(handle.0);
            // A page that has just opened takes itself for visible.
            if known.insert(label.clone(), hidden).unwrap_or(false) != hidden {
                let _ = app.emit("spox://sight", Sight { window: label, hidden });
            }
        }
    }
}

#[cfg(windows)]
fn is_out_of_sight(handle: *mut std::ffi::c_void) -> bool {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongW, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_HWNDPREV, WS_EX_LAYERED,
        WS_EX_TRANSPARENT,
    };

    /// Windows come and go while they are counted, so the way up must not become endless.
    const MOST_WINDOWS: usize = 2_000;

    // SAFETY: The calls only read, into memory of this function that is as large as they are told.
    // A window that is gone in the meantime makes them fail.
    unsafe {
        let shows = |window: HWND| {
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
            IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() && cloaked == 0
        };
        let area = |window: HWND| {
            let mut rect = RECT::default();
            let size = size_of::<RECT>() as u32;
            DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut rect).cast(), size)
                .ok()
                .map(|()| Area { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom })
        };
        let own = HWND(handle);
        if !shows(own) {
            return true;
        }
        let Some(own_area) = area(own) else { return false };
        let mut next = own;
        let above = std::iter::from_fn(|| {
            next = GetWindow(next, GW_HWNDPREV).ok()?;
            Some(next)
        })
        .take(MOST_WINDOWS)
        // One can see through these.
        .filter(|window| GetWindowLongW(*window, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) == 0)
        .filter(|window| shows(*window))
        .filter_map(area);
        is_covered(own_area, above)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn area(left: i32, top: i32, right: i32, bottom: i32) -> Area {
        Area { left, top, right, bottom }
    }

    const OWN: Area = area(100, 100, 300, 200);

    #[test]
    fn a_larger_window_covers_it() {
        assert!(is_covered(OWN, [area(0, 0, 1920, 1080)]));
        assert!(is_covered(OWN, [OWN]));
    }

    #[test]
    fn a_strip_that_stays_free_is_seen() {
        assert!(!is_covered(OWN, []));
        assert!(!is_covered(OWN, [area(0, 0, 299, 1080)]));
        assert!(!is_covered(OWN, [area(150, 120, 250, 180)]));
        assert!(!is_covered(OWN, [area(300, 0, 900, 900)]));
    }

    #[test]
    fn several_windows_cover_it_together() {
        assert!(is_covered(OWN, [area(0, 0, 200, 500), area(200, 0, 400, 150), area(190, 150, 400, 500)]));
        assert!(!is_covered(OWN, [area(0, 0, 200, 500), area(201, 0, 400, 500)]));
    }
}
