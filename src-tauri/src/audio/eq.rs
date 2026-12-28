//! Studio-grade 64-bit 10-band Peaking Biquad Equalizer wrapped directly around librespot's Sink.
//! Zero-allocation in-place processing; 0% CPU overhead when disabled or flat (bypass mode).

use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use librespot_playback::mixer::VolumeGetter;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

pub const EQ_BAND_FREQS: [f64; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
const SAMPLE_RATE: f64 = 44_100.0;
const FILTER_Q: f64 = 1.41;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqConfig {
    pub enabled: bool,
    pub preset: String,
    pub bands: [f32; 10],
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: "flat".to_string(),
            bands: [0.0; 10],
        }
    }
}

impl EqConfig {
    pub fn sanitized(mut self) -> Self {
        for g in &mut self.bands {
            *g = if g.is_finite() {
                g.clamp(-12.0, 12.0)
            } else {
                0.0
            };
        }
        self
    }

    pub fn is_bypass(&self) -> bool {
        !self.enabled || self.bands.iter().all(|g| g.abs() < 0.05)
    }
}

pub struct SharedEqState {
    config: RwLock<EqConfig>,
    generation: AtomicU64,
}

impl SharedEqState {
    pub fn new(initial: EqConfig) -> Self {
        Self {
            config: RwLock::new(initial.sanitized()),
            generation: AtomicU64::new(1),
        }
    }

    pub fn get(&self) -> EqConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn update(&self, next: EqConfig) -> EqConfig {
        let clean = next.sanitized();
        if let Ok(mut guard) = self.config.write() {
            *guard = clean.clone();
        }
        self.generation.fetch_add(1, Ordering::Release);
        clean
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    active: bool,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            active: false,
        }
    }
}

impl BiquadCoeffs {
    fn peaking(freq: f64, gain_db: f64) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::default();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * FILTER_Q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            active: true,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    #[inline(always)]
    fn process(&mut self, x: f64, c: &BiquadCoeffs) -> f64 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevels {
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub energy: f32,
}

/// Lock-free, zero-allocation 3-band audio energy meter fed directly from `EqSink`.
/// Completely bypassed (1 relaxed atomic check) when no visualizer is active.
pub struct AudioMeter {
    active: AtomicBool,
    bass: AtomicU32,
    mid: AtomicU32,
    treble: AtomicU32,
    energy: AtomicU32,
}

impl Default for AudioMeter {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            bass: AtomicU32::new(0),
            mid: AtomicU32::new(0),
            treble: AtomicU32::new(0),
            energy: AtomicU32::new(0),
        }
    }
}

impl AudioMeter {
    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Release);
        if !active {
            self.reset();
        }
    }

    #[inline(always)]
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn reset(&self) {
        self.bass.store(0, Ordering::Relaxed);
        self.mid.store(0, Ordering::Relaxed);
        self.treble.store(0, Ordering::Relaxed);
        self.energy.store(0, Ordering::Relaxed);
    }

    pub fn store(&self, bass: f32, mid: f32, treble: f32, energy: f32) {
        self.bass.store(bass.to_bits(), Ordering::Relaxed);
        self.mid.store(mid.to_bits(), Ordering::Relaxed);
        self.treble.store(treble.to_bits(), Ordering::Relaxed);
        self.energy.store(energy.to_bits(), Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> AudioLevels {
        AudioLevels {
            bass: f32::from_bits(self.bass.load(Ordering::Relaxed)),
            mid: f32::from_bits(self.mid.load(Ordering::Relaxed)),
            treble: f32::from_bits(self.treble.load(Ordering::Relaxed)),
            energy: f32::from_bits(self.energy.load(Ordering::Relaxed)),
        }
    }
}

pub struct EqSink {
    inner: Box<dyn Sink>,
    shared: Arc<SharedEqState>,
    meter: Arc<AudioMeter>,
    /// The meter shows what is heard, and the sound gets its volume only after this.
    volume: Box<dyn VolumeGetter + Send>,
    last_gen: u64,
    bypass: bool,
    coeffs: [BiquadCoeffs; 10],
    left: [BiquadState; 10],
    right: [BiquadState; 10],
    lp_bass: f64,
    lp_mid: f64,
}

impl EqSink {
    pub fn new(
        inner: Box<dyn Sink>,
        shared: Arc<SharedEqState>,
        meter: Arc<AudioMeter>,
        volume: Box<dyn VolumeGetter + Send>,
    ) -> Self {
        let mut sink = Self {
            inner,
            shared,
            meter,
            volume,
            last_gen: 0,
            bypass: true,
            coeffs: [BiquadCoeffs::default(); 10],
            left: [BiquadState::default(); 10],
            right: [BiquadState::default(); 10],
            lp_bass: 0.0,
            lp_mid: 0.0,
        };
        sink.refresh_if_needed();
        sink
    }

    fn refresh_if_needed(&mut self) {
        let current_gen = self.shared.generation();
        if current_gen == self.last_gen {
            return;
        }
        self.last_gen = current_gen;
        let cfg = self.shared.get();
        let next_bypass = cfg.is_bypass();
        if next_bypass != self.bypass {
            self.left = [BiquadState::default(); 10];
            self.right = [BiquadState::default(); 10];
        }
        self.bypass = next_bypass;
        if !self.bypass {
            for (i, &freq) in EQ_BAND_FREQS.iter().enumerate() {
                let was_active = self.coeffs[i].active;
                let next_coeff = BiquadCoeffs::peaking(freq, f64::from(cfg.bands[i]));
                if was_active != next_coeff.active {
                    self.left[i] = BiquadState::default();
                    self.right[i] = BiquadState::default();
                }
                self.coeffs[i] = next_coeff;
            }
        }
    }
}

impl Sink for EqSink {
    fn start(&mut self) -> SinkResult<()> {
        self.left = [BiquadState::default(); 10];
        self.right = [BiquadState::default(); 10];
        self.lp_bass = 0.0;
        self.lp_mid = 0.0;
        self.inner.start()
    }

    fn stop(&mut self) -> SinkResult<()> {
        self.meter.reset();
        self.inner.stop()
    }

    fn write(&mut self, mut packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        self.refresh_if_needed();
        if let AudioPacket::Samples(ref mut samples) = packet {
            if !self.bypass {
                for frame in samples.chunks_exact_mut(2) {
                    let mut l = frame[0];
                    let mut r = frame[1];
                    for band in 0..10 {
                        let c = &self.coeffs[band];
                        if c.active {
                            l = self.left[band].process(l, c);
                            r = self.right[band].process(r, c);
                        }
                    }
                    // Not cut off here: the volume comes after this and makes room for a boost.
                    frame[0] = l;
                    frame[1] = r;
                }
            }

            if self.meter.is_active() && samples.len() >= 8 {
                let mut bass_sq = 0.0_f64;
                let mut mid_sq = 0.0_f64;
                let mut treble_sq = 0.0_f64;
                let mut total_sq = 0.0_f64;
                let mut count = 0usize;

                // Subsample every 4th stereo frame (~11 kHz effective) for <0.05% CPU cost.
                for chunk in samples.chunks_exact(8) {
                    let mono = 0.5 * (chunk[0] + chunk[1]);
                    self.lp_bass += 0.11 * (mono - self.lp_bass);
                    self.lp_mid += 0.45 * (mono - self.lp_mid);
                    let bass = self.lp_bass;
                    let mid = self.lp_mid - self.lp_bass;
                    let treble = mono - self.lp_mid;

                    bass_sq += bass * bass;
                    mid_sq += mid * mid;
                    treble_sq += treble * treble;
                    total_sq += mono * mono;
                    count += 1;
                }

                if count > 0 {
                    let inv = 1.0 / (count as f64);
                    let volume = self.volume.attenuation_factor();
                    // Preserve wide dynamic range so quiet verses (~0.15) vs hype drops (~0.85) stand out clearly.
                    let bass_rms = ((bass_sq * inv).sqrt() * volume * 2.1).clamp(0.0, 1.0) as f32;
                    let mid_rms = ((mid_sq * inv).sqrt() * volume * 2.5).clamp(0.0, 1.0) as f32;
                    let treble_rms = ((treble_sq * inv).sqrt() * volume * 3.4).clamp(0.0, 1.0) as f32;
                    let energy_rms = ((total_sq * inv).sqrt() * volume * 2.0).clamp(0.0, 1.0) as f32;
                    self.meter.store(bass_rms, mid_rms, treble_rms, energy_rms);
                }
            }
        }
        self.inner.write(packet, converter)
    }
}
