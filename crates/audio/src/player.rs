//! Audio player
//!
//! Cross-platform audio output using cpal.
//! Provides a callback-driven audio pipeline that pulls samples
//! from a shared ring buffer.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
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

/// Loudness of the test tone (full scale is 1.0)
const TONE_LEVEL: f32 = 0.25;

/// A sine tone mixed into the output, so a speaker can be found in the room
#[derive(Debug, Clone, Copy)]
struct Tone {
    frequency_hz: f32,
    remaining_s: f32,
    phase: f32,
}

/// What the rest of the app shares with a player: the audio it plays, its
/// volume, test tones, and the latency it measures.
///
/// Outlives the player itself. To move to another output device, start a new
/// player with the same handle: it carries on with the same audio.
#[derive(Clone)]
pub struct PlayerHandle {
    buffer: SharedSampleBuffer,
    volume_bits: Arc<AtomicU32>,
    tone: Arc<Mutex<Option<Tone>>>,
    /// Output latency in microseconds as the sound card reports it, or
    /// `u32::MAX` while unknown
    latency_us: Arc<AtomicU32>,
}

impl Default for PlayerHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerHandle {
    pub fn new() -> Self {
        Self {
            buffer: new_sample_buffer(),
            volume_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            tone: Arc::new(Mutex::new(None)),
            latency_us: Arc::new(AtomicU32::new(u32::MAX)),
        }
    }

    /// The ring the player plays from: interleaved 48 kHz stereo f32
    pub fn buffer(&self) -> SharedSampleBuffer {
        self.buffer.clone()
    }

    /// Volume, 0.0 to 1.0
    pub fn set_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
        self.volume_bits.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    /// Mix a sine tone into the output, on top of whatever is playing
    pub fn play_tone(&self, frequency_hz: f32, duration_ms: u32) {
        let mut tone = self.tone.lock().unwrap_or_else(|e| e.into_inner());
        *tone = Some(Tone {
            frequency_hz: frequency_hz.clamp(20.0, 20_000.0),
            remaining_s: duration_ms as f32 / 1000.0,
            phase: 0.0,
        });
    }

    pub fn tone_playing(&self) -> bool {
        self.tone.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Delay between handing audio to the sound card and it being heard, as
    /// the sound card reports it. `None` until playback has started.
    pub fn output_latency_ms(&self) -> Option<f32> {
        match self.latency_us.load(Ordering::Relaxed) {
            u32::MAX => None,
            us => Some(us as f32 / 1000.0),
        }
    }

    fn record_latency(&self, latency: Duration) {
        let us = latency.as_micros().min(u32::MAX as u128 - 1) as u32;
        self.latency_us.store(us, Ordering::Relaxed);
    }
}

/// Turns the ring buffer's 48 kHz stereo stream into whatever the output
/// device wants, while holding the ring at its target depth.
///
/// Kept separate from the device code so it can be tested without hardware.
pub struct Renderer {
    handle: PlayerHandle,
    source_sample_rate: f32,
    dest_sample_rate: f32,
    source_channels: usize,
    dest_channels: usize,
    /// Source frames consumed per output frame when the ring is on target
    baseline_ratio: f32,
    /// Smoothed ring-level error in seconds, to filter out 20 ms packet bursts
    smoothed_error_s: f32,
    /// Position between `last` and the next source frame, 0.0 to 1.0
    pos: f32,
    /// The most recent source frame taken from the ring
    last: [f32; 2],
}

impl Renderer {
    pub fn new(handle: PlayerHandle, source: &AudioConfig, dest_sample_rate: u32, dest_channels: u16) -> Self {
        Self {
            handle,
            source_sample_rate: source.sample_rate as f32,
            dest_sample_rate: dest_sample_rate.max(1) as f32,
            // The stream is mono or stereo; `last` holds one frame of it.
            source_channels: (source.channels as usize).clamp(1, 2),
            dest_channels: dest_channels.max(1) as usize,
            baseline_ratio: source.sample_rate as f32 / dest_sample_rate as f32,
            smoothed_error_s: 0.0,
            pos: 0.0,
            last: [0.0; 2],
        }
    }

    /// Fill one device buffer. `T` is the device's sample type.
    pub fn render<T>(&mut self, data: &mut [T])
    where
        T: cpal::FromSample<f32>,
    {
        let vol = self.handle.volume();
        let mut tone_slot = self.handle.tone.try_lock().ok();
        let mut buf = self.handle.buffer.lock().unwrap_or_else(|e| e.into_inner());

        // Hold the ring at its target depth using a time-constant low-pass
        // filtered error in seconds so 20 ms packet bursts do not modulate pitch,
        // independent of the audio callback buffer size.
        let samples_per_sec = self.source_sample_rate * (self.source_channels as f32);
        let target_depth = samples_per_sec * (TARGET_RING_MS as f32 / 1000.0);
        let error_s = (buf.len() as f32 - target_depth) / samples_per_sec;
        let callback_frames = (data.len() / self.dest_channels) as f32;
        let dt_s = callback_frames / self.dest_sample_rate;
        let alpha = (1.0 - (-dt_s / 0.2).exp()).clamp(0.0, 1.0);
        self.smoothed_error_s = alpha * error_s + (1.0 - alpha) * self.smoothed_error_s;

        // Scale the rate nudge relative to baseline_ratio, clamped to ±1%
        let adjustment = (self.smoothed_error_s * 0.05).clamp(-0.01, 0.01);
        let resample_ratio = self.baseline_ratio * (1.0 + adjustment);

        for frame in data.chunks_mut(self.dest_channels) {
            // Advance position, pulling as many source frames as that crosses
            self.pos += resample_ratio;
            while self.pos >= 1.0 {
                for c in 0..self.source_channels {
                    self.last[c] = buf.pop_front().unwrap_or(0.0);
                }
                self.pos -= 1.0;
            }

            // Linear interpolation between the last frame and the next one,
            // which is still at the front of the ring.
            let t = self.pos;
            let mut out = [0.0f32; 2];
            for (c, value) in out.iter_mut().enumerate().take(self.source_channels) {
                let next = buf.get(c).copied().unwrap_or(0.0);
                *value = (self.last[c] + t * (next - self.last[c])) * vol;
            }
            if self.source_channels == 1 {
                out[1] = out[0];
            }

            if let Some(tone_guard) = tone_slot.as_mut() {
                if let Some(tone) = tone_guard.as_mut() {
                    let sample = TONE_LEVEL * vol * tone.phase.sin();
                    out[0] = (out[0] + sample).clamp(-1.0, 1.0);
                    out[1] = (out[1] + sample).clamp(-1.0, 1.0);
                    tone.phase = (tone.phase + std::f32::consts::TAU * tone.frequency_hz / self.dest_sample_rate)
                        % std::f32::consts::TAU;
                    tone.remaining_s -= 1.0 / self.dest_sample_rate;
                    if tone.remaining_s <= 0.0 {
                        **tone_guard = None;
                    }
                }
            }

            if frame.len() == 1 {
                // Mono device: both stream channels, mixed
                frame[0] = T::from_sample_(((out[0] + out[1]) * 0.5).clamp(-1.0, 1.0));
            } else {
                // Left and right repeat across any further channels
                for (c, sample) in frame.iter_mut().enumerate() {
                    *sample = T::from_sample_(out[c % 2].clamp(-1.0, 1.0));
                }
            }
        }
    }
}

/// Audio player that outputs PCM samples via the system's native audio API
pub struct AudioPlayer {
    stream: Option<cpal::Stream>,
    config: AudioConfig,
    handle: PlayerHandle,
    /// Optional specific output device name (None = use system default)
    device_name: Option<String>,
}

impl AudioPlayer {
    /// Create a new audio player (uses system default output device)
    pub fn new(config: AudioConfig) -> Self {
        Self::with_handle(config, None, PlayerHandle::new())
    }

    /// Create a new audio player that targets a specific output device by name
    pub fn new_with_device(config: AudioConfig, device_name: String) -> Self {
        Self::with_handle(config, Some(device_name), PlayerHandle::new())
    }

    /// A player that plays from an existing handle, for example to carry on
    /// the same audio on another device (`None` = system default)
    pub fn with_handle(config: AudioConfig, device_name: Option<String>, handle: PlayerHandle) -> Self {
        Self {
            stream: None,
            config,
            handle,
            device_name,
        }
    }

    /// Get a reference to the shared sample buffer.
    /// Push interleaved f32 samples into this buffer; the audio callback will consume them.
    pub fn buffer(&self) -> SharedSampleBuffer {
        self.handle.buffer()
    }

    /// The handle shared with the rest of the app
    pub fn handle(&self) -> PlayerHandle {
        self.handle.clone()
    }

    /// Set volume (0.0 to 1.0)
    pub fn set_volume(&self, vol: f32) {
        self.handle.set_volume(vol);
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
        let device_label = device.name().unwrap_or_default();

        // Play in the device's own format (rate, channel count and sample
        // type all differ between sound cards and operating systems) and
        // convert the stream to it.
        let supported = device
            .default_output_config()
            .with_context(|| format!("Could not read the format of '{}'", device_label))?;
        let config: cpal::StreamConfig = supported.clone().into();

        info!(
            "Audio output device: {} ({} Hz, {} ch, {:?})",
            device_label,
            config.sample_rate.0,
            config.channels,
            supported.sample_format()
        );

        let renderer = Renderer::new(self.handle.clone(), &self.config, config.sample_rate.0, config.channels);

        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, renderer),
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, renderer),
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, renderer),
            cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, renderer),
            cpal::SampleFormat::I8 => build_stream::<i8>(&device, &config, renderer),
            cpal::SampleFormat::U8 => build_stream::<u8>(&device, &config, renderer),
            cpal::SampleFormat::F64 => build_stream::<f64>(&device, &config, renderer),
            other => anyhow::bail!("'{}' uses an unsupported sample format ({:?})", device_label, other),
        }
        .with_context(|| format!("Could not open '{}' for playback", device_label))?;

        stream.play().context("Failed to start audio stream")?;
        self.stream = Some(stream);
        Ok(())
    }

    /// Stop the audio output stream
    pub fn stop(&mut self) {
        if self.stream.take().is_some() {
            info!("Audio stream stopped");
        }
    }

    /// Check if the stream is running
    pub fn is_playing(&self) -> bool {
        self.stream.is_some()
    }

    /// Get the number of samples currently buffered
    pub fn buffered_samples(&self) -> usize {
        self.handle.buffer.lock().map(|b| b.len()).unwrap_or(0)
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut renderer: Renderer,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    device.build_output_stream(
        config,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let timestamp = info.timestamp();
            if let Some(latency) = timestamp.playback.duration_since(&timestamp.callback) {
                renderer.handle.record_latency(latency);
            }
            renderer.render(data)
        },
        |err| error!("Audio stream error: {}", err),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEREO_48K: AudioConfig = AudioConfig { sample_rate: 48_000, channels: 2 };

    /// A renderer over a ring holding `frames` stereo frames of (left, right).
    fn renderer(frames: usize, left: f32, right: f32, dest_rate: u32, dest_channels: u16) -> Renderer {
        let handle = PlayerHandle::new();
        {
            let ring = handle.buffer();
            let mut ring = ring.lock().unwrap();
            for _ in 0..frames {
                ring.push_back(left);
                ring.push_back(right);
            }
        }
        Renderer::new(handle, &STEREO_48K, dest_rate, dest_channels)
    }

    #[test]
    fn float_stereo_device_gets_the_stream_as_is() {
        let mut r = renderer(4800, 0.25, -0.5, 48_000, 2);
        let mut out = vec![0.0f32; 960];
        r.render(&mut out);
        // The first frame fades in from silence; after that it is the stream.
        for frame in out.chunks(2).skip(2) {
            assert!((frame[0] - 0.25).abs() < 1e-4 && (frame[1] + 0.5).abs() < 1e-4, "{frame:?}");
        }
    }

    #[test]
    fn sixteen_bit_device_gets_scaled_integers() {
        let mut r = renderer(4800, 0.5, -0.5, 48_000, 2);
        let mut out = vec![0i16; 960];
        r.render(&mut out);
        let frame = &out[100..102];
        assert!((frame[0] as i32 - 16_384).abs() < 40, "{frame:?}");
        assert!((frame[1] as i32 + 16_384).abs() < 40, "{frame:?}");
    }

    #[test]
    fn mono_device_gets_both_channels_mixed() {
        let mut r = renderer(4800, 1.0, 0.0, 48_000, 1);
        let mut out = vec![0.0f32; 480];
        r.render(&mut out);
        assert!((out[100] - 0.5).abs() < 1e-4, "{}", out[100]);
    }

    #[test]
    fn surround_device_gets_left_and_right_repeated() {
        let mut r = renderer(4800, 0.2, 0.4, 48_000, 6);
        let mut out = vec![0.0f32; 6 * 200];
        r.render(&mut out);
        let frame = &out[600..606];
        for (c, sample) in frame.iter().enumerate() {
            let expected = if c % 2 == 0 { 0.2 } else { 0.4 };
            assert!((sample - expected).abs() < 1e-4, "{frame:?}");
        }
    }

    #[test]
    fn faster_device_consumes_the_stream_at_the_stream_rate() {
        // A 96 kHz device asks for twice as many frames per second, so 0.1 s
        // of device output must use up about 0.1 s of the 48 kHz stream.
        let mut r = renderer(48_000, 0.1, 0.1, 96_000, 2);
        let before = r.handle.buffer.lock().unwrap().len();
        let mut out = vec![0.0f32; 2 * 9_600];
        r.render(&mut out);
        let used_frames = (before - r.handle.buffer.lock().unwrap().len()) / 2;
        // Within the ±1% the level control may add.
        assert!((4_750..=4_850).contains(&used_frames), "{used_frames}");
    }

    #[test]
    fn empty_ring_plays_silence_not_garbage() {
        let mut r = renderer(0, 0.0, 0.0, 44_100, 2);
        let mut out = vec![1i16; 882];
        r.render(&mut out);
        assert!(out.iter().all(|s| *s == 0));
    }

    #[test]
    fn a_test_tone_plays_over_silence_for_its_duration() {
        let mut r = renderer(0, 0.0, 0.0, 48_000, 2);
        r.handle.play_tone(440.0, 100);
        assert!(r.handle.tone_playing());

        // 50 ms in: a tone at the tone level, on both channels
        let mut out = vec![0.0f32; 2 * 2_400];
        r.render(&mut out);
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - TONE_LEVEL).abs() < 0.01, "peak {peak}");
        assert!(out.chunks(2).all(|f| f[0] == f[1]));
        assert!(r.handle.tone_playing());

        // After 100 ms it has stopped by itself.
        let mut out = vec![0.0f32; 2 * 4_800];
        r.render(&mut out);
        assert!(!r.handle.tone_playing());
        assert!(out[2 * 4_000..].iter().all(|s| *s == 0.0));
    }

    #[test]
    fn the_test_tone_follows_the_volume() {
        let mut r = renderer(0, 0.0, 0.0, 44_100, 2);
        r.handle.set_volume(0.0);
        r.handle.play_tone(1000.0, 200);
        let mut out = vec![0.0f32; 2 * 2_000];
        r.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn latency_is_unknown_until_measured() {
        let handle = PlayerHandle::new();
        assert_eq!(handle.output_latency_ms(), None);
        handle.record_latency(Duration::from_micros(12_500));
        assert_eq!(handle.output_latency_ms(), Some(12.5));
    }

    #[test]
    fn volume_scales_the_output() {
        let mut r = renderer(4800, 0.8, 0.8, 48_000, 2);
        r.handle.set_volume(0.5);
        let mut out = vec![0.0f32; 960];
        r.render(&mut out);
        assert!((out[200] - 0.4).abs() < 1e-4, "{}", out[200]);
    }
}
