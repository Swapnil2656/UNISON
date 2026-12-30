//! Live audio capture
//!
//! Reads audio from an input device (for system audio this is a loopback
//! device such as BlackHole), converts it to the stream format (48 kHz
//! stereo f32) whatever the device delivers, and cuts it into timestamped
//! 20 ms packets.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use syncspeaker_protocol::{
    now_ns, AudioPacket, CHUNK_DURATION_NS, DEFAULT_SAMPLE_RATE, SAMPLES_PER_CHUNK,
};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info};

/// Peaks above this count as "there is sound" (about -80 dBFS)
const SIGNAL_THRESHOLD: f32 = 0.0001;

/// If the capture clock and the system clock disagree by more than this,
/// jump to the system clock instead of slowly steering towards it.
const TIMESTAMP_RESYNC_NS: i64 = 100_000_000;

/// Live measurements of what is being captured, readable from any thread.
#[derive(Debug, Default)]
pub struct CaptureStats {
    level_bits: AtomicU32,
    last_signal_ns: AtomicU64,
    packets: AtomicU64,
}

impl CaptureStats {
    /// Recent peak level, 0.0 (silence) to 1.0 (full scale), with a short decay
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    /// When sound was last captured (`now_ns()` clock), or `None` if never
    pub fn last_signal_ns(&self) -> Option<u64> {
        match self.last_signal_ns.load(Ordering::Relaxed) {
            0 => None,
            ns => Some(ns),
        }
    }

    /// Number of packets produced so far
    pub fn packets(&self) -> u64 {
        self.packets.load(Ordering::Relaxed)
    }
}

/// Turns raw device frames into timestamped stream packets.
///
/// Kept separate from the device code so it can be tested without hardware.
pub struct Packetizer {
    in_channels: usize,
    /// Input frames consumed per output frame (input rate / 48000)
    step: f64,
    /// Position of the next output frame between `prev` and the current input frame
    pos: f64,
    prev: Option<[f32; 2]>,
    /// Converted 48 kHz stereo samples not yet sent
    pending: Vec<f32>,
    sequence: u32,
    next_timestamp: Option<u64>,
    playout_delay_ns: u64,
    packet_tx: UnboundedSender<AudioPacket>,
    stats: Arc<CaptureStats>,
    /// While closed, everything delivered is thrown away
    gate: Option<Arc<AtomicBool>>,
}

impl Packetizer {
    pub fn new(
        in_sample_rate: u32,
        in_channels: u16,
        playout_delay_ns: u64,
        packet_tx: UnboundedSender<AudioPacket>,
        stats: Arc<CaptureStats>,
    ) -> Self {
        Self {
            in_channels: in_channels.max(1) as usize,
            step: in_sample_rate as f64 / DEFAULT_SAMPLE_RATE as f64,
            pos: 0.0,
            prev: None,
            pending: Vec::with_capacity(SAMPLES_PER_CHUNK * 4),
            sequence: 1,
            next_timestamp: None,
            playout_delay_ns,
            packet_tx,
            stats,
            gate: None,
        }
    }

    /// Throw everything away until `gate` is opened (set to true). Used
    /// while a recording stream is still being pointed at the system's
    /// sound, so whatever it picked up before that is never sent.
    pub fn with_gate(mut self, gate: Arc<AtomicBool>) -> Self {
        self.gate = Some(gate);
        self
    }

    /// Feed interleaved samples as delivered by the device at time `now`.
    pub fn push<T>(&mut self, data: &[T], now: u64)
    where
        T: Copy,
        f32: cpal::FromSample<T>,
    {
        if self.gate.as_ref().is_some_and(|g| !g.load(Ordering::Acquire)) {
            return;
        }
        let to_f32 = |s: T| <f32 as cpal::FromSample<T>>::from_sample_(s);
        for frame in data.chunks_exact(self.in_channels) {
            // Mono is sent to both speakers; extra channels beyond the first two are ignored.
            let left = to_f32(frame[0]);
            let right = if self.in_channels > 1 { to_f32(frame[1]) } else { left };
            self.push_frame([left, right]);
        }
        self.emit_chunks(now);
    }

    fn push_frame(&mut self, cur: [f32; 2]) {
        if self.step == 1.0 {
            self.pending.extend_from_slice(&cur);
            return;
        }
        // Linear resampling to 48 kHz.
        let Some(prev) = self.prev else {
            self.prev = Some(cur);
            return;
        };
        while self.pos < 1.0 {
            let t = self.pos as f32;
            self.pending.push(prev[0] + (cur[0] - prev[0]) * t);
            self.pending.push(prev[1] + (cur[1] - prev[1]) * t);
            self.pos += self.step;
        }
        self.pos -= 1.0;
        self.prev = Some(cur);
    }

    fn emit_chunks(&mut self, now: u64) {
        let frame_ns = 1_000_000_000 / DEFAULT_SAMPLE_RATE as u64;

        while self.pending.len() >= SAMPLES_PER_CHUNK {
            let chunk: Vec<f32> = self.pending.drain(..SAMPLES_PER_CHUNK).collect();

            // The newest sample we hold was captured about `now`, so this
            // chunk started one chunk plus whatever is still pending ago.
            let still_pending_ns = (self.pending.len() / 2) as u64 * frame_ns;
            let captured_at = now.saturating_sub(CHUNK_DURATION_NS + still_pending_ns);
            let observed = captured_at + self.playout_delay_ns;

            // Devices deliver audio in bursts, so `observed` jitters by a
            // few milliseconds. Timestamps instead advance by exactly one
            // chunk and are steered gently towards the observed time, which
            // keeps them evenly spaced while following the device's clock.
            let timestamp = match self.next_timestamp {
                Some(expected) => {
                    let error = observed as i64 - expected as i64;
                    if error.abs() > TIMESTAMP_RESYNC_NS {
                        observed
                    } else {
                        (expected as i64 + error / 32) as u64
                    }
                }
                None => observed,
            };
            self.next_timestamp = Some(timestamp + CHUNK_DURATION_NS);

            let peak = chunk.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let level = peak.max(self.stats.level() * 0.85);
            self.stats.level_bits.store(level.to_bits(), Ordering::Relaxed);
            if peak > SIGNAL_THRESHOLD {
                self.stats.last_signal_ns.store(now, Ordering::Relaxed);
            }
            self.stats.packets.fetch_add(1, Ordering::Relaxed);

            let packet = AudioPacket {
                stream_id: 1,
                sequence: self.sequence,
                timestamp,
                samples: chunk,
            };
            self.sequence = self.sequence.wrapping_add(1);

            // Non-blocking; fails only once the receiver is gone (host stopped).
            let _ = self.packet_tx.send(packet);
        }
    }
}

/// Whether an input device carries a computer's own sound (a loopback or
/// "virtual cable" device) rather than a microphone or line input.
///
/// SyncSpeaker only ever captures such devices: anything else would put the
/// room's sound into the stream. Windows' "Stereo Mix" is left out on
/// purpose: it also records SyncSpeaker's own playback, which would echo
/// round and round.
pub fn is_system_sound_source(name: &str) -> bool {
    let name = name.to_lowercase();
    const SOURCES: [&str; 8] = [
        "blackhole",     // macOS
        "soundflower",   // macOS, older
        "loopback",      // Rogue Amoeba Loopback (macOS)
        "vb-audio",      // VB-CABLE (Windows, macOS)
        "cable output",  // VB-CABLE (Windows)
        "voicemeeter",   // VoiceMeeter (Windows)
        "monitor of",    // PulseAudio/PipeWire monitor source (Linux)
        ".monitor",      // the same, by its technical name
    ];
    name == crate::SYSTEM_SOUND_DEVICE_NAME.to_lowercase() || SOURCES.iter().any(|s| name.contains(s))
}

/// Input devices on this computer that carry its own sound, never microphones.
/// Leaves out SyncSpeaker's own capture device, which exists only while hosting.
pub fn list_system_sound_sources() -> Vec<String> {
    crate::list_input_devices()
        .into_iter()
        .filter(|name| name != crate::SYSTEM_SOUND_DEVICE_NAME && is_system_sound_source(name))
        .collect()
}

/// What a capture records
#[derive(Debug, Clone)]
enum CaptureSource {
    /// An input device, by name. Always named: falling back to "the default
    /// input" would mean the microphone.
    Input(String),
    /// What an output device plays (Windows loopback); `None` = the default
    Loopback(Option<String>),
}

/// Audio capture from the system's native audio API
pub struct AudioCapture {
    stream: Option<cpal::Stream>,
    packet_tx: UnboundedSender<AudioPacket>,
    source: CaptureSource,
    playout_delay_ns: u64,
    stats: Arc<CaptureStats>,
    gate: Option<Arc<AtomicBool>>,
    stopping: Arc<AtomicBool>,
}

impl AudioCapture {
    /// Create a capture on the named input device.
    ///
    /// Every packet is stamped to play `playout_delay_ns` after it was captured.
    pub fn new(
        device_name: String,
        playout_delay_ns: u64,
        packet_tx: UnboundedSender<AudioPacket>,
    ) -> Self {
        Self {
            stream: None,
            packet_tx,
            source: CaptureSource::Input(device_name),
            playout_delay_ns,
            stats: Arc::new(CaptureStats::default()),
            gate: None,
            stopping: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Record what an output device plays (`None` = the default output).
    /// Supported by the Windows audio system (WASAPI loopback).
    pub fn loopback(output_device: Option<String>, playout_delay_ns: u64, packet_tx: UnboundedSender<AudioPacket>) -> Self {
        let mut capture = Self::new(String::new(), playout_delay_ns, packet_tx);
        capture.source = CaptureSource::Loopback(output_device);
        capture
    }

    /// Discard everything until `gate` is opened; see `Packetizer::with_gate`
    pub fn with_gate(mut self, gate: Arc<AtomicBool>) -> Self {
        self.gate = Some(gate);
        self
    }

    /// Live capture measurements (level meter, packet count)
    pub fn stats(&self) -> Arc<CaptureStats> {
        self.stats.clone()
    }

    /// Open and start the audio input stream
    pub fn start(&mut self) -> Result<()> {
        let host = cpal::default_host();

        let device = match &self.source {
            CaptureSource::Input(name) => host
                .input_devices()
                .context("Failed to list audio input devices")?
                .find(|d| d.name().map(|n| n == *name).unwrap_or(false))
                .with_context(|| format!("Input device '{}' not found", name))?,
            CaptureSource::Loopback(Some(name)) => host
                .output_devices()
                .context("Failed to list audio output devices")?
                .find(|d| d.name().map(|n| n == *name).unwrap_or(false))
                .with_context(|| format!("Output device '{}' not found", name))?,
            CaptureSource::Loopback(None) => host.default_output_device().context("No audio output device found")?,
        };
        let device_label = device.name().unwrap_or_default();

        // Use whatever format the device runs at and convert, rather than
        // demanding 48 kHz stereo (which many devices cannot provide). A
        // loopback records in the output's own format.
        let supported = match &self.source {
            CaptureSource::Input(_) => device.default_input_config(),
            CaptureSource::Loopback(_) => device.default_output_config(),
        }
        .with_context(|| format!("Could not read the format of '{}'", device_label))?;
        let config: cpal::StreamConfig = supported.clone().into();

        info!(
            "Audio input device: {} ({} Hz, {} ch, {:?})",
            device_label,
            config.sample_rate.0,
            config.channels,
            supported.sample_format()
        );

        let mut packetizer = Packetizer::new(
            config.sample_rate.0,
            config.channels,
            self.playout_delay_ns,
            self.packet_tx.clone(),
            self.stats.clone(),
        );
        if let Some(gate) = &self.gate {
            packetizer = packetizer.with_gate(gate.clone());
        }

        self.stopping.store(false, Ordering::Release);
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, packetizer, self.stopping.clone()),
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, packetizer, self.stopping.clone()),
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, packetizer, self.stopping.clone()),
            cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, packetizer, self.stopping.clone()),
            cpal::SampleFormat::I8 => build_stream::<i8>(&device, &config, packetizer, self.stopping.clone()),
            cpal::SampleFormat::U8 => build_stream::<u8>(&device, &config, packetizer, self.stopping.clone()),
            cpal::SampleFormat::F64 => build_stream::<f64>(&device, &config, packetizer, self.stopping.clone()),
            other => anyhow::bail!("'{}' uses an unsupported sample format ({:?})", device_label, other),
        }
        .with_context(|| {
            format!(
                "Could not open '{}' for capture. Check that this app is allowed to use the microphone in the system's privacy settings.",
                device_label
            )
        })?;

        stream.play().context("Failed to start audio capture")?;
        self.stream = Some(stream);
        Ok(())
    }

    /// Stop the audio input stream
    pub fn stop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if self.stream.take().is_some() {
            info!("Audio capture stopped");
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut packetizer: Packetizer,
    stopping: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    device.build_input_stream(
        config,
        move |data: &[T], _info: &cpal::InputCallbackInfo| packetizer.push(data, now_ns()),
        move |err| {
            if !stopping.load(Ordering::Acquire) {
                error!("Audio capture error: {}", err);
            }
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    const DELAY: u64 = 500_000_000;
    const START: u64 = 1_700_000_000_000_000_000;

    fn drain(rx: &mut tokio::sync::mpsc::UnboundedReceiver<AudioPacket>) -> Vec<AudioPacket> {
        let mut packets = Vec::new();
        while let Ok(p) = rx.try_recv() {
            packets.push(p);
        }
        packets
    }

    /// Feed `seconds` of a constant signal in device-sized bursts.
    fn run(rate: u32, channels: u16, burst_frames: usize, seconds: f64, value: f32) -> (Vec<AudioPacket>, Arc<CaptureStats>) {
        let (tx, mut rx) = unbounded_channel();
        let stats = Arc::new(CaptureStats::default());
        let mut p = Packetizer::new(rate, channels, DELAY, tx, stats.clone());

        let burst = vec![value; burst_frames * channels as usize];
        let burst_ns = burst_frames as u64 * 1_000_000_000 / rate as u64;
        let bursts = (seconds * rate as f64 / burst_frames as f64) as u64;
        for i in 0..bursts {
            p.push(&burst, START + (i + 1) * burst_ns);
        }
        (drain(&mut rx), stats)
    }

    #[test]
    fn native_format_passes_through_in_20ms_packets() {
        let (packets, stats) = run(48_000, 2, 512, 1.0, 0.25);
        // 1 s is 50 chunks; the last partial burst may hold one back.
        assert!((49..=50).contains(&packets.len()), "{}", packets.len());
        assert_eq!(stats.packets(), packets.len() as u64);
        for p in &packets {
            assert_eq!(p.samples.len(), SAMPLES_PER_CHUNK);
            assert!(p.samples.iter().all(|s| *s == 0.25));
        }
    }

    #[test]
    fn timestamps_are_unique_evenly_spaced_and_in_the_future() {
        // 4096-frame bursts carry more than four chunks each: the old code
        // stamped those with (nearly) the same time.
        let (packets, _) = run(48_000, 2, 4096, 2.0, 0.1);
        assert!(packets.len() > 90);

        for pair in packets.windows(2) {
            let gap = pair[1].timestamp as i64 - pair[0].timestamp as i64;
            assert!((gap - CHUNK_DURATION_NS as i64).abs() < 2_000_000, "gap {gap}");
            assert_eq!(pair[1].sequence, pair[0].sequence + 1);
        }

        // First chunk: captured from START to START+20ms, so it plays at START+delay.
        let first = packets[0].timestamp as i64 - (START + DELAY) as i64;
        assert!(first.abs() < 5_000_000, "first packet off by {first} ns");

        // And they keep following real time rather than drifting away from it.
        let last = packets.last().unwrap();
        let expected = START + DELAY + (packets.len() as u64 - 1) * CHUNK_DURATION_NS;
        let drift = last.timestamp as i64 - expected as i64;
        assert!(drift.abs() < 5_000_000, "drifted {drift} ns");
    }

    #[test]
    fn mono_microphone_at_44100_becomes_48k_stereo() {
        let (packets, _) = run(44_100, 1, 441, 1.0, 0.5);
        // 1 s of input must still be about 1 s (50 chunks) of output.
        assert!((48..=50).contains(&packets.len()), "{}", packets.len());
        for p in &packets {
            assert_eq!(p.samples.len(), SAMPLES_PER_CHUNK);
            assert!(p.samples.iter().all(|s| (*s - 0.5).abs() < 1e-6));
        }
    }

    #[test]
    fn high_rate_device_is_downsampled() {
        let (packets, _) = run(96_000, 2, 1024, 1.0, -0.5);
        assert!((48..=50).contains(&packets.len()), "{}", packets.len());
        assert!(packets[0].samples.iter().all(|s| (*s + 0.5).abs() < 1e-6));
    }

    #[test]
    fn microphones_are_never_system_sound() {
        for mic in [
            "MacBook Air Microphone",
            "MacBook Pro Microphone",
            "External Microphone",
            "AirPods Pro",
            "Microphone Array (Realtek(R) Audio)",
            "Headset Microphone (USB Audio)",
            "Built-in Audio Analog Stereo",
            "Stereo Mix (Realtek(R) Audio)",
            "iPhone Microphone",
            "",
        ] {
            assert!(!is_system_sound_source(mic), "{mic} must not be captured");
        }
    }

    #[test]
    fn loopback_devices_are_system_sound() {
        for source in [
            "BlackHole 2ch",
            "BlackHole 16ch",
            "Soundflower (2ch)",
            "Loopback Audio",
            "CABLE Output (VB-Audio Virtual Cable)",
            "VoiceMeeter Output (VB-Audio VoiceMeeter VAIO)",
            "Monitor of SyncSpeaker",
            "alsa_output.pci-0000_00_1f.3.analog-stereo.monitor",
            crate::SYSTEM_SOUND_DEVICE_NAME,
        ] {
            assert!(is_system_sound_source(source), "{source} carries the computer's sound");
        }
    }

    #[test]
    fn nothing_is_sent_until_the_gate_opens() {
        let (tx, mut rx) = unbounded_channel();
        let gate = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(CaptureStats::default());
        let mut p = Packetizer::new(48_000, 2, DELAY, tx, stats).with_gate(gate.clone());

        // Sound picked up before the recording was pointed at the system
        p.push(&vec![0.9f32; SAMPLES_PER_CHUNK * 3], START);
        assert!(drain(&mut rx).is_empty());

        gate.store(true, Ordering::Release);
        p.push(&vec![0.2f32; SAMPLES_PER_CHUNK], START + CHUNK_DURATION_NS);
        let packets = drain(&mut rx);
        assert_eq!(packets.len(), 1);
        assert!(packets[0].samples.iter().all(|s| *s == 0.2), "nothing from before the gate opened");
        // Its timestamp follows the moment it was captured, not the discarded audio.
        let due = packets[0].timestamp as i64 - (START + DELAY) as i64;
        assert!(due.abs() < 2_000_000, "{due}");
    }

    #[test]
    fn integer_samples_are_scaled_to_float() {
        let (tx, mut rx) = unbounded_channel();
        let stats = Arc::new(CaptureStats::default());
        let mut p = Packetizer::new(48_000, 2, DELAY, tx, stats);
        p.push(&vec![i16::MAX / 2; SAMPLES_PER_CHUNK], START);
        let packets = drain(&mut rx);
        assert_eq!(packets.len(), 1);
        assert!(packets[0].samples.iter().all(|s| (*s - 0.5).abs() < 0.001));
    }

    #[test]
    fn level_meter_tells_sound_from_silence() {
        let (_, silent) = run(48_000, 2, 512, 0.5, 0.0);
        assert_eq!(silent.level(), 0.0);
        assert_eq!(silent.last_signal_ns(), None);

        let (_, loud) = run(48_000, 2, 512, 0.5, 0.6);
        assert!((loud.level() - 0.6).abs() < 1e-6);
        assert!(loud.last_signal_ns().is_some());
    }
}
