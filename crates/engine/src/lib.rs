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

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use syncspeaker_audio::{release_due, JitterBuffer, SharedSampleBuffer};
use syncspeaker_network::{Connection, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket, Message};
use syncspeaker_sync::{ClockSync, SyncState};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::JoinHandle;
use tracing::{info, warn};

/// How often the schedulers look for packets that have come due
const SCHEDULER_TICK: Duration = Duration::from_millis(2);

/// Largest manual sync adjustment a listener can dial in, either way
pub const MAX_TRIM_MS: i64 = 250;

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

/// Host side: sends captured packets to the clients and plays them locally,
/// both on the same timeline.
pub struct HostPipeline {
    tasks: Vec<JoinHandle<()>>,
}

impl HostPipeline {
    /// `packets` are timestamped on the host clock (the system clock).
    /// `monitor` is the ring buffer of the host's own player, or `None` if
    /// the host should stay silent.
    pub fn start(
        server: Arc<StreamServer>,
        mut packets: UnboundedReceiver<AudioPacket>,
        monitor: Option<SharedSampleBuffer>,
    ) -> Self {
        enable_precise_timers();
        let jitter = Arc::new(Mutex::new(JitterBuffer::new(0, 5000, 20)));
        let mut tasks = Vec::new();

        let fan_out_jitter = jitter.clone();
        let has_monitor = monitor.is_some();
        tasks.push(tokio::spawn(async move {
            while let Some(packet) = packets.recv().await {
                if let Err(e) = server.broadcast_audio(&packet) {
                    warn!("Could not send audio packet: {}", e);
                }
                if has_monitor {
                    fan_out_jitter.lock().unwrap().push(packet);
                }
            }
            info!("Audio source ended");
        }));

        if let Some(ring) = monitor {
            let (sample_rate, channels) = stream_format();
            tasks.push(tokio::spawn(async move {
                loop {
                    {
                        let mut jitter = jitter.lock().unwrap();
                        let mut ring = ring.lock().unwrap();
                        // The host's clock is the timeline: no conversion needed.
                        release_due(&mut jitter, &mut ring, proto::now_ns(), sample_rate, channels, |ts| ts);
                    }
                    tokio::time::sleep(SCHEDULER_TICK).await;
                }
            }));
        }

        Self { tasks }
    }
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
    pub sync_state: SyncState,
    /// True once audio is being scheduled (enough clock measurements taken)
    pub ready: bool,
    /// Host clock minus this device's clock, in milliseconds
    pub offset_ms: f64,
    pub rtt_ms: f64,
    pub drift_ms_per_sec: f64,
    /// Audio waiting in the jitter buffer, in milliseconds
    pub buffer_ms: f64,
    /// Packets discarded because they arrived too late to play in time
    pub late_drops: u64,
    /// Manual adjustment: positive plays later, negative earlier
    pub trim_ms: i64,
}

/// Client side: receives packets, keeps a clock offset to the host, and
/// plays each packet when its host timestamp comes due locally.
pub struct ClientPipeline {
    sync: Arc<Mutex<ClockSync>>,
    jitter: Arc<Mutex<JitterBuffer>>,
    connected: Arc<AtomicBool>,
    trim_ns: Arc<AtomicI64>,
    tasks: Vec<JoinHandle<()>>,
}

impl ClientPipeline {
    pub fn start(conn: Connection, ring: SharedSampleBuffer, clock: LocalClock) -> Self {
        enable_precise_timers();
        let Connection {
            mut incoming,
            outgoing,
            ..
        } = conn;

        let sync = Arc::new(Mutex::new(ClockSync::new()));
        let jitter = Arc::new(Mutex::new(JitterBuffer::new(50, 1000, 20)));
        let connected = Arc::new(AtomicBool::new(true));
        let trim_ns = Arc::new(AtomicI64::new(0));
        let mut tasks = Vec::new();

        // Receive audio and clock-sync answers.
        {
            let sync = sync.clone();
            let jitter = jitter.clone();
            let connected = connected.clone();
            tasks.push(tokio::spawn(async move {
                while let Some(received) = incoming.recv().await {
                    match received.message {
                        Message::AudioData(packet) => jitter.lock().unwrap().push(packet),
                        Message::SyncResponse(resp) => sync.lock().unwrap().add_measurement(
                            resp.client_send_time,
                            resp.host_recv_time,
                            resp.host_send_time,
                            clock.from_system(received.received_at_ns),
                        ),
                        Message::Disconnect | Message::Stop => break,
                        _ => {}
                    }
                }
                info!("Connection to host ended");
                connected.store(false, Ordering::Relaxed);
                sync.lock().unwrap().mark_lost();
                jitter.lock().unwrap().clear();
            }));
        }

        // Keep measuring the clock offset: quickly at first, then about once a second.
        {
            let sync = sync.clone();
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

        // Play each packet when its time comes.
        {
            let sync = sync.clone();
            let jitter = jitter.clone();
            let trim_ns = trim_ns.clone();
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
                        let shift = trim_ns.load(Ordering::Relaxed) as i128 - offset_ns as i128;
                        let to_local = |host_ts: u64| (host_ts as i128 + shift).max(0) as u64;

                        let mut jitter = jitter.lock().unwrap();
                        let mut ring = ring.lock().unwrap();
                        release_due(&mut jitter, &mut ring, clock.now_ns(), sample_rate, channels, to_local);
                    }
                    tokio::time::sleep(SCHEDULER_TICK).await;
                }
            }));
        }

        Self {
            sync,
            jitter,
            connected,
            trim_ns,
            tasks,
        }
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

    pub fn snapshot(&self) -> ClientSnapshot {
        let (diagnostics, ready) = {
            let sync = self.sync.lock().unwrap();
            (sync.diagnostics(), sync.is_ready())
        };
        let buffer = self.jitter.lock().unwrap().stats();
        let connected = self.is_connected();

        ClientSnapshot {
            connected,
            sync_state: diagnostics.state,
            ready: ready && connected,
            offset_ms: diagnostics.offset_ms,
            rtt_ms: diagnostics.rtt_ms,
            drift_ms_per_sec: diagnostics.drift_ms_per_sec,
            buffer_ms: buffer.level_ms,
            late_drops: buffer.late_drops,
            trim_ms: self.trim_ns.load(Ordering::Relaxed) / 1_000_000,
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
