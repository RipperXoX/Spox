//! The wallpaper of the desktop as a small, soft picture for the theme that lets it through.
//!
//! It is copied from the window that draws it, so programs such as Wallpaper Engine count too, and
//! each screen gives its own. Where that does not work, the picture set in Windows is taken.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use image::{ImageReader, RgbImage};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const WIDTH: u32 = 640;
const BLUR: f32 = 3.0;
/// Text has to stay readable on a white wallpaper, so what is brighter than this is held back.
const BRIGHTEST: f32 = 120.0;

#[derive(Debug, Clone, Serialize)]
pub struct Wallpaper {
    /// Changes with the wallpaper.
    pub key: String,
    pub url: String,
}

/// A screen in the pixels of the desktop.
#[derive(Debug, Clone, Copy, Deserialize)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// What Windows is asked for first, then the copy it keeps of a picture it had to convert.
#[cfg(target_os = "windows")]
fn places() -> Vec<PathBuf> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut places = Vec::new();
    let mut path = [0u16; 1024];
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            Some(path.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let length = path.iter().position(|c| *c == 0).unwrap_or(0);
    // Empty for a desktop of one colour, where the old copy would be wrong.
    if asked.is_ok() && length > 0 {
        places.push(PathBuf::from(String::from_utf16_lossy(&path[..length])));
        if let Some(data) = std::env::var_os("APPDATA") {
            places.push(Path::new(&data).join("Microsoft/Windows/Themes/TranscodedWallpaper"));
        }
    }
    places
}

/// macOS does not tell without a permission of its own.
#[cfg(not(target_os = "windows"))]
fn places() -> Vec<PathBuf> {
    Vec::new()
}

fn key_of(path: &Path) -> Option<String> {
    let about = std::fs::metadata(path).ok()?;
    let changed = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}:{}:{changed}", path.display(), about.len()))
}

fn soften(picture: &RgbImage) -> RgbImage {
    let mut soft = image::imageops::blur(picture, BLUR);
    for pixel in soft.pixels_mut() {
        let [r, g, b] = pixel.0.map(f32::from);
        let light = 0.299 * r + 0.587 * g + 0.114 * b;
        if light > BRIGHTEST {
            let held = (BRIGHTEST + (light - BRIGHTEST) * 0.25) / light;
            pixel.0 = pixel.0.map(|c| (f32::from(c) * held) as u8);
        }
    }
    soft
}

fn read(path: &Path) -> Option<String> {
    let picture = ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    address_of(&picture.thumbnail(WIDTH, WIDTH).to_rgb8())
}

fn address_of(small: &RgbImage) -> Option<String> {
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88)
        .encode_image(&soften(small))
        .ok()?;
    Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
}

/// `None` when it is still the one with the key `known`, an error when there is none.
pub fn wallpaper(known: Option<&str>, screen: Option<Screen>) -> Result<Option<Wallpaper>, String> {
    #[cfg(target_os = "windows")]
    if let Some(small) = screen.and_then(drawn::copy) {
        let mut hash = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(small.as_raw(), &mut hash);
        let key = format!("drawn:{}", std::hash::Hasher::finish(&hash));
        if known == Some(key.as_str()) {
            return Ok(None);
        }
        if let Some(url) = address_of(&small) {
            return Ok(Some(Wallpaper { key, url }));
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = screen;
    for path in places() {
        let Some(key) = key_of(&path) else { continue };
        if known == Some(key.as_str()) {
            return Ok(None);
        }
        if let Some(url) = read(&path) {
            return Ok(Some(Wallpaper { key, url }));
        }
    }
    Err("no wallpaper".to_string())
}

/// A copy of what is drawn on the desktop now, without the icons and the windows on it.
#[cfg(target_os = "windows")]
mod drawn {
    use super::{RgbImage, Screen, WIDTH};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE, HBITMAP, HDC, HGDIOBJ,
        ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible,
    };
    use windows::core::w;

    const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

    /// The window behind the icons. It is inside the one of the desktop since Windows 11 24H2, and
    /// next to it before.
    fn window() -> Option<HWND> {
        unsafe {
            let desktop = FindWindowW(w!("Progman"), None).ok()?;
            if let Ok(inside) = FindWindowExW(Some(desktop), None, w!("WorkerW"), None) {
                if IsWindowVisible(inside).as_bool() {
                    return Some(inside);
                }
            }
            let mut last = None;
            while let Ok(next) = FindWindowExW(None, last, w!("WorkerW"), None) {
                let has_icons = FindWindowExW(Some(next), None, w!("SHELLDLL_DefView"), None).is_ok();
                if IsWindowVisible(next).as_bool() && !has_icons {
                    return Some(next);
                }
                last = Some(next);
            }
            None
        }
    }

    /// A bitmap to draw on, given back when it is no longer needed.
    struct Canvas {
        dc: HDC,
        bitmap: HBITMAP,
        before: HGDIOBJ,
    }

    impl Canvas {
        fn new(like: HDC, width: i32, height: i32) -> Option<Self> {
            unsafe {
                let dc = CreateCompatibleDC(Some(like));
                if dc.is_invalid() {
                    return None;
                }
                let bitmap = CreateCompatibleBitmap(like, width, height);
                if bitmap.is_invalid() {
                    let _ = DeleteDC(dc);
                    return None;
                }
                let before = SelectObject(dc, bitmap.into());
                Some(Self { dc, bitmap, before })
            }
        }
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.before);
                let _ = DeleteObject(self.bitmap.into());
                let _ = DeleteDC(self.dc);
            }
        }
    }

    pub fn copy(screen: Screen) -> Option<RgbImage> {
        if screen.width <= 0 || screen.height <= 0 {
            return None;
        }
        let window = window()?;
        let like = unsafe { GetDC(None) };
        let picture = copy_with(like, window, screen);
        unsafe { ReleaseDC(None, like) };
        // Black is what comes when the window does not let itself be copied.
        picture.filter(|picture| picture.as_raw().iter().any(|c| *c > 8))
    }

    fn copy_with(like: HDC, window: HWND, screen: Screen) -> Option<RgbImage> {
        let width = WIDTH as i32;
        let height = (i64::from(screen.height) * i64::from(width) / i64::from(screen.width)) as i32;
        let small = Canvas::new(like, width, height.max(1))?;
        unsafe {
            let mut area = RECT::default();
            GetWindowRect(window, &mut area).ok()?;
            let all = Canvas::new(like, area.right - area.left, area.bottom - area.top)?;
            if !PrintWindow(window, all.dc, PW_RENDERFULLCONTENT).as_bool() {
                return None;
            }
            SetStretchBltMode(small.dc, HALFTONE);
            StretchBlt(
                small.dc,
                0,
                0,
                width,
                height.max(1),
                Some(all.dc),
                screen.x - area.left,
                screen.y - area.top,
                screen.width,
                screen.height,
                SRCCOPY,
            )
            .ok()
            .ok()?;
        }
        read_out(&small, width, height.max(1))
    }

    fn read_out(canvas: &Canvas, width: i32, height: i32) -> Option<RgbImage> {
        let mut about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // From the top down.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let lines = unsafe {
            GetDIBits(
                canvas.dc,
                canvas.bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut about,
                DIB_RGB_COLORS,
            )
        };
        if lines != height {
            return None;
        }
        let rgb = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        RgbImage::from_raw(width as u32, height as u32, rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a desktop: `cargo test --lib copies_the_desktop -- --ignored --nocapture`
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore]
    fn copies_the_desktop() {
        let screen = Screen { x: 0, y: 0, width: 1920, height: 1080 };
        for _ in 0..5 {
            let start = std::time::Instant::now();
            let copied = drawn::copy(screen).expect("a copy");
            let at = start.elapsed();
            let url = address_of(&copied).unwrap();
            println!("copy {at:?}, all {:?}, {} KB", start.elapsed(), url.len() / 1024);
        }
    }

    #[test]
    fn a_white_wallpaper_is_held_back_and_a_dark_one_is_not() {
        let white = soften(&RgbImage::from_pixel(8, 8, image::Rgb([255, 255, 255])));
        assert!((150..160).contains(&white.get_pixel(4, 4).0[0]));
        let dark = soften(&RgbImage::from_pixel(8, 8, image::Rgb([20, 30, 60])));
        assert_eq!(dark.get_pixel(4, 4).0, [20, 30, 60]);
    }
}
