//! Acoustic delay estimation via swept sine chirp and cross-correlation.
//!
//! Plays a short log-swept chirp (500 Hz -> 4 kHz) on one speaker while the
//! host microphone records, then correlates the recording against the
//! reference chirp to measure real air-arrival latency (including Bluetooth
//! buffering and room distance).

use std::f32::consts::TAU;

/// Result of estimating a speaker's acoustic arrival delay
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcousticDelayEstimate {
    /// Measured delay in milliseconds from chirp start to microphone peak
    pub delay_ms: f32,
    /// Normalized correlation confidence in 0.0..=1.0
    pub confidence: f32,
}

/// Generate a smooth Hann-windowed linear sine chirp (mono, `sample_rate` Hz)
pub fn generate_chirp(sample_rate: u32, duration_ms: u32, f_start_hz: f32, f_end_hz: f32, amplitude: f32) -> Vec<f32> {
    let n = ((sample_rate as u64 * duration_ms as u64) / 1000).max(16) as usize;
    let sr = sample_rate.max(1) as f32;
    let t_total = n as f32 / sr;
    let k = (f_end_hz - f_start_hz) / t_total.max(1e-6);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr;
        let phase = TAU * (f_start_hz * t + 0.5 * k * t * t);
        let window = 0.5 * (1.0 - (TAU * i as f32 / (n - 1).max(1) as f32).cos());
        out.push(amplitude.clamp(0.0, 1.0) * window * phase.sin());
    }
    out
}

/// Estimate the arrival offset (in milliseconds) of `reference` inside
/// `recorded` using normalized cross-correlation, up to `max_delay_ms`.
pub fn estimate_delay_ms(
    reference: &[f32],
    recorded: &[f32],
    sample_rate: u32,
    max_delay_ms: u32,
) -> Option<AcousticDelayEstimate> {
    if reference.is_empty() || recorded.len() < reference.len() {
        return None;
    }
    let ref_energy: f32 = reference.iter().map(|s| s * s).sum();
    if ref_energy <= 1e-8 {
        return None;
    }
    let max_lag = ((sample_rate as u64 * max_delay_ms as u64) / 1000) as usize;
    let last_lag = max_lag.min(recorded.len() - reference.len());

    let mut best_lag = 0usize;
    let mut best_score = 0.0f32;
    // Step by 4 samples for coarse search (~0.08 ms at 48 kHz), then refine ±4 samples.
    let step = 4usize;
    let mut lag = 0usize;
    while lag <= last_lag {
        let score = normalized_corr(reference, &recorded[lag..lag + reference.len()], ref_energy);
        if score > best_score {
            best_score = score;
            best_lag = lag;
        }
        lag += step;
    }

    let refine_start = best_lag.saturating_sub(step);
    let refine_end = (best_lag + step).min(last_lag);
    for l in refine_start..=refine_end {
        let score = normalized_corr(reference, &recorded[l..l + reference.len()], ref_energy);
        if score > best_score {
            best_score = score;
            best_lag = l;
        }
    }

    Some(AcousticDelayEstimate {
        delay_ms: best_lag as f32 * 1000.0 / sample_rate.max(1) as f32,
        confidence: best_score.clamp(0.0, 1.0),
    })
}

fn normalized_corr(reference: &[f32], slice: &[f32], ref_energy: f32) -> f32 {
    let mut dot = 0.0f32;
    let mut sig_energy = 0.0f32;
    for (r, s) in reference.iter().zip(slice.iter()) {
        dot += r * s;
        sig_energy += s * s;
    }
    let denom = (ref_energy * sig_energy).sqrt();
    if denom <= 1e-8 {
        0.0
    } else {
        (dot / denom).abs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_exact_acoustic_delay_through_background_noise() {
        let sr = 48_000;
        let chirp = generate_chirp(sr, 40, 500.0, 4_000.0, 0.5);
        let true_delay_ms = 123.5f32;
        let true_lag = (true_delay_ms * sr as f32 / 1000.0).round() as usize;

        // 400 ms recording with mild deterministic pseudo-noise
        let mut recorded = vec![0.0f32; sr as usize * 400 / 1000];
        let mut state: u32 = 0x1234_5678;
        for sample in &mut recorded {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((state as f32 / u32::MAX as f32) * 2.0 - 1.0) * 0.04;
            *sample = noise;
        }
        for (i, &c) in chirp.iter().enumerate() {
            recorded[true_lag + i] += c * 0.6;
        }

        let est = estimate_delay_ms(&chirp, &recorded, sr, 250).expect("delay estimated");
        assert!(
            (est.delay_ms - true_delay_ms).abs() < 0.2,
            "expected {true_delay_ms} ms, got {} ms (conf {})",
            est.delay_ms,
            est.confidence
        );
        assert!(est.confidence > 0.8, "low confidence {}", est.confidence);
    }
}
