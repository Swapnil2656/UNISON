//! SyncSpeaker session pipelines
//!
//! Glue between the building blocks. Both pipelines end in the same place:
//! a jitter buffer whose packets are released into a player's ring buffer
//! when their timestamp comes due.
//!
//! ```text
//! host:    capture ─► packets ─┬─► jitter ─► (due on host clock)  ─► ring ─► speakers
//!                              └─► network
//! client:  network ─► jitter ─► (due on host clock, mapped to the
//!                                local clock by clock sync)        ─► ring ─► speakers
//! ```
//!
//! No audio devices are touched here, so the whole path can be exercised in
//! tests with synthetic packets.

pub mod file_player;
pub mod queue;
pub mod speakers;
pub use file_player::{FilePlayer, Transport};
pub use queue::{sanitize_upload_filename, HostQueueEntry, SessionQueue};
pub use speakers::{effective_settings, SpeakerMixer, SpeakerSetup};

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use syncspeaker_audio::{
    apply_speaker_settings, opus_available, release_due, EqSettings, JitterBuffer, OpusDecoder,
    OpusEncoder, PlayerHandle, SharedSampleBuffer, StereoEq,
};
use syncspeaker_network::{Connection, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket, Message, QueueSnapshot, SpeakerReport, SpeakerSettings, TrackUploadError};
use syncspeaker_sync::{ClockSync, SyncState};
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio::task::JoinHandle;
use tracing::{info, warn};

/// How often the schedulers look for packets that have come due
const SCHEDULER_TICK: Duration = Duration::from_millis(2);

/// Largest manual sync adjustment a listener can dial in, either way
pub const MAX_TRIM_MS: i64 = 250;

/// Largest delay the host can give one speaker, either way, in milliseconds.
/// Enough for distance in a large room and for Bluetooth speakers.
pub const MAX_SPEAKER_DELAY_MS: f32 = 250.0;

/// How often a speaker tells the host how it is doing
const REPORT_INTERVAL: Duration = Duration::from_secs(1);

fn delay_ns(delay_ms: f32) -> i64 {
    let ms = if delay_ms.is_finite() { delay_ms } else { 0.0 };
    (ms.clamp(-MAX_SPEAKER_DELAY_MS, MAX_SPEAKER_DELAY_MS) as f64 * 1_000_000.0) as i64
}

/// The clock a device schedules playback against.
///
/// In the app this is always the system clock. Tests use a skewed clock to
/// stand in for a second computer whose clock is set differently.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalClock {
    skew_ns: i64,
}

impl LocalClock {
    /// The system clock
    pub fn system() -> Self {
        Self { skew_ns: 0 }
    }

    /// A clock that reads `skew_ns` more than the system clock
    pub fn skewed(skew_ns: i64) -> Self {
        Self { skew_ns }
    }

    /// Current time on this clock, in nanoseconds
    pub fn now_ns(&self) -> u64 {
        self.from_system(proto::now_ns())
    }

    /// Convert a system-clock reading to this clock
    pub fn from_system(&self, system_ns: u64) -> u64 {
        (system_ns as i128 + self.skew_ns as i128).max(0) as u64
    }
}

/// Make short sleeps actually short.
///
/// The schedulers wake every 2 ms. Windows by default only wakes sleeping
/// threads on a ~15.6 ms tick, which would let each device release audio up
/// to that much late, each at a different moment. Asking for 1 ms timer
/// resolution is the standard remedy for media software. Other systems
/// already have fine-grained timers.
fn enable_precise_timers() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            #[link(name = "winmm")]
            extern "system" {
                #[allow(non_snake_case)]
                fn timeBeginPeriod(uPeriod: u32) -> u32;
            }
            // SAFETY: a plain Win32 call taking an integer. The request
            // lasts for the life of the process, which is what is wanted.
            unsafe {
                timeBeginPeriod(1);
            }
        });
    }
}

fn stream_format() -> (u32, u16) {
    (proto::DEFAULT_SAMPLE_RATE, proto::DEFAULT_CHANNELS)
}

/// Live measurements of what the host is sending
#[derive(Debug, Default)]
struct HostStats {
    packets_sent: AtomicU64,
    peak_left: AtomicU32,
    peak_right: AtomicU32,
    rms: AtomicU32,
    /// 32 log-spaced FFT magnitude bands (30 Hz..18 kHz), normalized 0.0..1.0 (-60..0 dBFS)
    spectrum: Mutex<[f32; SPECTRUM_BANDS]>,
}

/// Number of logarithmic frequency bands computed by the real-time FFT analyzer
pub const SPECTRUM_BANDS: usize = 32;
const FFT_SIZE: usize = 1024;

/// What the host is sending, for display
#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct HostAudioStats {
    pub packets_sent: u64,
    /// Recent peak per channel, 0.0 to 1.0, after the master gain
    pub peak_left: f32,
    pub peak_right: f32,
    /// Recent RMS level, 0.0 to 1.0
    pub rms: f32,
    /// 32 real FFT bands (30 Hz to 18 kHz), normalized 0.0 (-60 dBFS) to 1.0 (0 dBFS)
    pub spectrum: [f32; SPECTRUM_BANDS],
}

fn store_f32(cell: &AtomicU32, value: f32) {
    cell.store(value.to_bits(), Ordering::Relaxed);
}

fn load_f32(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Ordering::Relaxed))
}

/// Host side: sends packets to the clients and plays them locally, both on
/// the same timeline.
pub struct HostPipeline {
    tasks: Vec<JoinHandle<()>>,
    jitter: Arc<Mutex<JitterBuffer>>,
    monitor: Option<SharedSampleBuffer>,
    /// Master gain applied to everything sent, as f32 bits
    gain: Arc<AtomicU32>,
    /// Master 3-band EQ and soft limiter applied before broadcasting
    eq: Arc<Mutex<EqSettings>>,
    /// Opus bitrate in kbps when using compressed streaming (`0` = uncompressed PCM)
    opus_bitrate_kbps: Arc<AtomicU32>,
    /// Delay of the host's own speakers, for aligning them with the others
    monitor_delay_ns: Arc<AtomicI64>,
    stats: Arc<HostStats>,
}

impl HostPipeline {
    /// `packets` are timestamped on the host clock (the system clock).
    /// `monitor` is the ring buffer of the host's own player, or `None` if
    /// the host should stay silent.
    pub fn start(
        server: Arc<StreamServer>,
        packets: UnboundedReceiver<AudioPacket>,
        monitor: Option<SharedSampleBuffer>,
    ) -> Self {
        Self::start_with(Some(server), packets, monitor)
    }

    /// Play `packets` on this computer only, on schedule (previewing a file)
    pub fn start_local(packets: UnboundedReceiver<AudioPacket>, monitor: SharedSampleBuffer) -> Self {
        Self::start_with(None, packets, Some(monitor))
    }

    fn start_with(
        server: Option<Arc<StreamServer>>,
        mut packets: UnboundedReceiver<AudioPacket>,
        monitor: Option<SharedSampleBuffer>,
    ) -> Self {
        enable_precise_timers();
        let jitter = Arc::new(Mutex::new(JitterBuffer::new(0, 5000, 20)));
        let gain = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let eq = Arc::new(Mutex::new(EqSettings::default()));
        let opus_bitrate_kbps = Arc::new(AtomicU32::new(0));
        let monitor_delay_ns = Arc::new(AtomicI64::new(0));
        let stats = Arc::new(HostStats::default());
        let mut tasks = Vec::new();

        {
            let jitter = jitter.clone();
            let gain = gain.clone();
            let eq = eq.clone();
            let opus_bitrate_kbps = opus_bitrate_kbps.clone();
            let stats = stats.clone();
            let has_monitor = monitor.is_some();
            tasks.push(tokio::spawn(async move {
                let mut dsp = StereoEq::new(proto::DEFAULT_SAMPLE_RATE);
                let mut fft_ring = vec![0.0f32; FFT_SIZE];
                let mut fft_pos = 0usize;
                let mut fft_filled = 0usize;
                let mut opus_enc: Option<(u32, OpusEncoder)> = None;
                while let Some(mut packet) = packets.recv().await {
                    let g = load_f32(&gain);
                    if g != 1.0 {
                        packet.samples.iter_mut().for_each(|s| *s *= g);
                    }
                    let current_eq = *eq.lock().unwrap_or_else(|e| e.into_inner());
                    dsp.set_settings(current_eq);
                    dsp.process(&mut packet.samples);
                    record_levels(&stats, &packet.samples);

                    // Feed mono mix into rolling FFT window (post-EQ so EQ moves visibly on the analyzer)
                    for frame in packet.samples.chunks_exact(2) {
                        fft_ring[fft_pos] = 0.5 * (frame[0] + frame[1]);
                        fft_pos = (fft_pos + 1) % FFT_SIZE;
                        fft_filled = (fft_filled + 1).min(FFT_SIZE);
                    }
                    if fft_filled == FFT_SIZE {
                        let bands = compute_spectrum_32(&fft_ring, fft_pos, proto::DEFAULT_SAMPLE_RATE);
                        let mut spec = stats.spectrum.lock().unwrap_or_else(|e| e.into_inner());
                        for (slot, &now) in spec.iter_mut().zip(bands.iter()) {
                            *slot = now.max(*slot * 0.72);
                        }
                    }

                    if let Some(server) = &server {
                        let kbps = opus_bitrate_kbps.load(Ordering::Relaxed);
                        if kbps > 0 && opus_available() {
                            if opus_enc.as_ref().is_none_or(|(b, _)| *b != kbps) {
                                opus_enc = OpusEncoder::new(
                                    proto::DEFAULT_SAMPLE_RATE,
                                    proto::DEFAULT_CHANNELS,
                                    kbps * 1000,
                                )
                                .ok()
                                .map(|enc| (kbps, enc));
                            }
                            if let Some((_, enc)) = opus_enc.as_mut() {
                                match enc.encode(&packet.samples) {
                                    Ok(data) => {
                                        let _ = server.broadcast_opus(&proto::OpusPacket {
                                            stream_id: packet.stream_id,
                                            sequence: packet.sequence,
                                            timestamp: packet.timestamp,
                                            data,
                                        });
                                        stats.packets_sent.fetch_add(1, Ordering::Relaxed);
                                    }
                                    Err(e) => warn!("Opus encode failed, falling back to PCM: {e}"),
                                }
                            } else if let Err(e) = server.broadcast_audio(&packet) {
                                warn!("Could not send audio packet: {}", e);
                            } else {
                                stats.packets_sent.fetch_add(1, Ordering::Relaxed);
                            }
                        } else if let Err(e) = server.broadcast_audio(&packet) {
                            warn!("Could not send audio packet: {}", e);
                        } else {
                            stats.packets_sent.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    if has_monitor {
                        jitter.lock().unwrap().push(packet);
                    }
                }
                info!("Audio source ended");
            }));
        }

        if let Some(ring) = monitor.clone() {
            let jitter = jitter.clone();
            let monitor_delay_ns = monitor_delay_ns.clone();
            let (sample_rate, channels) = stream_format();
            tasks.push(tokio::spawn(async move {
                loop {
                    {
                        let shift = monitor_delay_ns.load(Ordering::Relaxed) as i128;
                        let mut jitter = jitter.lock().unwrap();
                        let mut ring = ring.lock().unwrap();
                        // The host's clock is the timeline: no conversion needed.
                        release_due(
                            &mut jitter,
                            &mut ring,
                            proto::now_ns(),
                            sample_rate,
                            channels,
                            |ts| (ts as i128 + shift).max(0) as u64,
                            |_| {},
                        );
                    }
                    tokio::time::sleep(SCHEDULER_TICK).await;
                }
            }));
        }

        Self {
            tasks,
            jitter,
            monitor,
            gain,
            eq,
            opus_bitrate_kbps,
            monitor_delay_ns,
            stats,
        }
    }

    /// Enable or disable Opus compression on the broadcast stream.
    /// Passing `0` switches back to uncompressed PCM.
    pub fn set_opus_bitrate_kbps(&self, kbps: u32) {
        let val = if kbps == 0 || !opus_available() { 0 } else { kbps.clamp(64, 320) };
        self.opus_bitrate_kbps.store(val, Ordering::Relaxed);
    }

    pub fn opus_bitrate_kbps(&self) -> u32 {
        self.opus_bitrate_kbps.load(Ordering::Relaxed)
    }

    /// Update the master 3-band EQ and soft limiter settings
    pub fn set_eq(&self, settings: EqSettings) {
        *self.eq.lock().unwrap_or_else(|e| e.into_inner()) = settings.clamped();
    }

    /// Current master EQ and limiter settings
    pub fn eq(&self) -> EqSettings {
        *self.eq.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Master gain for everything sent, 0.0 to 2.0 (+6 dB)
    pub fn set_gain(&self, gain: f32) {
        let gain = if gain.is_finite() { gain.clamp(0.0, 2.0) } else { 1.0 };
        store_f32(&self.gain, gain);
    }

    pub fn gain(&self) -> f32 {
        load_f32(&self.gain)
    }

    /// Delay the host's own speakers, like `SpeakerSettings::delay_ms` does
    /// for the others
    pub fn set_monitor_delay_ms(&self, delay_ms: f32) {
        self.monitor_delay_ns.store(delay_ns(delay_ms), Ordering::Relaxed);
    }

    pub fn monitor_delay_ms(&self) -> f32 {
        self.monitor_delay_ns.load(Ordering::Relaxed) as f32 / 1_000_000.0
    }

    /// Drop everything queued for the host's own speakers (pause, seek, stop)
    pub fn flush(&self) {
        self.jitter.lock().unwrap().clear();
        if let Some(ring) = &self.monitor {
            ring.lock().unwrap().clear();
        }
    }

    pub fn stats(&self) -> HostAudioStats {
        HostAudioStats {
            packets_sent: self.stats.packets_sent.load(Ordering::Relaxed),
            peak_left: load_f32(&self.stats.peak_left),
            peak_right: load_f32(&self.stats.peak_right),
            rms: load_f32(&self.stats.rms),
            spectrum: *self.stats.spectrum.lock().unwrap_or_else(|e| e.into_inner()),
        }
    }
}

/// Pure-Rust in-place Radix-2 Cooley-Tukey FFT on a 1024-sample Hann-windowed ring buffer,
/// grouped into 32 log-spaced frequency bands from 30 Hz to 18 kHz (-60..0 dBFS -> 0..1).
pub fn compute_spectrum_32(ring: &[f32], start: usize, sample_rate: u32) -> [f32; SPECTRUM_BANDS] {
    let mut re = [0.0f32; FFT_SIZE];
    let mut im = [0.0f32; FFT_SIZE];
    let n = FFT_SIZE;
    let n_f = n as f32;

    // Apply Hann window while unwrapping ring buffer in chronological order
    for i in 0..n {
        let sample = ring[(start + i) % n];
        let win = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (n_f - 1.0)).cos());
        re[i] = sample * win;
    }

    // Bit-reversal permutation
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
        }
    }

    // Iterative butterflies
    let mut len = 2usize;
    while len <= n {
        let half = len / 2;
        let angle = -std::f32::consts::TAU / len as f32;
        let (wlen_im, wlen_re) = angle.sin_cos();
        let mut i = 0;
        while i < n {
            let (mut wre, mut wim) = (1.0f32, 0.0f32);
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * wre - im[i + k + half] * wim;
                let v_im = re[i + k + half] * wim + im[i + k + half] * wre;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = wre * wlen_re - wim * wlen_im;
                wim = wre * wlen_im + wim * wlen_re;
                wre = next_re;
            }
            i += len;
        }
        len <<= 1;
    }

    // Map FFT bins to 32 log-spaced bands (30 Hz..18 kHz)
    let sr = sample_rate.max(1) as f32;
    let f_min = 30.0f32;
    let f_max = (sr * 0.45).min(18_000.0);
    let ratio = f_max / f_min;
    let norm = 4.0 / n_f; // compensate Hann coherent gain (~0.5) & single-sided spectrum (2/N)
    let mut bands = [0.0f32; SPECTRUM_BANDS];

    for b in 0..SPECTRUM_BANDS {
        let f0 = f_min * ratio.powf(b as f32 / SPECTRUM_BANDS as f32);
        let f1 = f_min * ratio.powf((b + 1) as f32 / SPECTRUM_BANDS as f32);
        let k0 = ((f0 * n_f / sr).floor() as usize).clamp(1, n / 2 - 1);
        let k1 = ((f1 * n_f / sr).ceil() as usize).clamp(k0, n / 2 - 1);

        let mut peak = 0.0f32;
        for k in k0..=k1 {
            let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() * norm;
            if mag > peak {
                peak = mag;
            }
        }
        let db = if peak <= 1e-6 { -120.0 } else { 20.0 * peak.log10() };
        bands[b] = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    }

    bands
}

/// Keep a meter that jumps up at once and falls back gradually
fn record_levels(stats: &HostStats, samples: &[f32]) {
    let (mut peak_l, mut peak_r, mut sum) = (0.0f32, 0.0f32, 0.0f32);
    for frame in samples.chunks_exact(2) {
        peak_l = peak_l.max(frame[0].abs());
        peak_r = peak_r.max(frame[1].abs());
        sum += frame[0] * frame[0] + frame[1] * frame[1];
    }
    let rms = (sum / samples.len().max(1) as f32).sqrt();
    let fall = |cell: &AtomicU32, now: f32| store_f32(cell, now.max(load_f32(cell) * 0.85));
    fall(&stats.peak_left, peak_l);
    fall(&stats.peak_right, peak_r);
    fall(&stats.rms, rms);
}

impl Drop for HostPipeline {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// A point-in-time view of a client's synchronization, for display
#[derive(Debug, Clone, Serialize)]
pub struct ClientSnapshot {
    /// False once the host has gone away
    pub connected: bool,
    /// Why the connection ended, when the host said (e.g. it removed us)
    pub ended_reason: Option<String>,
    pub sync_state: SyncState,
    /// True once audio is being scheduled (enough clock measurements taken)
    pub ready: bool,
    /// Host clock minus this device's clock, in milliseconds
    pub offset_ms: f64,
    pub rtt_ms: f64,
    pub drift_ms_per_sec: f64,
    /// Audio waiting in the jitter buffer, in milliseconds
    pub buffer_ms: f64,
    pub packets_received: u64,
    /// Packets discarded because they arrived too late to play in time
    pub late_drops: u64,
    /// Manual adjustment: positive plays later, negative earlier
    pub trim_ms: i64,
    /// How the host set this speaker up
    pub settings: SpeakerSettings,
    /// Delay of the sound card, as it reports it
    pub output_latency_ms: Option<f32>,
}

/// Client side: receives packets, keeps a clock offset to the host, and
/// plays each packet when its host timestamp comes due locally.
pub struct ClientPipeline {
    sync: Arc<Mutex<ClockSync>>,
    jitter: Arc<Mutex<JitterBuffer>>,
    connected: Arc<AtomicBool>,
    ended_reason: Arc<Mutex<Option<String>>>,
    trim_ns: Arc<AtomicI64>,
    settings: Arc<Mutex<SpeakerSettings>>,
    packets_received: Arc<AtomicU64>,
    queue: Arc<Mutex<QueueSnapshot>>,
    now_playing: Arc<Mutex<Option<proto::NowPlayingInfo>>>,
    stats: Arc<HostStats>,
    last_upload_error: Arc<Mutex<Option<TrackUploadError>>>,
    outgoing: mpsc::Sender<Message>,
    player: PlayerHandle,
    tasks: Vec<JoinHandle<()>>,
}

impl ClientPipeline {
    /// Play the session arriving on `conn` through `player`.
    pub fn start(conn: Connection, player: PlayerHandle, clock: LocalClock) -> Self {
        enable_precise_timers();
        let Connection {
            mut incoming,
            outgoing,
            ..
        } = conn;
        let ring = player.buffer();

        let sync = Arc::new(Mutex::new(ClockSync::new()));
        let jitter = Arc::new(Mutex::new(JitterBuffer::new(50, 1000, 20)));
        let connected = Arc::new(AtomicBool::new(true));
        let ended_reason = Arc::new(Mutex::new(None));
        let trim_ns = Arc::new(AtomicI64::new(0));
        let settings = Arc::new(Mutex::new(SpeakerSettings::default()));
        let packets_received = Arc::new(AtomicU64::new(0));
        let queue = Arc::new(Mutex::new(QueueSnapshot::default()));
        let now_playing = Arc::new(Mutex::new(None));
        let stats = Arc::new(HostStats::default());
        let last_upload_error = Arc::new(Mutex::new(None));
        let mut tasks = Vec::new();

        // Receive audio, clock-sync answers and instructions from the host.
        {
            let sync = sync.clone();
            let jitter = jitter.clone();
            let connected = connected.clone();
            let ended_reason = ended_reason.clone();
            let settings = settings.clone();
            let packets_received = packets_received.clone();
            let queue = queue.clone();
            let now_playing = now_playing.clone();
            let stats = stats.clone();
            let last_upload_error = last_upload_error.clone();
            let player = player.clone();
            let ring = ring.clone();
            tasks.push(tokio::spawn(async move {
                let mut opus_dec: Option<OpusDecoder> = None;
                let mut fft_ring = vec![0.0f32; FFT_SIZE];
                let mut fft_pos = 0usize;
                let mut fft_filled = 0usize;
                let mut feed_stats = |samples: &[f32]| {
                    record_levels(&stats, samples);
                    for frame in samples.chunks_exact(2) {
                        fft_ring[fft_pos] = 0.5 * (frame[0] + frame[1]);
                        fft_pos = (fft_pos + 1) % FFT_SIZE;
                        fft_filled = (fft_filled + 1).min(FFT_SIZE);
                    }
                    if fft_filled == FFT_SIZE {
                        let bands = compute_spectrum_32(&fft_ring, fft_pos, proto::DEFAULT_SAMPLE_RATE);
                        let mut spec = stats.spectrum.lock().unwrap_or_else(|e| e.into_inner());
                        for (slot, &now) in spec.iter_mut().zip(bands.iter()) {
                            *slot = now.max(*slot * 0.72);
                        }
                    }
                };
                let clear_stats = || {
                    store_f32(&stats.peak_left, 0.0);
                    store_f32(&stats.peak_right, 0.0);
                    store_f32(&stats.rms, 0.0);
                    *stats.spectrum.lock().unwrap_or_else(|e| e.into_inner()) = [0.0; SPECTRUM_BANDS];
                };
                while let Some(received) = incoming.recv().await {
                    match received.message {
                        Message::AudioData(packet) => {
                            packets_received.fetch_add(1, Ordering::Relaxed);
                            feed_stats(&packet.samples);
                            jitter.lock().unwrap().push(packet);
                        }
                        Message::AudioOpus(opus) => {
                            if opus_dec.is_none() {
                                opus_dec = OpusDecoder::new(
                                    proto::DEFAULT_SAMPLE_RATE,
                                    proto::DEFAULT_CHANNELS,
                                )
                                .ok();
                            }
                            if let Some(dec) = opus_dec.as_mut() {
                                match dec.decode(&opus.data, proto::FRAMES_PER_CHUNK) {
                                    Ok(samples) => {
                                        packets_received.fetch_add(1, Ordering::Relaxed);
                                        feed_stats(&samples);
                                        jitter.lock().unwrap().push(AudioPacket {
                                            stream_id: opus.stream_id,
                                            sequence: opus.sequence,
                                            timestamp: opus.timestamp,
                                            samples,
                                        });
                                    }
                                    Err(e) => warn!("Could not decode Opus frame: {e}"),
                                }
                            }
                        }
                        Message::SyncResponse(resp) => sync.lock().unwrap().add_measurement(
                            resp.client_send_time,
                            resp.host_recv_time,
                            resp.host_send_time,
                            clock.from_system(received.received_at_ns),
                        ),
                        Message::SpeakerSettings(new) => *settings.lock().unwrap() = new,
                        Message::TestTone(tone) => player.play_tone(tone.frequency_hz, tone.duration_ms),
                        Message::QueueState(snapshot) => {
                            *queue.lock().unwrap_or_else(|e| e.into_inner()) = snapshot;
                        }
                        Message::NowPlaying(info) => {
                            *now_playing.lock().unwrap_or_else(|e| e.into_inner()) =
                                (!info.title.trim().is_empty()).then_some(info);
                        }
                        Message::TrackUploadError(err) => {
                            *last_upload_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(err);
                        }
                        // The host paused, stopped or jumped elsewhere in the
                        // file: what is queued here is no longer wanted.
                        Message::Pause | Message::Stop | Message::Seek(_) => {
                            clear_stats();
                            jitter.lock().unwrap().clear();
                            ring.lock().unwrap().clear();
                        }
                        Message::Error(e) if e.code == proto::error_codes::REMOVED => {
                            *ended_reason.lock().unwrap() = Some(e.message);
                            break;
                        }
                        Message::Disconnect => break,
                        _ => {}
                    }
                }
                info!("Connection to host ended");
                connected.store(false, Ordering::Relaxed);
                clear_stats();
                sync.lock().unwrap().mark_lost();
                jitter.lock().unwrap().clear();
                ring.lock().unwrap().clear();
            }));
        }

        // Keep measuring the clock offset: quickly at first, then about once a second.
        {
            let sync = sync.clone();
            let outgoing = outgoing.clone();
            tasks.push(tokio::spawn(async move {
                loop {
                    let request = Message::SyncRequest(proto::SyncRequest {
                        client_send_time: clock.now_ns(),
                    });
                    if outgoing.send(request).await.is_err() {
                        break; // disconnected
                    }
                    let interval = sync.lock().unwrap().suggested_interval();
                    tokio::time::sleep(interval).await;
                }
            }));
        }

        // Tell the host how this speaker is doing.
        let outgoing_for_caller = outgoing.clone();
        {
            let sync = sync.clone();
            let jitter = jitter.clone();
            let packets_received = packets_received.clone();
            let player = player.clone();
            tasks.push(tokio::spawn(async move {
                loop {
                    tokio::time::sleep(REPORT_INTERVAL).await;
                    let (diagnostics, synced) = {
                        let sync = sync.lock().unwrap();
                        (sync.diagnostics(), sync.is_ready())
                    };
                    let buffer = jitter.lock().unwrap().stats();
                    let report = SpeakerReport {
                        synced,
                        clock_offset_ms: diagnostics.offset_ms as f32,
                        rtt_ms: diagnostics.rtt_ms as f32,
                        drift_ms_per_s: diagnostics.drift_ms_per_sec as f32,
                        buffer_ms: buffer.level_ms as f32,
                        output_latency_ms: player.output_latency_ms().unwrap_or(-1.0),
                        packets_received: packets_received.load(Ordering::Relaxed),
                        packets_dropped: buffer.late_drops,
                    };
                    if outgoing.send(Message::SpeakerReport(report)).await.is_err() {
                        break;
                    }
                }
            }));
        }

        // Play each packet when its time comes.
        {
            let sync = sync.clone();
            let jitter = jitter.clone();
            let trim_ns = trim_ns.clone();
            let settings = settings.clone();
            let (sample_rate, channels) = stream_format();
            tasks.push(tokio::spawn(async move {
                loop {
                    // Until the offset is known, playing would mean playing
                    // at the wrong time. Packets wait in the jitter buffer.
                    let offset_ns = {
                        let sync = sync.lock().unwrap();
                        sync.is_ready().then(|| sync.offset_ns())
                    };
                    if let Some(offset_ns) = offset_ns {
                        let current = *settings.lock().unwrap();
                        let shift = trim_ns.load(Ordering::Relaxed) as i128 + delay_ns(current.delay_ms) as i128
                            - offset_ns as i128;
                        let to_local = |host_ts: u64| (host_ts as i128 + shift).max(0) as u64;

                        let mut jitter = jitter.lock().unwrap();
                        let mut ring = ring.lock().unwrap();
                        release_due(
                            &mut jitter,
                            &mut ring,
                            clock.now_ns(),
                            sample_rate,
                            channels,
                            to_local,
                            |samples| apply_speaker_settings(samples, &current),
                        );
                    }
                    tokio::time::sleep(SCHEDULER_TICK).await;
                }
            }));
        }

        Self {
            sync,
            jitter,
            connected,
            ended_reason,
            trim_ns,
            settings,
            packets_received,
            queue,
            now_playing,
            stats,
            last_upload_error,
            outgoing: outgoing_for_caller,
            player,
            tasks,
        }
    }

    /// Clone the outgoing message sender so callers can stream messages without
    /// holding a lock around the pipeline across `.await`.
    pub fn outgoing_sender(&self) -> mpsc::Sender<Message> {
        self.outgoing.clone()
    }

    /// Send a control, queue, or upload message to the host.
    pub async fn send_message(&self, msg: Message) -> bool {
        self.outgoing.send(msg).await.is_ok()
    }

    /// Latest collaborative queue state received from the host.
    pub fn queue_snapshot(&self) -> QueueSnapshot {
        self.queue.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Latest currently-playing track metadata received from the host.
    pub fn now_playing(&self) -> Option<proto::NowPlayingInfo> {
        self.now_playing.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Real-time 32-band FFT + peak/RMS levels computed from the incoming decoded stream.
    pub fn stats(&self) -> HostAudioStats {
        HostAudioStats {
            packets_sent: self.packets_received.load(Ordering::Relaxed),
            peak_left: load_f32(&self.stats.peak_left),
            peak_right: load_f32(&self.stats.peak_right),
            rms: load_f32(&self.stats.rms),
            spectrum: *self.stats.spectrum.lock().unwrap_or_else(|e| e.into_inner()),
        }
    }

    /// Take the most recent track-upload error returned by the host, if any.
    pub fn take_upload_error(&self) -> Option<TrackUploadError> {
        self.last_upload_error.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// False once the host has gone away
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// Shift this device's playback: positive plays later, negative earlier.
    /// Compensates for speakers that add their own delay (e.g. Bluetooth).
    /// Returns the value actually applied, limited to ±`MAX_TRIM_MS`.
    pub fn set_trim_ms(&self, trim_ms: i64) -> i64 {
        let applied = trim_ms.clamp(-MAX_TRIM_MS, MAX_TRIM_MS);
        self.trim_ns.store(applied * 1_000_000, Ordering::Relaxed);
        applied
    }

    /// The player this pipeline plays through
    pub fn player(&self) -> &PlayerHandle {
        &self.player
    }

    pub fn snapshot(&self) -> ClientSnapshot {
        let (diagnostics, ready) = {
            let sync = self.sync.lock().unwrap();
            (sync.diagnostics(), sync.is_ready())
        };
        let buffer = self.jitter.lock().unwrap().stats();
        let connected = self.is_connected();

        ClientSnapshot {
            connected,
            ended_reason: self.ended_reason.lock().unwrap().clone(),
            sync_state: diagnostics.state,
            ready: ready && connected,
            offset_ms: diagnostics.offset_ms,
            rtt_ms: diagnostics.rtt_ms,
            drift_ms_per_sec: diagnostics.drift_ms_per_sec,
            buffer_ms: buffer.level_ms,
            packets_received: self.packets_received.load(Ordering::Relaxed),
            late_drops: buffer.late_drops,
            trim_ms: self.trim_ns.load(Ordering::Relaxed) / 1_000_000,
            settings: *self.settings.lock().unwrap(),
            output_latency_ms: self.player.output_latency_ms(),
        }
    }
}

impl Drop for ClientPipeline {
    fn drop(&mut self) {
        // Aborting the tasks drops both halves of the connection, which closes it.
        for task in &self.tasks {
            task.abort();
        }
    }
}

#[cfg(test)]
mod spectrum_tests {
    use super::*;

    fn peak_band_for(freq_hz: f32) -> usize {
        let mut ring = vec![0.0f32; FFT_SIZE];
        for (i, s) in ring.iter_mut().enumerate() {
            *s = 0.8 * (std::f32::consts::TAU * freq_hz * i as f32 / 48_000.0).sin();
        }
        let bands = compute_spectrum_32(&ring, 0, 48_000);
        bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap()
    }

    #[test]
    fn fft_places_bass_and_treble_in_distinct_logarithmic_bands() {
        let bass = peak_band_for(150.0);
        let mid = peak_band_for(1_000.0);
        let treble = peak_band_for(6_500.0);
        assert!(bass < 12, "150 Hz landed in band {bass}");
        assert!(mid > bass && mid < treble, "expected bass < mid < treble, got {bass}, {mid}, {treble}");
        assert!(treble > 22, "6.5 kHz landed in band {treble}");
    }
}
