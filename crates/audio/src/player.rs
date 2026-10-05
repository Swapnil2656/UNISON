//! Audio player
//!
//! Cross-platform audio output using cpal.
//! Provides a callback-driven audio pipeline that pulls samples
//! from a shared ring buffer.

use std::sync::{Arc, Mutex};
use std::collections::VecDeque;
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tracing::{info, warn, error};

/// Audio output configuration
#[derive(Debug, Clone)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub channels: u16,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48000,
            channels: 2,
        }
    }
}

/// Shared sample buffer between producer (network/file) and consumer (audio callback)
pub type SharedSampleBuffer = Arc<Mutex<VecDeque<f32>>>;

/// Creates a new shared sample buffer
pub fn new_sample_buffer() -> SharedSampleBuffer {
    Arc::new(Mutex::new(VecDeque::with_capacity(48000 * 2))) // 0.5s buffer
}

/// Audio player that outputs PCM samples via the system's native audio API
pub struct AudioPlayer {
    stream: Option<cpal::Stream>,
    config: AudioConfig,
    buffer: SharedSampleBuffer,
    volume: Arc<Mutex<f32>>,
}

impl AudioPlayer {
    /// Create a new audio player
    pub fn new(config: AudioConfig) -> Self {
        Self {
            stream: None,
            config,
            buffer: new_sample_buffer(),
            volume: Arc::new(Mutex::new(1.0)),
        }
    }

    /// Get a reference to the shared sample buffer.
    /// Push interleaved f32 samples into this buffer; the audio callback will consume them.
    pub fn buffer(&self) -> SharedSampleBuffer {
        self.buffer.clone()
    }

    /// Set volume (0.0 to 1.0)
    pub fn set_volume(&self, vol: f32) {
        if let Ok(mut v) = self.volume.lock() {
            *v = vol.clamp(0.0, 1.0);
        }
    }

    /// Open and start the audio output stream
    pub fn start(&mut self) -> Result<()> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .context("No audio output device found")?;

        info!("Audio output device: {}", device.name().unwrap_or_default());

        let desired_config = cpal::StreamConfig {
            channels: self.config.channels,
            sample_rate: cpal::SampleRate(self.config.sample_rate),
            buffer_size: cpal::BufferSize::Default,
        };

        let buffer = self.buffer.clone();
        let volume = self.volume.clone();

        let stream = device
            .build_output_stream(
                &desired_config,
                move |data: &mut [f32], _info: &cpal::OutputCallbackInfo| {
                    let vol = volume.lock().map(|v| *v).unwrap_or(1.0);
                    let mut buf = buffer.lock().unwrap();

                    for sample in data.iter_mut() {
                        *sample = buf.pop_front().unwrap_or(0.0) * vol;
                    }
                },
                move |err| {
                    error!("Audio stream error: {}", err);
                },
                None, // no timeout
            )
            .context("Failed to build output stream")?;

        stream.play().context("Failed to start audio stream")?;

        info!(
            "Audio stream started: {} Hz, {} channels",
            self.config.sample_rate, self.config.channels
        );

        self.stream = Some(stream);
        Ok(())
    }

    /// Stop the audio output stream
    pub fn stop(&mut self) {
        if let Some(stream) = self.stream.take() {
            drop(stream);
            info!("Audio stream stopped");
        }
    }

    /// Check if the stream is running
    pub fn is_playing(&self) -> bool {
        self.stream.is_some()
    }

    /// Get the number of samples currently buffered
    pub fn buffered_samples(&self) -> usize {
        self.buffer.lock().map(|b| b.len()).unwrap_or(0)
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}
