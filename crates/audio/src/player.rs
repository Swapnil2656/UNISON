//! Audio player
//!
//! Cross-platform audio output using cpal.
//! Provides a callback-driven audio pipeline that pulls samples
//! from a shared ring buffer.

use std::sync::{Arc, Mutex};
use std::collections::VecDeque;
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tracing::{error, info};

/// List all available audio output devices
pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.output_devices()
        .map(|devices| {
            devices
                .filter_map(|d| d.name().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// List all available audio input devices
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|devices| {
            devices
                .filter_map(|d| d.name().ok())
                .collect()
        })
        .unwrap_or_default()
}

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

/// How much audio the player keeps queued in its ring buffer, in milliseconds.
/// Playback speed is nudged to hold this level, which is what absorbs the
/// difference between the sound card's clock and the stream's clock.
pub const TARGET_RING_MS: usize = 40;

/// Name of the system's default output device, if there is one
pub fn default_output_device_name() -> Option<String> {
    cpal::default_host().default_output_device()?.name().ok()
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
    /// Optional specific output device name (None = use system default)
    device_name: Option<String>,
    
    // For drift correction (linear resampling)
    last_samples: Arc<Mutex<[f32; 2]>>,
    fractional_pos: Arc<Mutex<f32>>,
}

impl AudioPlayer {
    /// Create a new audio player (uses system default output device)
    pub fn new(config: AudioConfig) -> Self {
        Self {
            stream: None,
            config,
            buffer: new_sample_buffer(),
            volume: Arc::new(Mutex::new(1.0)),
            device_name: None,
            last_samples: Arc::new(Mutex::new([0.0, 0.0])),
            fractional_pos: Arc::new(Mutex::new(0.0)),
        }
    }

    /// Create a new audio player that targets a specific output device by name
    pub fn new_with_device(config: AudioConfig, device_name: String) -> Self {
        Self {
            stream: None,
            config,
            buffer: new_sample_buffer(),
            volume: Arc::new(Mutex::new(1.0)),
            device_name: Some(device_name),
            last_samples: Arc::new(Mutex::new([0.0, 0.0])),
            fractional_pos: Arc::new(Mutex::new(0.0)),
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
        
        let device = if let Some(ref name) = self.device_name {
            // Find the specific device by name
            host.output_devices()
                .context("Failed to enumerate output devices")?
                .find(|d| d.name().map(|n| n == *name).unwrap_or(false))
                .with_context(|| format!("Output device '{}' not found", name))?
        } else {
            host.default_output_device()
                .context("No audio output device found")?
        };

        info!("Audio output device: {}", device.name().unwrap_or_default());

        let supported_config = device.default_output_config()
            .context("Failed to get default output config")?;
            
        let actual_sample_rate = supported_config.sample_rate().0;
        let actual_channels = supported_config.channels();
        
        let desired_config = cpal::StreamConfig {
            channels: actual_channels,
            sample_rate: cpal::SampleRate(actual_sample_rate),
            buffer_size: cpal::BufferSize::Default,
        };

        let buffer = self.buffer.clone();
        let volume = self.volume.clone();

        let fractional_pos = self.fractional_pos.clone();
        let last_samples = self.last_samples.clone();
        let source_sample_rate = self.config.sample_rate as f32;
        let dest_sample_rate = actual_sample_rate as f32;
        let source_channels = self.config.channels as usize;
        let dest_channels = actual_channels as usize;
        
        // Baseline ratio to convert from source sample rate to destination sample rate
        let baseline_ratio = source_sample_rate / dest_sample_rate;

        let stream = device
            .build_output_stream(
                &desired_config,
                move |data: &mut [f32], _info: &cpal::OutputCallbackInfo| {
                    let vol = volume.lock().map(|v| *v).unwrap_or(1.0);
                    let mut buf = buffer.lock().unwrap();
                    let mut pos = fractional_pos.lock().unwrap();
                    let mut last = last_samples.lock().unwrap();

                    // Hold the ring at its target depth
                    let target_depth = source_sample_rate * (source_channels as f32)
                        * (TARGET_RING_MS as f32 / 1000.0);
                    let current_depth = buf.len() as f32;
                    
                    let error = current_depth - target_depth;
                    let mut resample_ratio = baseline_ratio + (error * 0.00001); 
                    
                    // Clamp ratio around baseline to prevent extreme pitch shifts
                    resample_ratio = resample_ratio.clamp(baseline_ratio * 0.99, baseline_ratio * 1.01);

                    for chunk in data.chunks_mut(dest_channels) {
                        // Advance position
                        *pos += resample_ratio;

                        // Pull integer number of samples required
                        while *pos >= 1.0 {
                            for c in 0..source_channels {
                                last[c] = buf.pop_front().unwrap_or(0.0);
                            }
                            *pos -= 1.0;
                        }

                        // Linear interpolation
                        let t = *pos;
                        for (c, sample) in chunk.iter_mut().enumerate() {
                            // Map dest channel to source channel
                            let src_c = c % source_channels;
                            
                            // We need the 'next' sample for interpolation.
                            // Since buf is a deque, we can just peek at it.
                            let next_val = buf.get(src_c).copied().unwrap_or(0.0);
                            let interpolated = last[src_c] + t * (next_val - last[src_c]);
                            *sample = interpolated * vol;
                        }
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
            "Audio stream started: {} Hz, {} channels (stream is {} Hz, {} channels)",
            actual_sample_rate, actual_channels, self.config.sample_rate, self.config.channels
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
