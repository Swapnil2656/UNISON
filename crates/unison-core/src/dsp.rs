//! Pure-Rust DSP matching macOS Unison exactly:
//! 3-band EQ (Bass 150 Hz low shelf, Mid 1 kHz peak, Treble 6.5 kHz high shelf),
//! soft anti-clip limiter, 32-band FFT, jitter buffer, and pull-based audio ring.

use std::collections::{BTreeMap, VecDeque};
use std::f32::consts::PI;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use syncspeaker_protocol::{AudioPacket, ChannelMode, SpeakerSettings, DEFAULT_SAMPLE_RATE};

pub const SPECTRUM_BANDS: usize = 32;
const FFT_SIZE: usize = 512;
const MAX_RING_SAMPLES: usize = DEFAULT_SAMPLE_RATE as usize * 2 * 2; // 2 seconds stereo f32

/// Exact same EQ parameters as macOS Unison (`crates/audio/src/dsp.rs`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct EqSettings {
    /// Low shelf gain at 150 Hz, in dB (-15 to +15)
    pub low_db: f32,
    /// Mid peaking gain at 1 kHz, in dB (-15 to +15)
    pub mid_db: f32,
    /// High shelf gain at 6.5 kHz, in dB (-15 to +15)
    pub high_db: f32,
    /// Soft limiter to prevent digital clipping
    pub limiter_enabled: bool,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            low_db: 0.0,
            mid_db: 0.0,
            high_db: 0.0,
            limiter_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }

    fn set_coeffs(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv = 1.0 / a0.max(1e-6);
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }

    fn set_low_shelf(&mut self, sample_rate: f32, freq_hz: f32, gain_db: f32) {
        if gain_db.abs() < 0.01 {
            self.set_coeffs(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        self.set_coeffs(
            a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
            a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
            (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
            (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
        );
    }

    fn set_peaking(&mut self, sample_rate: f32, freq_hz: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.01 {
            self.set_coeffs(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        self.set_coeffs(
            1.0 + alpha * a,
            -2.0 * cos_w0,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos_w0,
            1.0 - alpha / a,
        );
    }

    fn set_high_shelf(&mut self, sample_rate: f32, freq_hz: f32, gain_db: f32) {
        if gain_db.abs() < 0.01 {
            self.set_coeffs(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        self.set_coeffs(
            a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
            a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
            (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
            2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
            (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
        );
    }

    fn process(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        let y = if y.is_finite() { y } else { 0.0 };
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if x.abs() <= 0.85 {
        x
    } else {
        x.signum() * (0.85 + 0.15 * ((x.abs() - 0.85) / 0.15).tanh())
    }
}

pub struct StereoEq {
    settings: EqSettings,
    low: [Biquad; 2],
    mid: [Biquad; 2],
    high: [Biquad; 2],
}

impl StereoEq {
    pub fn new(sample_rate: u32) -> Self {
        let mut s = Self {
            settings: EqSettings::default(),
            low: [Biquad::identity(); 2],
            mid: [Biquad::identity(); 2],
            high: [Biquad::identity(); 2],
        };
        s.apply(EqSettings::default(), sample_rate);
        s
    }

    pub fn apply(&mut self, next: EqSettings, sample_rate: u32) {
        let sr = sample_rate as f32;
        let clamp = |v: f32| if v.is_finite() { v.clamp(-15.0, 15.0) } else { 0.0 };
        let low_db = clamp(next.low_db);
        let mid_db = clamp(next.mid_db);
        let high_db = clamp(next.high_db);
        for ch in 0..2 {
            self.low[ch].set_low_shelf(sr, 150.0, low_db);
            self.mid[ch].set_peaking(sr, 1000.0, 0.9, mid_db);
            self.high[ch].set_high_shelf(sr, 6500.0, high_db);
        }
        self.settings = EqSettings {
            low_db,
            mid_db,
            high_db,
            limiter_enabled: next.limiter_enabled,
        };
    }

    pub fn process_interleaved(&mut self, samples: &mut [f32]) {
        let flat = self.settings.low_db.abs() < 0.01
            && self.settings.mid_db.abs() < 0.01
            && self.settings.high_db.abs() < 0.01;
        if flat && !self.settings.limiter_enabled {
            return;
        }
        for frame in samples.chunks_exact_mut(2) {
            let mut l = frame[0];
            let mut r = frame[1];
            if !flat {
                l = self.high[0].process(self.mid[0].process(self.low[0].process(l)));
                r = self.high[1].process(self.mid[1].process(self.low[1].process(r)));
            }
            if self.settings.limiter_enabled {
                l = soft_limit(l);
                r = soft_limit(r);
            }
            frame[0] = l.clamp(-1.0, 1.0);
            frame[1] = r.clamp(-1.0, 1.0);
        }
    }
}

/// Apply per-speaker matrix settings (volume, mute, channel mode, balance, phase).
pub fn apply_speaker_settings(samples: &mut [f32], s: &SpeakerSettings, local_vol: f32, local_mute: bool) {
    if s.muted || local_mute {
        samples.fill(0.0);
        return;
    }
    let gain = s.volume.clamp(0.0, 1.0) * local_vol.clamp(0.0, 1.0) * if s.phase_inverted { -1.0 } else { 1.0 };
    let bal = s.balance.clamp(-1.0, 1.0);
    let lg = gain * (1.0 - bal.max(0.0));
    let rg = gain * (1.0 + bal.min(0.0));
    for frame in samples.chunks_exact_mut(2) {
        let (l, r) = match s.channel_mode {
            ChannelMode::Stereo => (frame[0], frame[1]),
            ChannelMode::Left => (frame[0], frame[0]),
            ChannelMode::Right => (frame[1], frame[1]),
            ChannelMode::Mono => {
                let m = 0.5 * (frame[0] + frame[1]);
                (m, m)
            }
        };
        frame[0] = (l * lg).clamp(-1.0, 1.0);
        frame[1] = (r * rg).clamp(-1.0, 1.0);
    }
}

/// Timestamped jitter buffer ordered by host playback timestamp (ns).
pub struct JitterBuffer {
    packets: BTreeMap<u64, AudioPacket>,
    max_packets: usize,
    pub late_drops: u64,
}

impl JitterBuffer {
    pub fn new(max_packets: usize) -> Self {
        Self {
            packets: BTreeMap::new(),
            max_packets: max_packets.max(8),
            late_drops: 0,
        }
    }

    pub fn push(&mut self, pkt: AudioPacket) {
        self.packets.insert(pkt.timestamp, pkt);
        while self.packets.len() > self.max_packets {
            self.packets.pop_first();
        }
    }

    pub fn pop_due(&mut self, deadline_host_ns: u64) -> Vec<AudioPacket> {
        let mut out = Vec::new();
        let late_cutoff = deadline_host_ns.saturating_sub(120_000_000);
        while let Some((&ts, _)) = self.packets.first_key_value() {
            if ts > deadline_host_ns {
                break;
            }
            if let Some((_, pkt)) = self.packets.pop_first() {
                if ts < late_cutoff {
                    self.late_drops += 1;
                } else {
                    out.push(pkt);
                }
            }
        }
        out
    }

    pub fn clear(&mut self) {
        self.packets.clear();
    }

    pub fn buffer_ms(&self) -> f64 {
        self.packets.len() as f64 * 20.0
    }
}

/// Shared pull-based stereo `f32` ring buffer drained by `AVAudioEngine`.
pub struct AudioRing {
    buf: Mutex<VecDeque<f32>>,
}

impl Default for AudioRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioRing {
    pub fn new() -> Self {
        Self {
            buf: Mutex::new(VecDeque::with_capacity(DEFAULT_SAMPLE_RATE as usize)),
        }
    }

    pub fn push_interleaved(&self, samples: &[f32]) {
        let mut q = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        for &s in samples {
            q.push_back(s);
        }
        while q.len() > MAX_RING_SAMPLES {
            q.pop_front();
        }
    }

    pub fn pull_interleaved(&self, out: &mut [f32]) -> usize {
        let mut q = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        let mut written = 0;
        for slot in out.iter_mut() {
            if let Some(s) = q.pop_front() {
                *slot = s;
                written += 1;
            } else {
                *slot = 0.0;
            }
        }
        written
    }

    pub fn clear(&self) {
        self.buf.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub fn buffered_ms(&self) -> f64 {
        let len = self.buf.lock().unwrap_or_else(|e| e.into_inner()).len();
        (len as f64 / 2.0) / DEFAULT_SAMPLE_RATE as f64 * 1000.0
    }
}

/// 32-band logarithmic FFT spectrum (normalized 0.0..=1.0).
pub fn compute_spectrum_32(ring: &[f32], start: usize, sample_rate: u32) -> [f32; SPECTRUM_BANDS] {
    let n = FFT_SIZE.min(ring.len());
    if n < 64 {
        return [0.0; SPECTRUM_BANDS];
    }
    let mut re = [0.0_f32; FFT_SIZE];
    let mut im = [0.0_f32; FFT_SIZE];
    let n_f = n as f32;
    for i in 0..n {
        let w = 0.5 * (1.0 - (2.0 * PI * i as f32 / (n_f - 1.0)).cos());
        re[i] = ring[(start + i) % ring.len()] * w;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        for i in (0..n).step_by(len) {
            let mut wr = 1.0_f32;
            let mut wi = 0.0_f32;
            for k in 0..len / 2 {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + len / 2] * wr - im[i + k + len / 2] * wi;
                let v_im = re[i + k + len / 2] * wi + im[i + k + len / 2] * wr;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + len / 2] = u_re - v_re;
                im[i + k + len / 2] = u_im - v_im;
                let next_wr = wr * wlen_re - wi * wlen_im;
                wi = wr * wlen_im + wi * wlen_re;
                wr = next_wr;
            }
        }
        len <<= 1;
    }
    let half = n / 2;
    let bin_hz = sample_rate as f32 / n_f;
    let min_hz = 32.0_f32;
    let max_hz = (sample_rate as f32 * 0.42).min(18_000.0);
    let log_ratio = (max_hz / min_hz).ln();
    let norm = 4.0 / n_f;
    let mut bands = [0.0_f32; SPECTRUM_BANDS];
    for (b, slot) in bands.iter_mut().enumerate() {
        let f0 = min_hz * (log_ratio * b as f32 / SPECTRUM_BANDS as f32).exp();
        let f1 = min_hz * (log_ratio * (b + 1) as f32 / SPECTRUM_BANDS as f32).exp();
        let lo = ((f0 / bin_hz).floor() as usize).clamp(1, half - 1);
        let hi = ((f1 / bin_hz).ceil() as usize).clamp(lo + 1, half);
        let mut mag = 0.0_f32;
        for k in lo..hi {
            mag = mag.max((re[k] * re[k] + im[k] * im[k]).sqrt() * norm);
        }
        let db = if mag > 1e-6 { 20.0 * mag.log10() } else { -72.0 };
        *slot = ((db + 58.0) / 52.0).clamp(0.0, 1.0);
    }
    bands
}

#[derive(Default)]
pub struct AudioMeter {
    pub peak_left: f32,
    pub peak_right: f32,
    pub rms: f32,
    pub spectrum: [f32; SPECTRUM_BANDS],
    ring: Vec<f32>,
    pos: usize,
}

impl AudioMeter {
    pub fn new() -> Self {
        Self {
            ring: vec![0.0; FFT_SIZE],
            ..Self::default()
        }
    }

    pub fn push_interleaved(&mut self, samples: &[f32], sample_rate: u32) {
        let mut pl = 0.0_f32;
        let mut pr = 0.0_f32;
        let mut sq = 0.0_f32;
        let mut frames = 0usize;
        for f in samples.chunks_exact(2) {
            pl = pl.max(f[0].abs());
            pr = pr.max(f[1].abs());
            let m = 0.5 * (f[0] + f[1]);
            sq += m * m;
            self.ring[self.pos] = m;
            self.pos = (self.pos + 1) % FFT_SIZE;
            frames += 1;
        }
        let rms = if frames > 0 { (sq / frames as f32).sqrt() } else { 0.0 };
        self.peak_left = pl.max(self.peak_left * 0.85);
        self.peak_right = pr.max(self.peak_right * 0.85);
        self.rms = rms.max(self.rms * 0.82);
        let raw = compute_spectrum_32(&self.ring, self.pos, sample_rate);
        for i in 0..SPECTRUM_BANDS {
            self.spectrum[i] = if raw[i] > self.spectrum[i] {
                raw[i]
            } else {
                self.spectrum[i] * 0.78 + raw[i] * 0.22
            };
        }
    }

    pub fn decay_silent(&mut self) {
        self.peak_left *= 0.85;
        self.peak_right *= 0.85;
        self.rms *= 0.82;
        for v in &mut self.spectrum {
            *v *= 0.82;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_detects_1khz_sine_wave() {
        let mut ring = vec![0.0_f32; FFT_SIZE];
        for (i, s) in ring.iter_mut().enumerate() {
            *s = (2.0 * PI * 1000.0 * i as f32 / 48_000.0).sin() * 0.8;
        }
        let bands = compute_spectrum_32(&ring, 0, 48_000);
        let max_val = bands.iter().cloned().fold(0.0_f32, f32::max);
        assert!(max_val > 0.7, "expected strong 1 kHz peak, got {max_val}");
    }

    #[test]
    fn eq_3band_and_ring_roundtrip() {
        let mut eq = StereoEq::new(48_000);
        eq.apply(
            EqSettings {
                low_db: 6.0,
                mid_db: -1.5,
                high_db: 4.0,
                limiter_enabled: true,
            },
            48_000,
        );
        let mut samples = vec![0.25_f32; 64];
        eq.process_interleaved(&mut samples);
        let ring = AudioRing::new();
        ring.push_interleaved(&samples);
        let mut out = vec![0.0_f32; 64];
        assert_eq!(ring.pull_interleaved(&mut out), 64);
        assert_eq!(out[0], samples[0]);
    }

    #[test]
    fn eq_frequency_response_and_nan_safety() {
        let measure_rms = |eq_cfg: EqSettings, freq_hz: f32| -> f32 {
            let mut eq = StereoEq::new(48_000);
            eq.apply(eq_cfg, 48_000);
            let mut buf = Vec::with_capacity(4800 * 2);
            for i in 0..4800 {
                let s = (2.0 * PI * freq_hz * i as f32 / 48_000.0).sin() * 0.25;
                buf.push(s);
                buf.push(s);
            }
            eq.process_interleaved(&mut buf);
            let tail = &buf[2400..];
            let sum_sq: f32 = tail.iter().map(|v| v * v).sum();
            (sum_sq / tail.len() as f32).sqrt()
        };

        let bass_cfg = EqSettings { low_db: 12.0, mid_db: 0.0, high_db: 0.0, limiter_enabled: false };
        let mid_cfg = EqSettings { low_db: 0.0, mid_db: 12.0, high_db: 0.0, limiter_enabled: false };
        let high_cfg = EqSettings { low_db: 0.0, mid_db: 0.0, high_db: 12.0, limiter_enabled: false };
        assert!(measure_rms(bass_cfg, 80.0) > measure_rms(bass_cfg, 8000.0) * 2.0);
        assert!(measure_rms(mid_cfg, 1000.0) > measure_rms(mid_cfg, 80.0) * 2.0);
        assert!(measure_rms(high_cfg, 12000.0) > measure_rms(high_cfg, 100.0) * 2.0);

        // NaN, Inf, and extreme clipping must never poison the biquad or output
        let mut eq = StereoEq::new(48_000);
        eq.apply(EqSettings { low_db: 15.0, mid_db: 15.0, high_db: 15.0, limiter_enabled: true }, 48_000);
        let mut dirty = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 99.0, 0.2, -0.2, 0.1, -0.1];
        eq.process_interleaved(&mut dirty);
        assert!(dirty.iter().all(|v| v.is_finite() && (-1.0..=1.0).contains(v)));
    }

    #[test]
    fn speaker_settings_volume_mute_and_ring_fuzz() {
        let mut buf = vec![0.5_f32, -0.5, 0.8, -0.8];
        let mut s = SpeakerSettings::default();
        s.volume = 1.0;
        apply_speaker_settings(&mut buf, &s, 0.5, false);
        assert!((buf[0] - 0.25).abs() < 1e-5);
        apply_speaker_settings(&mut buf, &s, 1.0, true);
        assert!(buf.iter().all(|&v| v == 0.0));

        // JitterBuffer out-of-order + overflow + AudioRing underflow silence fill
        let mut jit = JitterBuffer::new(16);
        for seq in (0u32..64).rev() {
            jit.push(AudioPacket { stream_id: 1, sequence: seq, timestamp: (seq as u64 + 1) * 20_000_000, samples: vec![0.1; 16] });
        }
        assert!(jit.buffer_ms() <= 16.0 * 20.0 + 0.1);
        let ring = AudioRing::new();
        ring.push_interleaved(&[0.5, -0.5]);
        let mut out = vec![99.0_f32; 8];
        let written = ring.pull_interleaved(&mut out);
        assert_eq!(written, 2);
        assert_eq!(out[2..], [0.0; 6]);
    }
}
