//! Runs Soloist, Spotify's own small player, in the background and talks to its control socket.
//!
//! Spotify does not allow shipping Soloist with an app and every user needs a personal API key.
//! So Spox gets it from Spotify when the user asks for it, or unpacks what the user downloaded,
//! and hands the key over. Spox never keeps the key.

pub mod settings;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

use crate::cache::history::PlayedBy;
use crate::commands::AppState;
use crate::spotify::TrackItem;
use settings::SoloistSettings;

/// The name in Spotify's device list.
const DEVICE_NAME: &str = "Spox Soloist";
/// Carries Soloist's own messages, and `{"type": "stopped", "error": …}` when it ends by itself.
pub const EVENT: &str = "spox://soloist";
/// Spotify offers no Soloist for Intel Macs.
const SUPPORTED: bool = cfg!(any(windows, all(target_os = "macos", target_arch = "aarch64")));
const EXE_NAME: &str = if cfg!(windows) { "soloist.exe" } else { "soloist" };
const ARCHIVE_PREFIX: &str =
    if cfg!(windows) { "soloist_release_windows_x86_64" } else { "soloist_release_osx_arm64" };
/// Where Spotify's download page links to.
const DOWNLOAD_URL: &str = if cfg!(windows) {
    "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip"
} else {
    "https://soloist-builds.spotifycdn.com/soloist_release_osx_arm64.tar.gz"
};
/// The archives have about 11 MB.
const MAX_DOWNLOAD_BYTES: u64 = 100 * 1024 * 1024;
/// Safari turns a `.tar.gz` into a `.tar` by itself.
const ARCHIVE_ENDINGS: &[&str] = if cfg!(windows) { &[".zip"] } else { &[".gz", ".tar"] };
/// Spotify's builds stop working this long after their build date.
const BUILD_LIFETIME_DAYS: i64 = 90;
const EXIT_EXPIRED: i32 = 10;
const CACHE_MB: &str = "512";
const START_TIMEOUT: Duration = Duration::from_secs(15);

const EXPIRED: &str = "Soloist'in bu sürümünün süresi doldu. Yenisini indir.";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoloistStatus {
    pub supported: bool,
    pub installed: bool,
    pub key_saved: bool,
    pub running: bool,
    pub logged_in: bool,
    pub device_id: Option<String>,
    pub expires_in_days: Option<i64>,
    pub error: Option<String>,
}

#[derive(Default)]
struct Session {
    running: bool,
    logged_in: bool,
    active: bool,
    playing: bool,
    volume: u8,
    device_id: Option<String>,
    error: Option<String>,
}

struct Process {
    commands: mpsc::UnboundedSender<String>,
    stop: oneshot::Sender<()>,
    task: tauri::async_runtime::JoinHandle<()>,
}

pub struct Soloist {
    dir: PathBuf,
    process: tokio::sync::Mutex<Option<Process>>,
    session: Mutex<Session>,
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

impl Soloist {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            process: tokio::sync::Mutex::new(None),
            session: Mutex::new(Session::default()),
        }
    }

    fn exe(&self) -> PathBuf {
        self.dir.join(EXE_NAME)
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir.join("data")
    }

    fn session(&self) -> std::sync::MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// True while Spotify plays through Soloist, so that media keys go to it.
    pub fn is_active(&self) -> bool {
        let session = self.session();
        session.running && session.active
    }

    pub fn volume(&self) -> u8 {
        self.session().volume
    }

    pub async fn set_volume(&self, percent: u8) -> Result<(), String> {
        let fields = serde_json::Map::from_iter([("volume".to_string(), percent.into())]);
        self.send("set_volume", fields).await
    }

    pub async fn status(&self) -> SoloistStatus {
        let installed = self.exe().is_file();
        let built_at = if installed { built_at(&self.exe()).await } else { None };
        let expires_in_days = built_at.map(|t| days_left(t, chrono::Utc::now().timestamp()));
        let session = self.session();
        SoloistStatus {
            supported: SUPPORTED,
            installed,
            key_saved: self.data_dir().join("credentials").join("api_key").is_file(),
            running: session.running,
            logged_in: session.logged_in,
            device_id: session.device_id.clone(),
            expires_in_days,
            error: session.error.clone(),
        }
    }

    /// Its time says which archives in the download folder have been looked at.
    fn checked_marker(&self) -> PathBuf {
        self.dir.join("checked")
    }

    /// Gets the current version from Spotify and installs it, if it is newer.
    pub async fn download(&self, app: &AppHandle) -> Result<(), String> {
        let unpacked = self.new_folder()?;
        let archive = unpacked.with_extension("archive");
        let result = async {
            fetch(DOWNLOAD_URL, &archive, |percent| {
                let _ = app.emit(EVENT, serde_json::json!({ "type": "download", "percent": percent }));
            })
            .await?;
            self.replace_with(&archive, &unpacked).await
        }
        .await;
        let _ = std::fs::remove_file(&archive);
        let _ = std::fs::remove_dir_all(&unpacked);
        result
    }

    fn new_folder(&self) -> Result<PathBuf, String> {
        let folder = self.dir.join("new");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).map_err(|e| format!("Soloist klasörü açılamadı: {e}"))?;
        Ok(folder)
    }

    /// Unpacks the newest archive in the user's download folder. Does nothing when it is already
    /// installed. Only a program signed by Spotify is accepted.
    pub async fn install_from_downloads(&self) -> Result<(), String> {
        let downloads = dirs::download_dir().ok_or("İndirilenler klasörü bulunamadı.")?;
        let checked_at = std::fs::metadata(self.checked_marker()).and_then(|m| m.modified()).ok();
        let checked_at = checked_at.filter(|_| self.exe().is_file());
        let archive = newest_archive(&downloads, checked_at).map_err(|e| {
            if cfg!(target_os = "macos") {
                "Spox İndirilenler klasörünü okuyamıyor. Sistem Ayarları > Gizlilik ve Güvenlik > \
                 Dosyalar ve Klasörler bölümünden Spox'a izin ver."
                    .to_string()
            } else {
                format!("İndirilenler klasörü okunamadı: {e}")
            }
        })?;
        let Some(archive) = archive else {
            return Ok(());
        };

        let unpacked = self.new_folder()?;
        let result = self.replace_with(&archive, &unpacked).await;
        let _ = std::fs::remove_dir_all(&unpacked);
        result
    }

    async fn replace_with(&self, archive: &Path, unpacked: &Path) -> Result<(), String> {
        let tar = if cfg!(windows) { system32("tar.exe") } else { "/usr/bin/tar".into() };
        let done = hidden(&tar)
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(unpacked)
            .status()
            .await
            .map_err(|e| format!("Soloist arşivi açılamadı: {e}"))?;
        let exe = unpacked.join(EXE_NAME);
        if !done.success() || !exe.is_file() {
            return Err("Soloist arşivi açılamadı. İndirme bitmemiş olabilir.".to_string());
        }
        if !signed_by_spotify(&exe).await {
            return Err("Dosyada Spotify'ın imzası yok, bu yüzden kurulmadı.".to_string());
        }
        if built_at(&exe).await > built_at(&self.exe()).await {
            self.stop().await;
            for entry in std::fs::read_dir(unpacked).map_err(|e| e.to_string())?.flatten() {
                let target = self.dir.join(entry.file_name());
                once_released(|| std::fs::rename(entry.path(), &target))
                    .await
                    .map_err(|e| format!("Soloist kurulamadı: {e}"))?;
            }
        }
        std::fs::write(self.checked_marker(), "").map_err(|e| e.to_string())
    }

    /// Hands the key to Soloist, which keeps it in its own data folder.
    pub async fn save_key(&self, key: &str) -> Result<(), String> {
        let key = checked_key(key)?;
        self.stop().await;
        let mut child = hidden(&self.exe())
            .arg("setup-api-key")
            .arg("-D")
            .arg(self.data_dir())
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Soloist başlatılamadı: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("{key}\n").as_bytes()).await;
        }
        match child.wait().await {
            Ok(status) if status.success() => Ok(()),
            Ok(status) if status.code() == Some(EXIT_EXPIRED) => Err(EXPIRED.to_string()),
            _ => Err("Soloist anahtarı kaydedemedi.".to_string()),
        }
    }

    pub async fn start(
        self: &Arc<Self>,
        app: &AppHandle,
        volume: u8,
        settings: &SoloistSettings,
        output: Option<&str>,
    ) -> Result<(), String> {
        let mut process = self.process.lock().await;
        if process.as_ref().is_some_and(|p| !p.task.inner().is_finished()) {
            return Ok(());
        }
        *self.session() = Session::default();
        settings.write_quality(&self.data_dir());
        let port_file = self.data_dir().join("ws.port");
        let _ = std::fs::remove_file(&port_file);
        let errors = self.dir.join("errors.log");
        let error_output = std::fs::File::create(&errors).map_or_else(|_| Stdio::null(), Stdio::from);

        let mut child = hidden(&self.exe())
            .args(["-n", DEVICE_NAME, "--integrator-name", "Spox"])
            .arg("-D")
            .arg(self.data_dir())
            .arg("-C")
            .arg(self.dir.join("cache"))
            .args(["-z", CACHE_MB, "-w", "127.0.0.1:0"])
            .args(["-i", &volume.min(100).to_string()])
            .args(settings.arguments(output))
            .stderr(error_output)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Soloist başlatılamadı: {e}"))?;
        let guard = end_with_spox(&child);

        let socket = tokio::select! {
            exit = child.wait() => {
                let printed = std::fs::read_to_string(&errors).unwrap_or_default();
                Err(exit_reason(exit.ok().and_then(|s| s.code()), &printed))
            }
            socket = tokio::time::timeout(START_TIMEOUT, connect(&port_file)) => {
                socket.map_err(|_| "Soloist yanıt vermedi.".to_string())
            }
        };
        let mut socket = match socket {
            Ok(socket) => socket,
            Err(error) => {
                self.session().error = Some(error.clone());
                return Err(error);
            }
        };
        // Soloist introduces itself with whether an account is signed in.
        if let Ok(Some(Ok(Message::Text(text)))) =
            tokio::time::timeout(Duration::from_secs(5), socket.next()).await
        {
            self.receive(app, &text);
        }
        let device_id = std::fs::read_to_string(self.data_dir().join(".device_id")).ok();
        {
            let mut session = self.session();
            session.running = true;
            session.device_id = device_id.map(|id| id.trim().to_string());
        }

        let (commands, inbox) = mpsc::unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let me = Arc::clone(self);
        let app = app.clone();
        let task = tauri::async_runtime::spawn(async move {
            let error = me.run(&app, &mut child, socket, inbox, stopped).await;
            let _ = child.kill().await;
            drop(guard);
            *me.session() = Session { error: error.clone(), ..Session::default() };
            app.state::<AppState>().cache.song_plays(PlayedBy::Soloist, false);
            if error.is_some() {
                let _ = app.emit(EVENT, serde_json::json!({ "type": "stopped", "error": error }));
            }
        });
        *process = Some(Process { commands, stop, task });
        Ok(())
    }

    /// Returns why Soloist ended, or `None` when Spox stopped it.
    async fn run(
        &self,
        app: &AppHandle,
        child: &mut Child,
        mut socket: Socket,
        mut inbox: mpsc::UnboundedReceiver<String>,
        mut stopped: oneshot::Receiver<()>,
    ) -> Option<String> {
        loop {
            tokio::select! {
                _ = &mut stopped => {
                    // Otherwise Spotify's servers keep the device as the active one for a while.
                    let leave = serde_json::json!({ "type": "command", "command": "deactivate" });
                    if self.is_active() && socket.send(Message::text(leave.to_string())).await.is_ok() {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                    }
                    return None;
                }
                exit = child.wait() => return Some(exit_reason(exit.ok().and_then(|s| s.code()), "")),
                Some(command) = inbox.recv() => {
                    if socket.send(Message::text(command)).await.is_err() {
                        return Some("Soloist bağlantısı koptu.".to_string());
                    }
                }
                message = socket.next() => match message {
                    Some(Ok(Message::Text(text))) => self.receive(app, &text),
                    Some(Ok(_)) => {}
                    _ => return Some("Soloist bağlantısı koptu.".to_string()),
                },
            }
        }
    }

    fn receive(&self, app: &AppHandle, text: &str) {
        let Ok(message) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let (was_active, active, playing) = {
            let mut session = self.session();
            let was_active = session.active;
            session.apply(&message);
            (was_active, session.active, session.playing)
        };
        let history = &app.state::<AppState>().cache;
        match song_of(&message["item"]).filter(|_| active) {
            Some(song) => {
                let position = message["position"]["position_ms"].as_u64().unwrap_or(u64::MAX);
                history.song_seen(PlayedBy::Soloist, &song, playing, position);
                if position != u64::MAX {
                    history.keep_song(&song, None, position, playing);
                }
            }
            None => {
                history.song_plays(PlayedBy::Soloist, active && playing);
                if !active && was_active {
                    history.song_stopped();
                }
            }
        }
        let _ = app.emit(EVENT, message);
    }

    pub async fn stop(&self) {
        // Held until Soloist has ended: only one at a time can use the data folder.
        let mut process = self.process.lock().await;
        let Some(process) = process.take() else {
            return;
        };
        let _ = process.stop.send(());
        let _ = process.task.await;
    }

    pub async fn send(
        &self,
        command: &str,
        mut fields: serde_json::Map<String, Value>,
    ) -> Result<(), String> {
        fields.insert("type".into(), "command".into());
        fields.insert("command".into(), command.into());
        let process = self.process.lock().await;
        process
            .as_ref()
            .and_then(|p| p.commands.send(Value::Object(fields).to_string()).ok())
            .ok_or_else(|| "Soloist çalışmıyor.".to_string())
    }

    pub async fn media_key(&self, action: &str) {
        let playing = self.session().playing;
        let command = match action {
            "play" => "play",
            "pause" => "pause",
            "toggle" if playing => "pause",
            "toggle" => "play",
            "next" => "skip_next",
            "previous" => "skip_prev",
            _ => return,
        };
        let _ = self.send(command, serde_json::Map::new()).await;
    }

    /// Deletes the program, its cache, the key and the signed-in session.
    pub async fn remove(&self) -> Result<(), String> {
        self.stop().await;
        *self.session() = Session::default();
        if !self.dir.exists() {
            return Ok(());
        }
        once_released(|| std::fs::remove_dir_all(&self.dir))
            .await
            .map_err(|e| format!("Soloist kaldırılamadı: {e}"))
    }
}

impl Session {
    fn apply(&mut self, message: &Value) {
        if let Some(active) = message["is_active"].as_bool() {
            self.active = active;
        }
        if let Some(logged_in) = message["logged_in"].as_bool() {
            self.logged_in = logged_in;
        }
        if let Some(volume) = message["volume"].as_u64() {
            self.volume = volume.min(100) as u8;
        }
        if message["type"] == "playback_state" {
            self.playing = matches!(message["status"].as_str(), Some("playing" | "buffering"));
        }
    }
}

/// Reads the song in Soloist's description of what plays.
pub fn song_of(item: &Value) -> Option<TrackItem> {
    let uri = item["uri"].as_str()?;
    let about = &item["decorations"];
    let text = |value: &Value| value.as_str().unwrap_or("").to_string();
    let name_of = |entity: &Value| text(&entity["decorations"]["identity"]["name"]);
    let cover_of = |about: &Value| {
        let covers = about["visual_identity"]["cover"].as_array()?;
        let cover = covers.iter().find(|c| c["size"] == "large").or(covers.last())?;
        Some(cover["url"].as_str()?.to_string())
    };
    let album = &about["parent"]["entity"];
    let creators = about["creators"].as_array().map_or(&[][..], Vec::as_slice);
    let ratings = about["playback"]["content_ratings"].as_array();
    Some(TrackItem {
        id: uri.rsplit(':').next()?.to_string(),
        uri: uri.to_string(),
        name: text(&about["identity"]["name"]),
        artists: creators.iter().map(|c| name_of(&c["entity"])).collect(),
        artist_uris: creators.iter().map(|c| text(&c["entity"]["uri"])).collect(),
        album_name: name_of(album),
        album_uri: album["uri"].as_str().map(str::to_string),
        album_image_url: cover_of(about).or_else(|| cover_of(&album["decorations"])),
        duration_ms: about["playback"]["duration_ms"].as_u64()?,
        explicit: ratings.is_some_and(|r| r.iter().any(|r| r == "explicit")),
        added_by: None,
        added_by_id: None,
        added_at: None,
    })
}

fn exit_reason(code: Option<i32>, printed: &str) -> String {
    let error = printed.lines().find_map(|line| line.strip_prefix("Error: "));
    match (code, error) {
        (Some(EXIT_EXPIRED), _) => EXPIRED.to_string(),
        (_, Some(error)) => format!("Soloist kapandı: {error}"),
        (Some(code), None) => format!("Soloist kapandı (kod {code})."),
        (None, None) => "Soloist kapandı.".to_string(),
    }
}

async fn fetch(url: &str, target: &Path, progress: impl Fn(u64)) -> Result<(), String> {
    let failed = |_: reqwest::Error| "Soloist indirilemedi. İnternet bağlantını kontrol et.".to_string();
    let client = reqwest::Client::builder()
        .https_only(!cfg!(test))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(failed)?;
    let mut response =
        client.get(url).send().await.and_then(|r| r.error_for_status()).map_err(failed)?;
    let total = response.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(target).map_err(|e| format!("Soloist kaydedilemedi: {e}"))?;
    let (mut done, mut shown) = (0, 0);
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        done += chunk.len() as u64;
        if done > MAX_DOWNLOAD_BYTES {
            return Err("Soloist dosyası beklenenden çok büyük, indirme durduruldu.".to_string());
        }
        std::io::Write::write_all(&mut file, &chunk)
            .map_err(|e| format!("Soloist kaydedilemedi: {e}"))?;
        let percent = (done * 100).checked_div(total).unwrap_or(0).min(100);
        if percent > shown {
            shown = percent;
            progress(percent);
        }
    }
    Ok(())
}

/// Soloist writes the port it chose into its data folder once it listens.
async fn connect(port_file: &Path) -> Socket {
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let Some(port) = std::fs::read_to_string(port_file)
            .ok()
            .and_then(|text| text.trim().parse::<u16>().ok())
        else {
            continue;
        };
        if let Ok((socket, _)) =
            tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}")).await
        {
            return socket;
        }
    }
}

/// Windows keeps the files of a program locked for a moment after it has ended.
async fn once_released(action: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..20 {
        if action().is_ok() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    action()
}

async fn built_at(exe: &Path) -> Option<i64> {
    let output = hidden(exe).arg("--version").output().await.ok()?;
    build_time(&String::from_utf8_lossy(&output.stdout))
}

/// `soloist 2.1.1.14 build 1798178463 (20261225) …`
fn build_time(version: &str) -> Option<i64> {
    version.split_once(" build ")?.1.split_whitespace().next()?.parse().ok()
}

/// Rounds down, so a version that has run out has fewer than 0 days left.
fn days_left(built: i64, now: i64) -> i64 {
    (built + BUILD_LIFETIME_DAYS * 86_400 - now).div_euclid(86_400)
}

fn checked_key(key: &str) -> Result<&str, String> {
    let key = key.trim();
    if key.is_empty() || key.contains(char::is_whitespace) {
        return Err("Anahtarı boşluk olmadan, eksiksiz yapıştır.".to_string());
    }
    if key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(
            "Bu bir Client ID'ye benziyor. Soloist'in anahtarı ayrı bir sayfada oluşturulur."
                .to_string(),
        );
    }
    Ok(key)
}

fn newest_archive(
    downloads: &Path,
    newer_than: Option<std::time::SystemTime>,
) -> std::io::Result<Option<PathBuf>> {
    Ok(std::fs::read_dir(downloads)?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.starts_with(ARCHIVE_PREFIX) && ARCHIVE_ENDINGS.iter().any(|end| name.ends_with(end))
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .filter(|(modified, _)| newer_than.is_none_or(|installed| *modified > installed))
        .max()
        .map(|(_, path)| path))
}

fn system32(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&root).join("System32").join(name)
}

/// Spotify's team at Apple, as in the signature of its Mac build.
#[cfg(not(windows))]
const SPOTIFY_REQUIREMENT: &str = "=anchor apple generic \
     and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
     and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
     and certificate leaf[subject.OU] = \"2FNC3A47ZF\"";

#[cfg(not(windows))]
async fn signed_by_spotify(exe: &Path) -> bool {
    hidden(Path::new("/usr/bin/codesign"))
        .args(["--verify", "--strict", "-R", SPOTIFY_REQUIREMENT])
        .arg(exe)
        .status()
        .await
        .is_ok_and(|status| status.success())
}

#[cfg(windows)]
async fn signed_by_spotify(exe: &Path) -> bool {
    let powershell = system32("WindowsPowerShell\\v1.0\\powershell.exe");
    let output = hidden(&powershell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$s = Get-AuthenticodeSignature -LiteralPath $env:SPOX_FILE; \
             \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
        ])
        .env("SPOX_FILE", exe)
        // PowerShell 7 puts its own modules here, which this one cannot load.
        .env_remove("PSModulePath")
        .output()
        .await;
    output.is_ok_and(|o| is_spotify_signature(&String::from_utf8_lossy(&o.stdout)))
}

#[cfg(windows)]
fn is_spotify_signature(result: &str) -> bool {
    result.trim().split_once('|').is_some_and(|(status, subject)| {
        status == "Valid" && subject.split(", ").any(|part| part == "O=Spotify AB")
    })
}

/// A command without a console window.
fn hidden(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command
}

/// Windows ends Soloist together with the returned handle, so it also stops when Spox crashes.
#[cfg(windows)]
fn end_with_spox(child: &Child) -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    let process = HANDLE(child.raw_handle()?);
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the job handle is new and owned here, `limits` has the type and size that this
    // information class asks for, and `child` keeps its process handle open.
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, None).ok()?.0);
        let handle = HANDLE(job.as_raw_handle());
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        )
        .ok()?;
        AssignProcessToJobObject(handle, process).ok()?;
        Some(job)
    }
}

/// macOS has nothing like that. A small shell waits for its input to close, which also happens when
/// Spox crashes, and then ends Soloist. Dropping the returned shell ends it without doing that.
#[cfg(not(windows))]
fn end_with_spox(child: &Child) -> Option<Child> {
    hidden(Path::new("/bin/sh"))
        .args(["-c", "read -r _; kill \"$1\"", "sh", &child.id()?.to_string()])
        .stdin(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_build_time() {
        let version = "soloist 2.1.1.14 build 1798178463 (20261225) (gf827bc67b2) (windows/x86_64)";
        assert_eq!(build_time(version), Some(1_798_178_463));
        assert_eq!(build_time("soloist"), None);
    }

    #[test]
    fn counts_the_days_left() {
        let built = 1_798_178_463;
        assert_eq!(days_left(built, built + 3_600), 89);
        assert_eq!(days_left(built, built + 90 * 86_400 - 1), 0);
        assert_eq!(days_left(built, built + 90 * 86_400 + 1), -1);
    }

    #[test]
    fn reads_the_song_that_plays() {
        let named = |uri: &str, name: &str| {
            serde_json::json!({ "entity": { "uri": uri, "decorations": { "identity": { "name": name } } } })
        };
        let mut item = serde_json::json!({
            "uri": "spotify:track:abc",
            "decorations": {
                "identity": { "name": "Song" },
                "creators": [named("spotify:artist:1", "One"), named("spotify:artist:2", "Two")],
                "parent": named("spotify:album:x", "Album"),
                "playback": { "duration_ms": 200_000, "content_ratings": ["explicit"] },
            },
        });
        item["decorations"]["parent"]["entity"]["decorations"]["visual_identity"]["cover"] =
            serde_json::json!([{ "url": "big", "size": "large" }, { "url": "tiny", "size": "small" }]);
        let song = song_of(&item).unwrap();
        assert_eq!((song.id.as_str(), song.name.as_str()), ("abc", "Song"));
        assert_eq!(song.artists, ["One", "Two"]);
        assert_eq!(song.album_image_url.as_deref(), Some("big"));
        assert_eq!((song.duration_ms, song.explicit), (200_000, true));
        // Without a length there is no telling how much of it was heard.
        assert!(song_of(&serde_json::json!({ "uri": "spotify:track:abc" })).is_none());
        assert!(song_of(&Value::Null).is_none());
    }

    #[test]
    fn says_why_soloist_ended() {
        let printed = "Error: cannot create cache directory.\nUse --cache-dir.\n";
        assert_eq!(exit_reason(Some(1), printed), "Soloist kapandı: cannot create cache directory.");
        assert_eq!(exit_reason(Some(1), ""), "Soloist kapandı (kod 1).");
        assert_eq!(exit_reason(Some(EXIT_EXPIRED), "Error: expired"), EXPIRED);
    }

    #[test]
    fn tells_a_client_id_from_a_key() {
        assert!(checked_key("0123456789abcdef0123456789ABCDEF").is_err());
        assert!(checked_key("  ").is_err());
        assert!(checked_key("two parts").is_err());
        assert_eq!(checked_key(" not-a-real-key_1 \r\n"), Ok("not-a-real-key_1"));
    }

    #[cfg(windows)]
    #[test]
    fn accepts_only_spotifys_signature() {
        assert!(is_spotify_signature("Valid|CN=Spotify AB, O=Spotify AB, L=Stockholm, C=SE\r\n"));
        assert!(!is_spotify_signature("HashMismatch|CN=Spotify AB, O=Spotify AB, C=SE"));
        assert!(!is_spotify_signature("Valid|CN=Not Spotify, O=Not Spotify AB, C=SE"));
        assert!(!is_spotify_signature("NotSigned|"));
    }

    #[test]
    fn installs_only_a_newer_archive() {
        let dir = std::env::temp_dir().join(format!("spox-soloist-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let newest = |newer_than| newest_archive(&dir, newer_than).unwrap();
        let ending = ARCHIVE_ENDINGS[0];
        assert_eq!(newest(None), None);
        std::fs::write(dir.join(format!("other{ending}")), "").unwrap();
        std::fs::write(dir.join(format!("{ARCHIVE_PREFIX}{ending}.crdownload")), "").unwrap();
        assert_eq!(newest(None), None);
        let archive = dir.join(format!("{ARCHIVE_PREFIX} (1){ending}"));
        std::fs::write(&archive, "").unwrap();
        assert_eq!(newest(None), Some(archive));
        let later = std::time::SystemTime::now() + Duration::from_secs(60);
        assert_eq!(newest(Some(later)), None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(newest_archive(&dir, None).is_err());
    }

    #[tokio::test]
    async fn downloads_with_progress_and_reports_a_missing_file() {
        use tokio::io::AsyncReadExt;
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/a", server.local_addr().unwrap());
        tokio::spawn(async move {
            for head in ["200 OK\r\nContent-Length: 4", "404 Not Found\r\nContent-Length: 4"] {
                let (mut socket, _) = server.accept().await.unwrap();
                let _ = socket.read(&mut [0; 1024]).await;
                let answer = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\nabcd");
                let _ = socket.write_all(answer.as_bytes()).await;
            }
        });
        let file = std::env::temp_dir().join(format!("spox-soloist-{}", rand::random::<u64>()));
        let last = std::cell::Cell::new(0);
        assert_eq!(fetch(&url, &file, |percent| last.set(percent)).await, Ok(()));
        assert_eq!((std::fs::read(&file).unwrap().as_slice(), last.get()), (&b"abcd"[..], 100));
        assert!(fetch(&url, &file, |_| ()).await.is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn follows_soloists_messages() {
        let mut session = Session::default();
        session.apply(&serde_json::json!({ "type": "auth_state", "logged_in": true, "is_active": false }));
        assert!(session.logged_in && !session.active);
        session.apply(&serde_json::json!({ "type": "playback_state", "status": "playing", "is_active": true }));
        assert!(session.playing && session.active && session.logged_in);
        session.apply(&serde_json::json!({ "type": "position_sync", "position": {} }));
        assert!(session.playing && session.active);
        session.apply(&serde_json::json!({ "type": "device_changed", "is_active": false }));
        assert!(!session.active);
    }
}
