//! macOS counterparts of the Win32 code in `system/mod.rs`.

use std::io::ErrorKind;
use std::path::PathBuf;

/// True while a Mac runs on its battery.
pub fn is_on_battery() -> bool {
    // Returned on mains power, and by Macs without a battery.
    const TIME_REMAINING_UNLIMITED: f64 = -2.0;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPSGetTimeRemainingEstimate() -> f64;
    }

    // SAFETY: takes no arguments and only returns a number.
    unsafe { IOPSGetTimeRemainingEstimate() != TIME_REMAINING_UNLIMITED }
}

/// Memory of the Spox process, as Activity Monitor shows it. WebKit runs the page in processes
/// that belong to launchd, not to Spox, so those cannot be counted from here.
pub fn core_memory_bytes() -> u64 {
    const RUSAGE_INFO_V0: i32 = 0;

    #[repr(C)]
    struct RusageInfoV0 {
        uuid: [u8; 16],
        user_time: u64,
        system_time: u64,
        pkg_idle_wkups: u64,
        interrupt_wkups: u64,
        pageins: u64,
        wired_size: u64,
        resident_size: u64,
        phys_footprint: u64,
        proc_start_abstime: u64,
        proc_exit_abstime: u64,
    }

    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut RusageInfoV0) -> i32;
    }

    // SAFETY: `info` has the layout that flavor V0 fills in, and all-zero bytes are valid for it.
    unsafe {
        let mut info: RusageInfoV0 = std::mem::zeroed();
        if proc_pid_rusage(std::process::id() as i32, RUSAGE_INFO_V0, &mut info) == 0 {
            info.phys_footprint
        } else {
            0
        }
    }
}

fn launch_agent_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Library/LaunchAgents/dev.ripperxox.spox.plist"))
}

pub fn get_autostart_enabled() -> bool {
    launch_agent_path().is_some_and(|path| path.exists())
}

pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    let path = launch_agent_path().ok_or("Kullanıcı klasörü bulunamadı")?;
    if !enabled {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("Başlangıç kaydı silinemedi: {e}"))
            }
            _ => Ok(false),
        };
    }

    let exe = std::env::current_exe().map_err(|e| format!("Uygulama yolu okunamadı: {e}"))?;
    let exe = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;");
    // Without `Interactive`, launchd may slow the app down like a background job.
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.ripperxox.spox</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Başlangıç kaydı yazılamadı: {e}"))?;
    }
    std::fs::write(&path, plist).map_err(|e| format!("Başlangıç kaydı yazılamadı: {e}"))?;
    Ok(true)
}
