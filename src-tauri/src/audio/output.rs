//! Plays the decoded sound. librespot's own output gets samples whose volume is already set and
//! keeps half a second of them waiting, so a new volume was heard half a second late. Here the
//! volume is set on the way out of that queue.

use librespot_playback::audio_backend::{Sink, SinkError, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use librespot_playback::mixer::{Mixer, VolumeGetter};
use librespot_playback::{NUM_CHANNELS, SAMPLE_RATE};
use rodio::buffer::SamplesBuffer;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{cpal, OutputStream, OutputStreamBuilder, Source};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// About half a second. Less of it makes the sound stop when the computer is busy.
const WAITING_PACKETS: usize = 26;
/// How much of the way to the new volume is made with each sample pair. A jump would crackle, and
/// this one is over after about 20 ms.
const GLIDE: f32 = 0.005;

/// Sound that is decoded but not heard yet. librespot's position is ahead of the ear by this.
#[derive(Clone, Default)]
pub struct Unheard(Arc<AtomicU32>);

impl Unheard {
    pub fn ms(&self) -> u32 {
        let samples = u64::from(self.0.load(Ordering::Relaxed));
        (samples * 1000 / u64::from(NUM_CHANNELS) / u64::from(SAMPLE_RATE)) as u32
    }
}

/// Counts for as long as its packet waits.
struct Waiting {
    unheard: Unheard,
    samples: u32,
}

impl Waiting {
    fn new(unheard: &Unheard, samples: usize) -> Self {
        let samples = samples as u32;
        unheard.0.fetch_add(samples, Ordering::Relaxed);
        Self { unheard: unheard.clone(), samples }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.unheard.0.fetch_sub(self.samples, Ordering::Relaxed);
    }
}

/// The volume that is heard right now, handed on from packet to packet.
type HeardVolume = Arc<AtomicU32>;

struct AtVolume {
    samples: SamplesBuffer,
    wanted: Box<dyn VolumeGetter + Send>,
    heard: HeardVolume,
    volume: f32,
    right: bool,
    _waiting: Waiting,
}

impl AtVolume {
    fn new(
        samples: SamplesBuffer,
        wanted: Box<dyn VolumeGetter + Send>,
        heard: HeardVolume,
        waiting: Waiting,
    ) -> Self {
        Self { samples, wanted, heard, volume: 0.0, right: false, _waiting: waiting }
    }

    fn glide(&mut self) {
        let wanted = self.wanted.attenuation_factor() as f32;
        let heard = f32::from_bits(self.heard.load(Ordering::Relaxed));
        let next = heard + (wanted - heard) * GLIDE;
        self.volume = if (wanted - next).abs() < 1e-5 { wanted } else { next };
        self.heard.store(self.volume.to_bits(), Ordering::Relaxed);
    }
}

impl Iterator for AtVolume {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.samples.next()?;
        // Both sides of a pair are equally loud.
        if !self.right {
            self.glide();
        }
        self.right = !self.right;
        Some((sample * self.volume).clamp(-1.0, 1.0))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.samples.size_hint()
    }
}

impl Source for AtVolume {
    fn current_span_len(&self) -> Option<usize> {
        self.samples.current_span_len()
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.samples.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.samples.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.samples.total_duration()
    }
}

struct Queue {
    sink: rodio::Sink,
    mixer: Arc<dyn Mixer>,
    heard: HeardVolume,
    unheard: Unheard,
}

impl Queue {
    fn new(output: &rodio::mixer::Mixer, mixer: Arc<dyn Mixer>, unheard: Unheard) -> Self {
        let volume = mixer.get_soft_volume().attenuation_factor() as f32;
        Self {
            sink: rodio::Sink::connect_new(output),
            mixer,
            heard: Arc::new(AtomicU32::new(volume.to_bits())),
            unheard,
        }
    }

    fn push(&self, samples: Vec<f32>) {
        let waiting = Waiting::new(&self.unheard, samples.len());
        self.sink.append(AtVolume::new(
            SamplesBuffer::new(u16::from(NUM_CHANNELS), SAMPLE_RATE, samples),
            self.mixer.get_soft_volume(),
            Arc::clone(&self.heard),
            waiting,
        ));
    }
}

pub struct Speaker {
    device: Option<String>,
    mixer: Arc<dyn Mixer>,
    unheard: Unheard,
    playing: Option<(Queue, OutputStream)>,
}

impl Speaker {
    pub fn new(device: Option<String>, mixer: Arc<dyn Mixer>, unheard: Unheard) -> Self {
        let mut speaker = Self { device, mixer, unheard, playing: None };
        if let Err(e) = speaker.open() {
            log::warn!("audio output: {e}");
        }
        speaker
    }

    /// Without a device now there may be one when the next song starts.
    fn open(&mut self) -> SinkResult<&Queue> {
        if self.playing.is_none() {
            let stream = open_stream(self.device.as_deref()).map_err(SinkError::ConnectionRefused)?;
            let queue = Queue::new(stream.mixer(), Arc::clone(&self.mixer), self.unheard.clone());
            self.playing = Some((queue, stream));
        }
        self.playing
            .as_ref()
            .map(|(queue, _)| queue)
            .ok_or_else(|| SinkError::NotConnected("no output".to_string()))
    }
}

fn open_stream(wanted: Option<&str>) -> Result<OutputStream, String> {
    let host = cpal::default_host();
    let named = wanted.and_then(|wanted| {
        let mut devices = host.output_devices().ok()?;
        devices.find(|device| device.name().is_ok_and(|name| name == wanted))
    });
    if wanted.is_some() && named.is_none() {
        log::warn!("audio output: the chosen device is gone, the default one plays");
    }
    let device = named
        .or_else(|| host.default_output_device())
        .ok_or_else(|| "no output device".to_string())?;

    // The rate of the songs if the device has it, or else its own, which rodio converts to.
    let default = device.default_output_config().map_err(|e| e.to_string())?;
    let config = device
        .supported_output_configs()
        .map_err(|e| e.to_string())?
        .find(|c| c.channels() == u16::from(NUM_CHANNELS))
        .and_then(|c| {
            c.try_with_sample_rate(cpal::SampleRate(SAMPLE_RATE))
                .or_else(|| c.try_with_sample_rate(default.sample_rate()))
        })
        .unwrap_or(default);

    let exact = OutputStreamBuilder::default()
        .with_device(device.clone())
        .with_config(&config.config())
        // What Windows mixes in. Other formats stay silent on some USB and Bluetooth headsets.
        .with_sample_format(cpal::SampleFormat::F32)
        .open_stream();
    let mut stream = match exact {
        Ok(stream) => stream,
        Err(e) => {
            log::warn!("audio output: {e}, trying the device's own settings");
            OutputStreamBuilder::from_device(device)
                .and_then(|builder| builder.open_stream_or_fallback())
                .map_err(|e| e.to_string())?
        }
    };
    stream.log_on_drop(false);
    Ok(stream)
}

impl Sink for Speaker {
    fn start(&mut self) -> SinkResult<()> {
        self.open()?.sink.play();
        Ok(())
    }

    fn stop(&mut self) -> SinkResult<()> {
        if let Some((queue, _)) = &self.playing {
            queue.sink.sleep_until_end();
            queue.sink.pause();
        }
        Ok(())
    }

    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        let samples = packet.samples().map_err(|e| SinkError::OnWrite(e.to_string()))?;
        let samples = converter.f64_to_f32(samples);
        let queue = self.open()?;
        queue.push(samples);
        while queue.sink.len() > WAITING_PACKETS {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot_playback::mixer::{softmixer::SoftMixer, MixerConfig};

    fn full_queue(volume: u16) -> (Queue, Arc<dyn Mixer>, rodio::mixer::MixerSource) {
        let mixer: Arc<dyn Mixer> = Arc::new(SoftMixer::open(MixerConfig::default()).unwrap());
        mixer.set_volume(volume);
        let (output, heard) = rodio::mixer::mixer(u16::from(NUM_CHANNELS), SAMPLE_RATE);
        let queue = Queue::new(&output, Arc::clone(&mixer), Unheard::default());
        for _ in 0..WAITING_PACKETS {
            queue.push(vec![0.5; 1628]);
        }
        (queue, mixer, heard)
    }

    fn ms(samples: usize) -> f64 {
        samples as f64 * 1000.0 / f64::from(NUM_CHANNELS) / f64::from(SAMPLE_RATE)
    }

    #[test]
    fn a_new_volume_is_heard_at_once_although_sound_is_waiting() {
        let (_queue, mixer, mut heard) = full_queue(u16::MAX);
        let before: Vec<f32> = heard.by_ref().take(4_000).collect();
        assert!((before.last().unwrap() - 0.5).abs() < 1e-3);

        mixer.set_volume(0);
        let quiet = heard.by_ref().take(40_000).position(|sample| sample.abs() < 0.005).unwrap();
        println!("quiet after {:.1} ms, {:.0} ms were waiting", ms(quiet), ms(26 * 1628 - 4_000));
        assert!(ms(quiet) < 30.0, "{}", ms(quiet));
    }

    #[test]
    fn knows_how_much_is_not_heard_yet() {
        let (queue, _mixer, mut heard) = full_queue(u16::MAX);
        let all = queue.unheard.ms();
        assert!((470..490).contains(&all), "{all}");
        heard.by_ref().take(1628 * 10).for_each(drop);
        let left = queue.unheard.ms();
        assert!((all - left).abs_diff(185) <= 20, "{all} {left}");
        let unheard = queue.unheard.clone();
        drop((queue, heard));
        assert_eq!(unheard.ms(), 0);
    }

    #[test]
    fn a_new_volume_does_not_jump() {
        let (_queue, mixer, mut heard) = full_queue(0);
        assert!(heard.by_ref().take(4_000).all(|sample| sample == 0.0));
        mixer.set_volume(u16::MAX);
        let rising: Vec<f32> = heard.by_ref().take(20_000).collect();
        assert!(rising.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 0.005));
        assert!((rising.last().unwrap() - 0.5).abs() < 1e-3);
    }

    /// Plays silence, so it can run on a computer in use: `cargo test -- --ignored silence`.
    #[test]
    #[ignore = "needs an audio device"]
    fn plays_silence_on_the_real_device() {
        let mixer: Arc<dyn Mixer> = Arc::new(SoftMixer::open(MixerConfig::default()).unwrap());
        let mut speaker = Speaker::new(None, mixer, Unheard::default());
        let mut converter = Converter::new(None);
        speaker.start().unwrap();
        let started = std::time::Instant::now();
        for _ in 0..54 {
            speaker.write(AudioPacket::Samples(vec![0.0; 1628]), &mut converter).unwrap();
        }
        speaker.stop().unwrap();
        let took = started.elapsed().as_millis();
        println!("a second of silence took {took} ms");
        assert!((900..1_400).contains(&took), "{took}");
    }
}
