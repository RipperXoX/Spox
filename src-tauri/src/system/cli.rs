//! `spox next`, `spox volume 40` and the like. The command goes to the Spox that is open, also when
//! only its tray icon is left, and the answer is printed in the terminal.
//!
//! They talk through a named pipe, or a socket file on macOS, that only this user can write to.

use std::io::{Read, Write};
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{change_from_anywhere, dispatch_playback_action, MediaKeyPayload, MEDIA_KEY_EVENT};
use crate::commands::AppState;
use crate::i18n::{tr, tr_with};

const HELP: &str = "Spox'u terminalden yönet:

  spox play-pause          Oynat veya duraklat
  spox play | pause        Oynat | duraklat
  spox next | previous     Sonraki | önceki şarkı
  spox volume 40           Sesi 40 yap (volume +5 ve volume -5 de olur)
  spox mute                Sessize al veya sesi aç
  spox like                Çalan şarkıyı beğen
  spox now-playing         Çalan şarkıyı yaz
  spox <Spotify bağlantısı>  Şarkıyı, albümü veya listeyi çal";
const NOT_OPEN: &str = "Spox açık değil. Önce Spox'u aç.";
const LONGEST_REQUEST: u64 = 2_000;

/// A link that Spox was opened with. It plays once Spox is connected.
static LINK_TO_PLAY: Mutex<Option<String>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
enum Wanted {
    Playback(&'static str),
    Volume(VolumeChange),
    Mute,
    Like,
    NowPlaying,
    Link(String),
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VolumeChange {
    To(u8),
    By(i16),
}

impl VolumeChange {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim_end_matches('%');
        if text.starts_with(['+', '-']) {
            return text.parse().ok().filter(|by: &i16| by.abs() <= 100).map(Self::By);
        }
        text.parse().ok().filter(|to| *to <= 100).map(Self::To)
    }

    pub fn from(self, now: u8) -> u8 {
        match self {
            Self::To(volume) => volume,
            Self::By(change) => (i16::from(now) + change).clamp(0, 100) as u8,
        }
    }
}

/// `None` when Spox was simply opened. Words it does not know come from Windows or the updater.
fn parse(words: &[String]) -> Option<Result<Wanted, String>> {
    let first = words.first()?.trim();
    Some(Ok(match first.to_ascii_lowercase().as_str() {
        "play-pause" | "toggle" => Wanted::Playback("toggle"),
        "play" if words.len() == 1 => Wanted::Playback("play"),
        "play" => return parse(&words[1..]).filter(|next| matches!(next, Ok(Wanted::Link(_)))),
        "pause" => Wanted::Playback("pause"),
        "next" => Wanted::Playback("next"),
        "previous" | "prev" => Wanted::Playback("previous"),
        "volume" => {
            let change = words.get(1).and_then(|text| VolumeChange::parse(text));
            return Some(change.map(Wanted::Volume).ok_or_else(|| {
                tr("Sesi 0 ile 100 arasında bir sayıyla yaz, örneğin: spox volume 40").to_string()
            }));
        }
        "mute" => Wanted::Mute,
        "like" => Wanted::Like,
        "now-playing" | "now" => Wanted::NowPlaying,
        "help" | "--help" | "-h" => Wanted::Help,
        _ if crate::audio::links::is_link(first) => Wanted::Link(first.to_string()),
        _ => return None,
    }))
}

/// Runs a command from the terminal and returns the exit code. `None` means that Spox has to open.
pub fn run_from_terminal() -> Option<i32> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let _ = parse(&words)?;
    crate::i18n::use_saved_on_disk();
    let (text, failed) = match parse(&words)? {
        Ok(Wanted::Help) => (tr(HELP).to_string(), false),
        Err(problem) => (problem, true),
        Ok(wanted) => match (ask(&words), wanted) {
            (Some(answer), _) => match answer.strip_prefix('!') {
                Some(problem) => (problem.to_string(), true),
                None => (answer, false),
            },
            (None, Wanted::Link(link)) => {
                *LINK_TO_PLAY.lock().unwrap_or_else(|e| e.into_inner()) = Some(link);
                return None;
            }
            (None, _) => (tr(NOT_OPEN).to_string(), true),
        },
    };
    print(&text);
    Some(i32::from(failed))
}

/// The answer of the Spox that is open. One that starts with `!` is a problem.
fn ask(words: &[String]) -> Option<String> {
    let mut line = connect()?;
    let request = serde_json::to_string(words).ok()?;
    line.write_all(format!("{request}\n").as_bytes()).ok()?;
    let mut answer = String::new();
    line.read_to_string(&mut answer).ok()?;
    Some(answer)
}

#[cfg(windows)]
fn address() -> String {
    format!(r"\\.\pipe\spox-{}", std::env::var("USERNAME").unwrap_or_default())
}

#[cfg(windows)]
fn connect() -> Option<std::fs::File> {
    const ALL_PIPES_BUSY: i32 = 231;
    for _ in 0..20 {
        match std::fs::File::options().read(true).write(true).open(address()) {
            Ok(pipe) => return Some(pipe),
            Err(e) if e.raw_os_error() == Some(ALL_PIPES_BUSY) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
    None
}

#[cfg(unix)]
fn address() -> std::path::PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Spox").join("control.sock")
}

#[cfg(unix)]
fn connect() -> Option<std::os::unix::net::UnixStream> {
    std::os::unix::net::UnixStream::connect(address()).ok()
}

/// Waits for commands as long as Spox is open.
#[cfg(windows)]
pub async fn listen(app: AppHandle) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut first = true;
    loop {
        let made = ServerOptions::new().first_pipe_instance(first).create(address());
        let pipe = match made {
            Ok(pipe) => pipe,
            Err(e) => return log::warn!("terminal commands: {e}"),
        };
        first = false;
        if pipe.connect().await.is_ok() {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { answer(&app, pipe).await });
        }
    }
}

#[cfg(unix)]
pub async fn listen(app: AppHandle) {
    // Left behind by a Spox that did not end by itself. A second one never gets this far.
    let _ = std::fs::remove_file(address());
    let listener = match tokio::net::UnixListener::bind(address()) {
        Ok(listener) => listener,
        Err(e) => return log::warn!("terminal commands: {e}"),
    };
    while let Ok((socket, _)) = listener.accept().await {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { answer(&app, socket).await });
    }
}

async fn answer(app: &AppHandle, mut line: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin) {
    let mut request = Vec::new();
    let read = async {
        let mut one = [0u8; 1];
        while (request.len() as u64) < LONGEST_REQUEST
            && line.read(&mut one).await.is_ok_and(|n| n == 1)
            && one[0] != b'\n'
        {
            request.push(one[0]);
        }
    };
    if tokio::time::timeout(std::time::Duration::from_secs(3), read).await.is_err() {
        return;
    }
    let words: Vec<String> = serde_json::from_slice(&request).unwrap_or_default();
    let answer = match parse(&words) {
        Some(Ok(wanted)) => carry_out(app, wanted).await,
        _ => Err(HELP.to_string()),
    };
    let text = answer.unwrap_or_else(|problem| format!("!{problem}"));
    let _ = line.write_all(text.as_bytes()).await;
    let _ = line.flush().await;
    // On Windows what was not read yet is lost when this end closes.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), line.read(&mut [0u8; 1])).await;
}

async fn carry_out(app: &AppHandle, wanted: Wanted) -> Result<String, String> {
    let state = app.state::<AppState>();
    let done = |text: &str| Ok(text.to_string());
    match wanted {
        Wanted::Playback(action) => {
            dispatch_playback_action(app, action).await;
            done(tr("Tamam"))
        }
        Wanted::Volume(change) => {
            super::change_volume(app, change).await;
            done(tr("Tamam"))
        }
        Wanted::Mute => {
            change_from_anywhere(app, "mute").await;
            done(tr("Tamam"))
        }
        Wanted::Like => {
            let song = state.obs.current_song(&state.audio).await;
            let title = song.title.ok_or_else(|| tr("Şu an çalan bir şarkı yok."))?;
            change_from_anywhere(app, "like").await;
            Ok(tr_with("Beğenildi: {0}", &[&title]))
        }
        Wanted::NowPlaying => {
            let song = state.obs.current_song(&state.audio).await;
            let title = song.title.ok_or_else(|| tr("Şu an çalan bir şarkı yok."))?;
            let artist = song.artist.unwrap_or_default();
            let paused = if song.is_playing { "" } else { tr(" (duraklatıldı)") };
            Ok(format!("{artist} - {title}{paused}"))
        }
        Wanted::Link(link) => {
            play_link(app, link).await?;
            done(tr("Çalınıyor"))
        }
        Wanted::Help => done(tr(HELP)),
    }
}

/// The page plays it with whatever engine is chosen. Without a page only the local one is left.
async fn play_link(app: &AppHandle, link: String) -> Result<(), String> {
    if app.get_webview_window("main").is_some() {
        return app
            .emit(MEDIA_KEY_EVENT, MediaKeyPayload { action: format!("open:{link}") })
            .map_err(|e| e.to_string());
    }
    let state = app.state::<AppState>();
    let uri = state.audio.playable_uri(&link).await?;
    crate::commands::playback::play_link_here(app, &state, uri).await
}

/// Plays the link that Spox was opened with.
pub async fn play_first_link(app: AppHandle) {
    let link = LINK_TO_PLAY.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(link) = link else { return };
    let state = app.state::<AppState>();
    if state.audio.wait_until_running(std::time::Duration::from_secs(60)).await {
        // The page starts at the same time and restores the last song first.
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        if let Err(e) = play_link(&app, link).await {
            log::warn!("link from the terminal: {e}");
        }
    }
}

/// Spox has no console of its own, so it borrows that of the terminal. Output that goes to a file
/// or another program is already set.
#[cfg(windows)]
fn print(text: &str) {
    use std::os::windows::io::IntoRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_DISK, FILE_TYPE_PIPE};
    use windows::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
    };

    // SAFETY: these calls take no pointers, and the console handle stays open until Spox ends.
    unsafe {
        let redirected = GetStdHandle(STD_OUTPUT_HANDLE)
            .is_ok_and(|out| !out.is_invalid() && matches!(GetFileType(out), FILE_TYPE_DISK | FILE_TYPE_PIPE));
        if !redirected && AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            if let Ok(console) = std::fs::File::options().read(true).write(true).open("CONOUT$") {
                let _ = SetStdHandle(STD_OUTPUT_HANDLE, HANDLE(console.into_raw_handle()));
            }
        }
    }
    let _ = writeln!(std::io::stdout(), "{text}");
}

#[cfg(unix)]
fn print(text: &str) {
    let _ = writeln!(std::io::stdout(), "{text}");
}

/// A small file in a folder that Windows looks in for commands, so `spox` works in every terminal.
#[cfg(windows)]
fn shim() -> Option<std::path::PathBuf> {
    Some(dirs::data_local_dir()?.join("Microsoft").join("WindowsApps").join("spox.cmd"))
}

#[cfg(windows)]
fn shim_text(exe: &str, local: &str) -> String {
    // Written with the variable, as a user name may have letters this file cannot hold.
    let exe = match exe.strip_prefix(local) {
        Some(rest) => format!("%LOCALAPPDATA%{rest}"),
        None => exe.to_string(),
    };
    format!("@\"{exe}\" %*\r\n")
}

#[tauri::command]
pub fn is_terminal_command_set() -> bool {
    #[cfg(windows)]
    return shim().is_some_and(|path| path.is_file());
    #[cfg(not(windows))]
    false
}

#[tauri::command]
pub fn set_terminal_command(enabled: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let path = shim().ok_or("Kullanıcı klasörü bulunamadı.")?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let local = dirs::data_local_dir().unwrap_or_default();
            let text = shim_text(&exe.to_string_lossy(), &local.to_string_lossy());
            std::fs::write(&path, text).map_err(|e| format!("Komut eklenemedi: {e}"))?;
        } else if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| format!("Komut kaldırılamadı: {e}"))?;
        }
    }
    let _ = enabled;
    Ok(is_terminal_command_set())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Option<Result<Wanted, String>> {
        parse(&line.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn reads_the_commands() {
        assert_eq!(read("play-pause"), Some(Ok(Wanted::Playback("toggle"))));
        assert_eq!(read("Next"), Some(Ok(Wanted::Playback("next"))));
        assert_eq!(read("volume 40"), Some(Ok(Wanted::Volume(VolumeChange::To(40)))));
        assert_eq!(read("volume -5"), Some(Ok(Wanted::Volume(VolumeChange::By(-5)))));
        assert!(matches!(read("volume 140"), Some(Err(_))));
        assert!(matches!(read("volume"), Some(Err(_))));
        let link = "https://open.spotify.com/track/2JRo0gjbX4GrCqBYdRohoo?si=x";
        assert_eq!(read(link), Some(Ok(Wanted::Link(link.to_string()))));
        assert_eq!(read(&format!("play {link}")), Some(Ok(Wanted::Link(link.to_string()))));
    }

    #[test]
    fn opens_as_usual_without_a_command() {
        assert_eq!(read(""), None);
        assert_eq!(read("--updated"), None);
        assert_eq!(read("play something"), None);
    }

    #[test]
    fn keeps_the_volume_in_range() {
        assert_eq!(VolumeChange::By(-30).from(20), 0);
        assert_eq!(VolumeChange::By(30).from(90), 100);
        assert_eq!(VolumeChange::To(7).from(90), 7);
    }

    #[cfg(windows)]
    #[test]
    fn the_command_file_has_no_letters_of_the_user_name() {
        let text = shim_text(r"C:\Users\Işıl\AppData\Local\Spox\spox.exe", r"C:\Users\Işıl\AppData\Local");
        assert_eq!(text, "@\"%LOCALAPPDATA%\\Spox\\spox.exe\" %*\r\n");
    }
}
