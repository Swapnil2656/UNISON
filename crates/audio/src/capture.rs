use std::sync::{Arc, Mutex};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tracing::{info, warn, error};
use syncspeaker_protocol::{AudioPacket, FRAMES_PER_CHUNK};
use crate::AudioConfig;
use std::time::{SystemTime, UNIX_EPOCH};

/// Audio capture from the system's native audio API
pub struct AudioCapture {
    stream: Option<cpal::Stream>,
    config: AudioConfig,
    packet_tx: tokio::sync::mpsc::UnboundedSender<AudioPacket>,
    /// Optional specific input device name (None = use system default)
    device_name: Option<String>,
}

impl AudioCapture {
    /// Create a new audio capture (uses system default input device)
    pub fn new(config: AudioConfig, packet_tx: tokio::sync::mpsc::UnboundedSender<AudioPacket>) -> Self {
        Self {
            stream: None,
            config,
            packet_tx,
            device_name: None,
        }
    }

    /// Create a new audio capture targeting a specific input device by name
    pub fn new_with_device(config: AudioConfig, packet_tx: tokio::sync::mpsc::UnboundedSender<AudioPacket>, device_name: String) -> Self {
        Self {
            stream: None,
            config,
            packet_tx,
            device_name: Some(device_name),
        }
    }

    /// Open and start the audio input stream
    pub fn start(&mut self) -> Result<()> {
        let host = cpal::default_host();
        
        let device = if let Some(ref name) = self.device_name {
            host.input_devices()
                .context("Failed to enumerate input devices")?
                .find(|d| d.name().map(|n| n == *name).unwrap_or(false))
                .with_context(|| format!("Input device '{}' not found", name))?
        } else {
            host.default_input_device()
                .context("No audio input device found. Make sure an input device like BlackHole is selected.")?
        };

        info!("Audio input device: {}", device.name().unwrap_or_default());

        let desired_config = cpal::StreamConfig {
            channels: self.config.channels,
            sample_rate: cpal::SampleRate(self.config.sample_rate),
            buffer_size: cpal::BufferSize::Default,
        };

        let channels = self.config.channels as usize;
        let packet_tx = self.packet_tx.clone();
        
        let mut sample_buffer = Vec::with_capacity(FRAMES_PER_CHUNK * channels);
        let mut sequence_number: u32 = 1;

        let stream = device
            .build_input_stream(
                &desired_config,
                move |data: &[f32], _info: &cpal::InputCallbackInfo| {
                    sample_buffer.extend_from_slice(data);
                    
                    let chunk_size = FRAMES_PER_CHUNK * channels;
                    
                    // While we have enough samples to form a complete chunk
                    while sample_buffer.len() >= chunk_size {
                        let chunk: Vec<f32> = sample_buffer.drain(..chunk_size).collect();
                        
                        // Assign a timestamp 500ms into the future for playback
                        let timestamp = SystemTime::now() 
                            + std::time::Duration::from_millis(500);
                        let timestamp_ns = timestamp.duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64;

                        let packet = AudioPacket {
                            stream_id: 1, // Placeholder or from config
                            sequence: sequence_number,
                            timestamp: timestamp_ns,
                            samples: chunk,
                        };
                        
                        sequence_number += 1;

                        // Send packet to the main loop (non-blocking)
                        let _ = packet_tx.send(packet);
                    }
                },
                move |err| {
                    error!("Audio capture error: {}", err);
                },
                None, // no timeout
            )
            .context("Failed to build input stream")?;

        stream.play().context("Failed to start audio capture stream")?;

        info!(
            "Audio capture started: {} Hz, {} channels",
            self.config.sample_rate, self.config.channels
        );

        self.stream = Some(stream);
        Ok(())
    }

    /// Stop the audio input stream
    pub fn stop(&mut self) {
        if let Some(stream) = self.stream.take() {
            drop(stream);
            info!("Audio capture stopped");
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop();
    }
}
