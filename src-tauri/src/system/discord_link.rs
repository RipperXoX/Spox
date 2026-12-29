//! The address with which Discord opens Spox when somebody presses join there and Spox is closed.
//! What to join comes later through the pipe, so nothing from outside reaches the command line.
//! On macOS the address is in the Info.plist of the app.

#[cfg(windows)]
pub fn set_known(wanted: bool) {
    use crate::extras::discord::APP_ID;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows_core::HSTRING;

    let key = format!("Software\\Classes\\discord-{APP_ID}");
    if !wanted {
        // SAFETY: the text lives until the call returns.
        let gone = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&key)) };
        if gone != ERROR_SUCCESS && gone != ERROR_FILE_NOT_FOUND {
            log::warn!("the address for Discord stays: {gone:?}");
        }
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let command = format!("\"{}\"", exe.display());
    let values = [
        (key.clone(), "", "URL:Spox"),
        (key.clone(), "URL Protocol", ""),
        (format!("{key}\\shell\\open\\command"), "", command.as_str()),
    ];
    for (key, name, value) in values {
        let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let size = std::mem::size_of_val(value.as_slice()) as u32;
        // SAFETY: the texts live until the call returns, and `size` is that of `value` in bytes.
        let set = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                &HSTRING::from(name),
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                size,
            )
        };
        if set != ERROR_SUCCESS {
            log::warn!("Discord cannot open Spox: {set:?}");
            return;
        }
    }
}

#[cfg(not(windows))]
pub fn set_known(_wanted: bool) {}
