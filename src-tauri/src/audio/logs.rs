//! What librespot says: the log file of this run, the last lines for the settings, and the
//! failures the player asks about.

use super::jam;
use crate::audio::key_retry::LoadFailure;

pub(super) static LAST_LIBRESPOT_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub(super) static LAST_LOAD_FAILURE: std::sync::Mutex<Option<LoadFailure>> = std::sync::Mutex::new(None);
pub(super) static LOG_FILE: std::sync::Mutex<Option<LogFile>> = std::sync::Mutex::new(None);
pub(super) static LIBRESPOT_LOG_RING: std::sync::Mutex<Option<std::collections::VecDeque<String>>> =
    std::sync::Mutex::new(None);

/// Keeps the log of this run and the one before, because a problem that only a restart solves
/// would otherwise leave no trace. It stays on this computer.
pub(super) struct LogFile {
    pub(super) file: std::fs::File,
    pub(super) written: usize,
}

pub(super) const MAX_LOG_FILE_BYTES: usize = 512 * 1024;

impl LogFile {
    fn create(dir: &std::path::Path) -> std::io::Result<Self> {
        let path = dir.join("spox.log");
        let _ = std::fs::rename(&path, dir.join("spox-previous.log"));
        let file = std::fs::File::create(path)?;
        Ok(Self { file, written: 0 })
    }

    fn write(&mut self, line: &str) {
        use std::io::Write;
        if self.written < MAX_LOG_FILE_BYTES && writeln!(self.file, "{line}").is_ok() {
            self.written += line.len() + 1;
        }
    }
}

/// Called once it is clear that no other Spox runs, which would be using the file.
pub fn start_log_file() {
    let Some(dir) = dirs::data_local_dir().map(|dir| dir.join("Spox")) else {
        return;
    };
    let Ok(mut log_file) = LogFile::create(&dir) else {
        return;
    };
    let started = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    log_file.write(&format!("Spox {} {started}", env!("CARGO_PKG_VERSION")));
    for line in get_diagnostic_logs() {
        log_file.write(&line);
    }
    if let Ok(mut guard) = LOG_FILE.lock() {
        *guard = Some(log_file);
    }
}

pub(super) struct LibrespotErrorLogger;

impl log::Log for LibrespotErrorLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        let target = metadata.target();
        let in_jam = jam::plays() && target == "librespot_connect::spirc";
        let most = if in_jam { log::Level::Debug } else { log::Level::Warn };
        metadata.level() <= most && (target.starts_with("librespot") || target.starts_with("spox"))
    }

    fn log(&self, record: &log::Record) {
        // Downloads are kept out of librespot's size limit on purpose (see `downloads`).
        let expected = record.target() == "librespot_core::cache"
            && record.args().to_string().starts_with("limiter could not touch");
        // Of what is only told in a Jam, the commands are enough.
        let chatter =
            || record.level() > log::Level::Warn && !record.args().to_string().starts_with("handling: ");
        if self.enabled(record.metadata()) && !expected && !chatter() {
            if record.level() == log::Level::Debug {
                jam::heard_from_librespot(&record.args().to_string());
            }
            let ts = chrono::Local::now().format("%H:%M:%S");
            let line = format!("[{ts}] [{}] [{}] {}", record.level(), record.target(), record.args());
            if cfg!(debug_assertions) {
                eprintln!("{line}");
            }
            if let Some(failure) = LoadFailure::from_log(&record.args().to_string()) {
                if let Ok(mut guard) = LAST_LOAD_FAILURE.lock() {
                    *guard = Some(failure);
                }
            }
            if record.level() == log::Level::Error {
                if let Ok(mut guard) = LAST_LIBRESPOT_ERROR.lock() {
                    *guard = Some(format!("[{}] {}", record.target(), record.args()));
                }
            }
            if let Ok(mut guard) = LOG_FILE.lock() {
                if let Some(log_file) = guard.as_mut() {
                    log_file.write(&line);
                }
            }
            if let Ok(mut guard) = LIBRESPOT_LOG_RING.lock() {
                let ring = guard.get_or_insert_with(|| std::collections::VecDeque::with_capacity(64));
                if ring.len() >= 60 {
                    ring.pop_front();
                }
                ring.push_back(line);
            }
        }
    }

    fn flush(&self) {}
}

pub(super) static ERROR_LOGGER: LibrespotErrorLogger = LibrespotErrorLogger;

pub fn init_librespot_error_logger() {
    let _ = log::set_logger(&ERROR_LOGGER);
    log::set_max_level(log::LevelFilter::Warn);
}

pub(super) fn last_librespot_error() -> Option<String> {
    LAST_LIBRESPOT_ERROR.lock().ok().and_then(|g| g.clone())
}

pub(super) fn last_load_failure() -> Option<LoadFailure> {
    LAST_LOAD_FAILURE.lock().ok().and_then(|g| *g)
}

pub(super) fn clear_load_failure() {
    if let Ok(mut guard) = LAST_LOAD_FAILURE.lock() {
        *guard = None;
    }
}

pub fn get_diagnostic_logs() -> Vec<String> {
    LIBRESPOT_LOG_RING
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|r| r.iter().cloned().collect()))
        .unwrap_or_default()
}

pub fn clear_diagnostic_logs() {
    if let Ok(mut g) = LIBRESPOT_LOG_RING.lock() {
        if let Some(ring) = g.as_mut() {
            ring.clear();
        }
    }
    if let Ok(mut g) = LAST_LIBRESPOT_ERROR.lock() {
        *g = None;
    }
}
