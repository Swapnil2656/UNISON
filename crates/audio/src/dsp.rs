//! Master & per-room DSP: 3-band EQ (low shelf, mid peak, high shelf) plus a
//! soft anti-clip limiter. Pure Rust, zero allocations on the audio path.

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// User-facing EQ and limiter parameters
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqSettings {
    /// Low shelf gain at 120 Hz, in dB (-12 to +12)
    pub low_db: f32,
    /// Mid peaking gain at 1 kHz, in dB (-12 to +12)
    pub mid_db: f32,
    /// High shelf gain at 8 kHz, in dB (-12 to +12)
    pub high_db: f32,
    /// Soft limiter to prevent harsh digital clipping above ~0.95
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

impl EqSettings {
    pub fn clamped(self) -> Self {
        let clamp = |v: f32| if v.is_finite() { v.clamp(-15.0, 15.0) } else { 0.0 };
        Self {
            low_db: clamp(self.low_db),
            mid_db: clamp(self.mid_db),
            high_db: clamp(self.high_db),
            limiter_enabled: self.limiter_enabled,
        }
    }

    pub fn is_flat(&self) -> bool {
        self.low_db.abs() < 0.01 && self.mid_db.abs() < 0.01 && self.high_db.abs() < 0.01
    }
}

/// Second-order Direct Form I biquad filter (one channel)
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
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0f32.sqrt();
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
        let a = 10f32.powf(gain_db / 40.0);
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
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0f32.sqrt();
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

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Transparent soft limiter: linear up to 0.85, smoothly saturates toward ±0.999
#[inline]
pub fn soft_limit(sample: f32) -> f32 {
    const THRESHOLD: f32 = 0.85;
    const CEILING: f32 = 0.999;
    let abs = sample.abs();
    if abs <= THRESHOLD {
        return sample;
    }
    let excess = abs - THRESHOLD;
    let headroom = CEILING - THRESHOLD;
    let limited = (THRESHOLD + headroom * (excess / headroom).tanh()).min(CEILING);
    limited.copysign(sample)
}

/// Stereo 3-band EQ + optional soft limiter
pub struct StereoEq {
    sample_rate: f32,
    settings: EqSettings,
    low: [Biquad; 2],
    mid: [Biquad; 2],
    high: [Biquad; 2],
}

impl StereoEq {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1) as f32,
            settings: EqSettings::default(),
            low: [Biquad::identity(); 2],
            mid: [Biquad::identity(); 2],
            high: [Biquad::identity(); 2],
        }
    }

    pub fn settings(&self) -> EqSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: EqSettings) {
        let next = settings.clamped();
        if next == self.settings {
            return;
        }
        self.settings = next;
        for ch in 0..2 {
            // Tuned so laptop and portable speakers clearly respond:
            // 150 Hz low shelf (audibly adds punch even on small drivers),
            // 1 kHz presence mid (Q=0.9), and 6.5 kHz crisp air/treble shelf.
            self.low[ch].set_low_shelf(self.sample_rate, 150.0, next.low_db);
            self.mid[ch].set_peaking(self.sample_rate, 1_000.0, 0.9, next.mid_db);
            self.high[ch].set_high_shelf(self.sample_rate, 6_500.0, next.high_db);
        }
    }

    /// Process interleaved stereo samples in place
    pub fn process(&mut self, samples: &mut [f32]) {
        let run_eq = !self.settings.is_flat();
        let run_limiter = self.settings.limiter_enabled;
        if !run_eq && !run_limiter {
            return;
        }
        for frame in samples.as_chunks_mut::<2>().0 {
            for (ch, sample) in frame.iter_mut().enumerate() {
                let mut s = *sample;
                if run_eq {
                    s = self.low[ch].process(s);
                    s = self.mid[ch].process(s);
                    s = self.high[ch].process(s);
                }
                if run_limiter {
                    s = soft_limit(s);
                }
                *sample = s;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_rms(freq_hz: f32, eq: &mut StereoEq) -> f32 {
        let mut buf = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let s = 0.25 * (i as f32 * freq_hz * std::f32::consts::TAU / 48_000.0).sin();
            buf.push(s);
            buf.push(s);
        }
        eq.process(&mut buf);
        let tail = &buf[24_000 * 2..];
        (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32).sqrt()
    }

    #[test]
    fn soft_limiter_keeps_loud_peaks_inside_unit_range() {
        assert!((soft_limit(0.5) - 0.5).abs() < 1e-6);
        assert!(soft_limit(3.0) < 1.0 && soft_limit(3.0) > 0.9);
        assert!(soft_limit(-3.0) > -1.0 && soft_limit(-3.0) < -0.9);
    }

    #[test]
    fn low_shelf_boosts_bass_without_distorting_highs() {
        let mut flat = StereoEq::new(48_000);
        let mut boosted = StereoEq::new(48_000);
        boosted.set_settings(EqSettings {
            low_db: 9.0,
            mid_db: 0.0,
            high_db: 0.0,
            limiter_enabled: false,
        });
        assert!(sine_rms(60.0, &mut boosted) > sine_rms(60.0, &mut flat) * 1.8);
        let high_ratio = sine_rms(10_000.0, &mut boosted) / sine_rms(10_000.0, &mut flat);
        assert!((high_ratio - 1.0).abs() < 0.05, "high ratio {high_ratio}");
    }
}
