//! How Soloist should sound. Output, exclusive use and loudness are its own official options. The
//! quality is not: Soloist takes it from its preference file or, once Spotify has moved an account,
//! from the settings Spotify keeps for the device. Both are written, for this device only, and
//! what really plays is always read from Soloist.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::audio::LocalAudioEngine;

const QUALITY_KEYS: [&str; 2] =
    ["audio.play_bitrate_enumeration", "audio.play_bitrate_non_metered_enumeration"];
/// Says which quality Spotify has for which device, so each choice is sent once. One made later in
/// Spotify's own app then stays.
const SENT_FILE: &str = "quality-sent";

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// What Spotify chooses.
    #[default]
    Auto,
    Normal,
    High,
    VeryHigh,
    Lossless,
}

impl Quality {
    fn in_file(self) -> Option<u8> {
        match self {
            Self::Auto => None,
            Self::Normal => Some(2),
            Self::High => Some(3),
            Self::VeryHigh => Some(4),
            Self::Lossless => Some(5),
        }
    }

    /// The same scale, but for the last step.
    fn at_spotify(self) -> u8 {
        match self {
            Self::Lossless => 6,
            other => other.in_file().unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loudness {
    /// Leaves what was chosen before.
    #[default]
    Auto,
    Off,
    Quiet,
    Normal,
    Loud,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SoloistSettings {
    pub quality: Quality,
    pub loudness: Loudness,
    pub exclusive: bool,
}

impl SoloistSettings {
    /// `device` is the name of an output as the rest of Spox knows it.
    pub fn arguments(&self, device: Option<&str>) -> Vec<String> {
        let loudness = match self.loudness {
            Loudness::Auto => "auto",
            Loudness::Off => "off",
            Loudness::Quiet => "quiet",
            Loudness::Normal => "normal",
            Loudness::Loud => "loud",
        };
        let mut arguments = vec!["--volume-normalization".to_string(), loudness.to_string()];
        if self.exclusive {
            arguments.push("--exclusive".to_string());
        }
        if let Some(id) = device.and_then(output_id) {
            arguments.extend(["--audio-device".to_string(), id]);
        }
        arguments
    }

    /// Writes the quality into Soloist's preference files. It must not run meanwhile.
    pub fn write_quality(&self, data: &Path) {
        let settings = data.join("settings");
        if std::fs::create_dir_all(&settings).is_err() {
            return;
        }
        let of_users = std::fs::read_dir(settings.join("Users"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|user| user.path().join("prefs"))
            .filter(|path| path.is_file());
        for path in std::iter::once(settings.join("prefs")).chain(of_users) {
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(_) => continue,
            };
            let next = with_quality(&text, self.quality);
            if next == text {
                continue;
            }
            // Written beside it first: half a file would lose Soloist's other settings.
            let staged = path.with_extension("spox");
            let done = std::fs::write(&staged, next).and_then(|()| std::fs::rename(&staged, &path));
            if let Err(e) = done {
                log::warn!("soloist quality: {e}");
            }
        }
    }

    /// Tells Spotify the quality for this one device, if it does not have it yet.
    pub async fn send_quality(
        &self,
        data: &Path,
        http: &reqwest::Client,
        audio: &LocalAudioEngine,
    ) -> Result<(), String> {
        let Ok(device) = std::fs::read_to_string(data.join(".device_id")) else {
            return Ok(());
        };
        let device = device.trim();
        let sent = std::fs::read_to_string(data.join(SENT_FILE)).ok();
        let Some(level) = level_to_send(sent.as_deref(), device, self.quality) else {
            return Ok(());
        };
        audio.write_device_settings(http, &quality_request(device, level)).await?;
        std::fs::write(data.join(SENT_FILE), format!("{device} {level}")).map_err(|e| e.to_string())
    }
}

fn level_to_send(sent: Option<&str>, device: &str, quality: Quality) -> Option<u8> {
    let has = sent
        .and_then(|line| line.trim().split_once(' '))
        .filter(|(of, _)| *of == device)
        .and_then(|(_, level)| level.parse::<u8>().ok())
        // Without a choice made here, one made in Spotify's app stays.
        .unwrap_or(Quality::Auto.at_spotify());
    Some(quality.at_spotify()).filter(|level| *level != has)
}

fn quality_request(device: &str, level: u8) -> Value {
    json!({
        "device_descriptor": { "device_id": device },
        "field": [{ "id": "AUDIO_QUALITY", "value": { "int_value": level } }],
    })
}

fn with_quality(text: &str, quality: Quality) -> String {
    let ours = |line: &str| line.split_once('=').is_some_and(|(key, _)| QUALITY_KEYS.contains(&key));
    let mut next: String =
        text.lines().filter(|line| !ours(line)).flat_map(|line| [line, "\n"]).collect();
    if let Some(level) = quality.in_file() {
        for key in QUALITY_KEYS {
            next.push_str(&format!("{key}={level}\n"));
        }
    }
    next
}

/// What Windows calls the output with this name. `None` plays on the default one, also when the
/// chosen one is unplugged.
#[cfg(windows)]
fn output_id(name: &str) -> Option<String> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };

    // SAFETY: COM is initialised on this thread before it is used, whatever mode it is in, and the
    // id is copied before the memory Windows allocated for it is freed.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let outputs = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        (0..outputs.GetCount().ok()?).find_map(|i| {
            let output = outputs.Item(i).ok()?;
            let called = output.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()?;
            if called.to_string().trim() != name {
                return None;
            }
            let id = output.GetId().ok()?;
            let text = id.to_string().ok();
            CoTaskMemFree(Some(id.0.cast()));
            text
        })
    }
}

/// Elsewhere Soloist wants an id that Spox has no way to look up, so it plays on the default output.
#[cfg(not(windows))]
fn output_id(_name: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_the_quality_in_the_file() {
        let text = "app.locale=\"en\"\naudio.play_bitrate_enumeration=2\nstorage.size=512\n";
        let lossless = with_quality(text, Quality::Lossless);
        assert!(lossless.starts_with("app.locale=\"en\"\nstorage.size=512\n"));
        assert!(lossless.contains("audio.play_bitrate_enumeration=5\n"));
        assert!(lossless.contains("audio.play_bitrate_non_metered_enumeration=5\n"));
        assert_eq!(with_quality(&lossless, Quality::Lossless), lossless);
        assert_eq!(with_quality(&lossless, Quality::Auto), "app.locale=\"en\"\nstorage.size=512\n");
    }

    #[test]
    fn tells_spotify_each_choice_once() {
        assert_eq!(level_to_send(None, "me", Quality::Auto), None);
        assert_eq!(level_to_send(None, "me", Quality::Lossless), Some(6));
        assert_eq!(level_to_send(Some("me 6"), "me", Quality::Lossless), None);
        assert_eq!(level_to_send(Some("me 6"), "me", Quality::Auto), Some(0));
        // After a new installation the device is another one.
        assert_eq!(level_to_send(Some("old 6"), "me", Quality::Lossless), Some(6));
    }

    #[test]
    fn passes_on_only_what_was_chosen() {
        assert_eq!(SoloistSettings::default().arguments(None), ["--volume-normalization", "auto"]);
        let own = SoloistSettings { loudness: Loudness::Off, exclusive: true, ..Default::default() };
        assert_eq!(own.arguments(None), ["--volume-normalization", "off", "--exclusive"]);
        // A device that is not there.
        assert_eq!(own.arguments(Some("no such output")).len(), 3);
        let read: SoloistSettings = serde_json::from_str(r#"{"quality":"very_high"}"#).unwrap();
        assert_eq!(read.quality, Quality::VeryHigh);
    }

    /// Only looks at the names: `cargo test -- --ignored --nocapture finds_the_outputs`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs an audio device"]
    fn finds_the_outputs_that_cpal_names() {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        for device in rodio::cpal::default_host().output_devices().unwrap() {
            let name = device.name().unwrap();
            assert!(output_id(&name).is_some_and(|id| id.starts_with("{0.0.0")), "{name}");
        }
    }
}
