//! WAV file decoder
//!
//! Decodes WAV files to interleaved f32 PCM samples at 48kHz stereo.

use anyhow::{Context, Result, bail};
use hound::WavReader;
use std::path::Path;
use tracing::info;

/// Decoded audio data
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    /// Interleaved f32 samples
    pub samples: Vec<f32>,
    /// Sample rate in Hz
    pub sample_rate: u32,
    /// Number of channels
    pub channels: u16,
    /// Total number of frames (samples / channels)
    pub total_frames: u64,
}

impl DecodedAudio {
    /// Duration in seconds
    pub fn duration_secs(&self) -> f64 {
        self.total_frames as f64 / self.sample_rate as f64
    }
}

/// Decode a WAV file to f32 PCM samples
pub fn decode_wav<P: AsRef<Path>>(path: P) -> Result<DecodedAudio> {
    let path = path.as_ref();
    info!("Decoding WAV file: {}", path.display());

    let reader = WavReader::open(path)
        .with_context(|| format!("Failed to open WAV file: {}", path.display()))?;

    let spec = reader.spec();
    info!(
        "WAV format: {} Hz, {} channels, {:?} bit, {:?}",
        spec.sample_rate, spec.channels, spec.bits_per_sample, spec.sample_format
    );

    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => {
            reader
                .into_samples::<f32>()
                .collect::<Result<Vec<f32>, _>>()
                .context("Failed to read float samples")?
        }
        hound::SampleFormat::Int => {
            match spec.bits_per_sample {
                16 => {
                    reader
                        .into_samples::<i16>()
                        .map(|s| s.map(|s| s as f32 / i16::MAX as f32))
                        .collect::<Result<Vec<f32>, _>>()
                        .context("Failed to read i16 samples")?
                }
                24 => {
                    reader
                        .into_samples::<i32>()
                        .map(|s| s.map(|s| s as f32 / 8_388_607.0))
                        .collect::<Result<Vec<f32>, _>>()
                        .context("Failed to read i24 samples")?
                }
                32 => {
                    reader
                        .into_samples::<i32>()
                        .map(|s| s.map(|s| s as f32 / i32::MAX as f32))
                        .collect::<Result<Vec<f32>, _>>()
                        .context("Failed to read i32 samples")?
                }
                bits => bail!("Unsupported bit depth: {}", bits),
            }
        }
    };

    let total_frames = samples.len() as u64 / spec.channels as u64;

    info!(
        "Decoded {} frames ({:.2}s)",
        total_frames,
        total_frames as f64 / spec.sample_rate as f64
    );

    Ok(DecodedAudio {
        samples,
        sample_rate: spec.sample_rate,
        channels: spec.channels,
        total_frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decoded_audio_duration() {
        let audio = DecodedAudio {
            samples: vec![0.0; 96000], // 1 second at 48kHz stereo
            sample_rate: 48000,
            channels: 2,
            total_frames: 48000,
        };
        assert!((audio.duration_secs() - 1.0).abs() < f64::EPSILON);
    }
}
