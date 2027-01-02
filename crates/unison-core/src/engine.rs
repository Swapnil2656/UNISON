//! Cross-platform Unison session engine (LAN + WSS Relay listener & file host).
//!
//! Zero platform-specific UI or audio-driver dependencies: native OS shells
//! (`AVAudioEngine` on iOS, `AAudio`/`Oboe` on Android) pull scheduled stereo
//! `f32` PCM frames via `pull_audio` and poll JSON snapshots via `snapshot_json`.

use std::collections::{HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use syncspeaker_discovery::{self as discovery, JoinTarget};
use syncspeaker_network::{ClientMessage, StreamClient, StreamServer};
use rusty_opus::{Application, OpusDecoder, OpusEncoder};
use syncspeaker_protocol::{
    self as proto, AudioPacket, Codec, Message, NowPlayingInfo, OpusPacket, QueueAddMusicMessage,
    QueueCommand, QueueItem, QueueRemoveMessage, QueueSnapshot, RemoteControlCommand,
    SpeakerReport, SpeakerSettings, SyncRequest, CHUNK_DURATION_NS, DEFAULT_CHANNELS,
    DEFAULT_SAMPLE_RATE, FRAMES_PER_CHUNK, PLAYOUT_DELAY_MS, SAMPLES_PER_CHUNK,
};
use syncspeaker_relay::{self as relay, ClientBridge};
use syncspeaker_sync::{ClockSync, SyncState};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::dsp::{apply_speaker_settings, AudioMeter, AudioRing, EqSettings, JitterBuffer, StereoEq};

const SCHEDULER_TICK: Duration = Duration::from_millis(2);
const REPORT_INTERVAL: Duration = Duration::from_secs(1);
const MAX_TRIM_MS: i64 = 250;
const HOST_OPUS_BITRATE_BPS: i32 = 128_000;
const MAX_RECONNECT_ATTEMPTS: u32 = 8;

/// Event raised on an iOS/Android host when a remote listener controls playback
/// or mutates the collaborative room queue.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HostControlEvent {
    pub action: String, // "play_pause" | "next" | "prev" | "seek" | "queue_add" | "queue_remove" | "queue_jump" | "queue_clear"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredRoom {
    pub code: String,
    pub host_name: String,
    pub address: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CoreSnapshot {
    pub mode: String, // "idle" | "starting" | "client" | "host"
    pub connected: bool,
    pub ready: bool,
    pub encrypted: bool,
    pub transport: String, // "lan" | "relay" | ""
    pub code: String,
    pub host_name: String,
    pub error: Option<String>,
    pub sync_state: String,
    pub offset_ms: f64,
    pub rtt_ms: f64,
    pub drift_ms_per_s: f64,
    pub buffer_ms: f64,
    pub output_latency_ms: f32,
    pub packets_received: u64,
    pub packets_dropped: u64,
    pub local_volume: f32,
    pub local_muted: bool,
    pub trim_ms: i64,
    pub peak_left: f32,
    pub peak_right: f32,
    pub rms: f32,
    pub spectrum: Vec<f32>,
    pub now_playing: Option<NowPlayingInfo>,
    pub queue: QueueSnapshot,
    pub host_clients: usize,
    pub host_playing: bool,
    pub host_port: u16,
    pub host_position_ms: u64,
    pub host_duration_ms: u64,
}

#[derive(Clone)]
struct SharedState {
    mode: String,
    connected: bool,
    ready: bool,
    encrypted: bool,
    transport: String,
    code: String,
    host_name: String,
    error: Option<String>,
    sync_state: String,
    offset_ms: f64,
    rtt_ms: f64,
    drift_ms_per_s: f64,
    buffer_ms: f64,
    now_playing: Option<NowPlayingInfo>,
    queue: QueueSnapshot,
    host_clients: usize,
    host_playing: bool,
    host_port: u16,
    host_position_ms: u64,
    host_duration_ms: u64,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            mode: "idle".into(),
            connected: false,
            ready: false,
            encrypted: false,
            transport: String::new(),
            code: String::new(),
            host_name: String::new(),
            error: None,
            sync_state: "unsynchronized".into(),
            offset_ms: 0.0,
            rtt_ms: 0.0,
            drift_ms_per_s: 0.0,
            buffer_ms: 0.0,
            now_playing: None,
            queue: QueueSnapshot::default(),
            host_clients: 0,
            host_playing: false,
            host_port: 0,
            host_position_ms: 0,
            host_duration_ms: 0,
        }
    }
}

struct ActiveSession {
    tasks: Vec<JoinHandle<()>>,
    outgoing: Option<mpsc::Sender<Message>>,
    host_server: Option<Arc<StreamServer>>,
    host_playing: Arc<AtomicBool>,
    live_audio_tx: Option<mpsc::Sender<Vec<f32>>>,
    _relay_bridge: Option<ClientBridge>,
}

impl ActiveSession {
    fn stop(mut self) {
        if let Some(s) = &self.host_server {
            s.stop();
        }
        for t in self.tasks.drain(..) {
            t.abort();
        }
    }
}

pub struct UnisonCore {
    rt: Runtime,
    state: Arc<Mutex<SharedState>>,
    ring: Arc<AudioRing>,
    meter: Arc<Mutex<AudioMeter>>,
    eq: Arc<Mutex<StereoEq>>,
    speaker_settings: Arc<Mutex<SpeakerSettings>>,
    local_volume: Arc<AtomicU32>,
    local_muted: Arc<AtomicBool>,
    trim_ms: Arc<AtomicI64>,
    output_latency_ms: Arc<AtomicU32>,
    packets_received: Arc<AtomicU64>,
    packets_dropped: Arc<AtomicU64>,
    host_events: Arc<Mutex<VecDeque<HostControlEvent>>>,
    session: Mutex<Option<ActiveSession>>,
}

impl UnisonCore {
    pub fn new() -> Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()
            .context("failed to initialize UnisonCore async runtime")?;
        Ok(Self {
            rt,
            state: Arc::new(Mutex::new(SharedState::default())),
            ring: Arc::new(AudioRing::new()),
            meter: Arc::new(Mutex::new(AudioMeter::new())),
            eq: Arc::new(Mutex::new(StereoEq::new(DEFAULT_SAMPLE_RATE))),
            speaker_settings: Arc::new(Mutex::new(SpeakerSettings::default())),
            local_volume: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            local_muted: Arc::new(AtomicBool::new(false)),
            trim_ms: Arc::new(AtomicI64::new(0)),
            output_latency_ms: Arc::new(AtomicU32::new(20.0_f32.to_bits())),
            packets_received: Arc::new(AtomicU64::new(0)),
            packets_dropped: Arc::new(AtomicU64::new(0)),
            host_events: Arc::new(Mutex::new(VecDeque::new())),
            session: Mutex::new(None),
        })
    }

    pub fn pop_host_event(&self) -> Option<HostControlEvent> {
        self.host_events.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }

    pub fn pull_audio(&self, out: &mut [f32]) -> usize {
        self.ring.pull_interleaved(out)
    }

    pub fn set_volume(&self, volume: f32) {
        self.local_volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.local_muted.store(muted, Ordering::Relaxed);
    }

    pub fn set_trim_ms(&self, ms: i64) {
        self.trim_ms
            .store(ms.clamp(-MAX_TRIM_MS, MAX_TRIM_MS), Ordering::Relaxed);
    }

    pub fn set_output_latency_ms(&self, ms: f32) {
        let clamped = if ms.is_finite() { ms.clamp(0.0, 500.0) } else { 20.0 };
        self.output_latency_ms.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn set_eq(&self, settings: EqSettings) {
        self.eq
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .apply(settings, DEFAULT_SAMPLE_RATE);
    }

    pub fn disconnect(&self) {
        if let Some(prev) = self.session.lock().unwrap_or_else(|e| e.into_inner()).take() {
            prev.stop();
        }
        self.ring.clear();
        self.packets_received.store(0, Ordering::Relaxed);
        self.packets_dropped.store(0, Ordering::Relaxed);
        self.host_events.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.speaker_settings.lock().unwrap_or_else(|e| e.into_inner()) = SpeakerSettings::default();
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = SharedState::default();
        self.meter.lock().unwrap_or_else(|e| e.into_inner()).decay_silent();
    }

    pub fn snapshot(&self) -> CoreSnapshot {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let m = self.meter.lock().unwrap_or_else(|e| e.into_inner());
        CoreSnapshot {
            mode: st.mode,
            connected: st.connected,
            ready: st.ready,
            encrypted: st.encrypted,
            transport: st.transport,
            code: st.code,
            host_name: st.host_name,
            error: st.error,
            sync_state: st.sync_state,
            offset_ms: st.offset_ms,
            rtt_ms: st.rtt_ms,
            drift_ms_per_s: st.drift_ms_per_s,
            buffer_ms: st.buffer_ms,
            output_latency_ms: f32::from_bits(self.output_latency_ms.load(Ordering::Relaxed)),
            packets_received: self.packets_received.load(Ordering::Relaxed),
            packets_dropped: self.packets_dropped.load(Ordering::Relaxed),
            local_volume: f32::from_bits(self.local_volume.load(Ordering::Relaxed)),
            local_muted: self.local_muted.load(Ordering::Relaxed),
            trim_ms: self.trim_ms.load(Ordering::Relaxed),
            peak_left: m.peak_left,
            peak_right: m.peak_right,
            rms: m.rms,
            spectrum: m.spectrum.to_vec(),
            now_playing: st.now_playing,
            queue: st.queue,
            host_clients: st.host_clients,
            host_playing: st.host_playing,
            host_port: st.host_port,
            host_position_ms: st.host_position_ms,
            host_duration_ms: st.host_duration_ms,
        }
    }

    pub fn discover_lan(&self, timeout_ms: u64) -> Vec<DiscoveredRoom> {
        let dur = Duration::from_millis(timeout_ms.clamp(400, 8000));
        let Ok(found) = discovery::browse_sessions(dur, |_| {}) else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        found
            .into_iter()
            .filter(|h| seen.insert(h.code.clone()))
            .map(|h| DiscoveredRoom {
                code: h.code,
                host_name: h.name,
                address: h.addresses.first().map(|a| a.to_string()).unwrap_or_default(),
                port: h.port,
            })
            .collect()
    }

    /// Connect with direct outgoing control sender wiring (preferred entry point).
    pub fn connect_lan_managed(&self, join_input: String, device_name: String) {
        self.connect_managed(None, join_input, device_name);
    }

    pub fn connect_relay_managed(&self, relay_url: String, code: String, device_name: String) {
        self.connect_managed(Some(relay_url), code, device_name);
    }

    fn connect_managed(&self, relay_url: Option<String>, target: String, device_name: String) {
        self.disconnect();
        let is_relay = relay_url.is_some();
        let clean_code = discovery::normalize_code(&target).unwrap_or_else(|| target.trim().to_string());
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.mode = "starting".into();
            st.transport = if is_relay { "relay".into() } else { "lan".into() };
            st.code = clean_code.clone();
            st.error = None;
        }
        let state = self.state.clone();
        let ring = self.ring.clone();
        let meter = self.meter.clone();
        let eq = self.eq.clone();
        let spk = self.speaker_settings.clone();
        let vol = self.local_volume.clone();
        let mute = self.local_muted.clone();
        let trim = self.trim_ms.clone();
        let out_lat = self.output_latency_ms.clone();
        let rx_count = self.packets_received.clone();
        let drop_count = self.packets_dropped.clone();
        let (proxy_tx, mut proxy_rx) = mpsc::channel::<Message>(64);
        let active_tx: Arc<Mutex<Option<mpsc::Sender<Message>>>> = Arc::new(Mutex::new(None));
        let fwd_slot = active_tx.clone();
        let fwd_task = self.rt.spawn(async move {
            while let Some(msg) = proxy_rx.recv().await {
                let sender = fwd_slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(tx) = sender {
                    let _ = tx.send(msg).await;
                }
            }
        });

        let task = self.rt.spawn(async move {
            let mut attempt: u32 = 0;
            let mut ever_connected = false;
            loop {
                let res = connect_once(
                    relay_url.as_deref(),
                    &target,
                    &clean_code,
                    &device_name,
                )
                .await;

                let (conn, _bridge, final_code, transport_label) = match res {
                    Ok(v) => {
                        attempt = 0;
                        ever_connected = true;
                        v
                    }
                    Err(err_msg) => {
                        if !ever_connected {
                            set_error(&state, err_msg);
                            break;
                        }
                        if attempt >= MAX_RECONNECT_ATTEMPTS {
                            set_error(&state, format!("Lost connection to host. {err_msg}"));
                            break;
                        }
                        let backoff_s = (1u64 << attempt.min(4)).min(15);
                        attempt += 1;
                        {
                            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                            st.mode = "starting".into();
                            st.connected = false;
                            st.ready = false;
                            st.sync_state = format!("reconnecting ({attempt}/{MAX_RECONNECT_ATTEMPTS})");
                        }
                        tokio::time::sleep(Duration::from_secs(backoff_s)).await;
                        continue;
                    }
                };

                *active_tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(conn.outgoing.clone());
                let removed = run_client_loop(
                    conn,
                    final_code,
                    transport_label,
                    state.clone(),
                    ring.clone(),
                    meter.clone(),
                    eq.clone(),
                    spk.clone(),
                    vol.clone(),
                    mute.clone(),
                    trim.clone(),
                    out_lat.clone(),
                    rx_count.clone(),
                    drop_count.clone(),
                )
                .await;
                *active_tx.lock().unwrap_or_else(|e| e.into_inner()) = None;
                drop(_bridge);

                if removed {
                    break;
                }
                if attempt >= MAX_RECONNECT_ATTEMPTS {
                    set_error(&state, "Lost connection to host.".into());
                    break;
                }
                let backoff_s = (1u64 << attempt.min(4)).min(15);
                attempt += 1;
                {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.mode = "starting".into();
                    st.connected = false;
                    st.ready = false;
                    st.sync_state = format!("reconnecting ({attempt}/{MAX_RECONNECT_ATTEMPTS})");
                }
                tokio::time::sleep(Duration::from_secs(backoff_s)).await;
            }
            let _ = is_relay;
        });

        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveSession {
            tasks: vec![task, fwd_task],
            outgoing: Some(proxy_tx),
            host_server: None,
            host_playing: Arc::new(AtomicBool::new(false)),
            live_audio_tx: None,
            _relay_bridge: None,
        });
    }

    /// Start a live-audio host session fed externally by iOS ReplayKit
    /// (`RPSampleBufferType.audioApp`) or Android `AudioPlaybackCapture`.
    pub fn start_live_host(
        &self,
        device_name: String,
        code: Option<String>,
        relay_url: Option<String>,
        default_title: String,
        default_source: String,
    ) -> Result<String> {
        self.disconnect();
        let room_code = code
            .and_then(|c| discovery::normalize_code(&c))
            .unwrap_or_else(discovery::generate_code);
        let port = discovery::code_as_port(&room_code);
        let use_opus = relay_url.is_some();
        let server = Arc::new(
            StreamServer::new(port, room_code.clone())
                .with_host_name(device_name.clone())
                .with_encryption(true)
                .with_codec(if use_opus { Codec::Opus } else { Codec::PcmF32 }),
        );
        let playing = Arc::new(AtomicBool::new(false));
        let (audio_tx, mut audio_rx) = mpsc::channel::<Vec<f32>>(128);

        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.mode = "host".into();
            st.connected = true;
            st.ready = true;
            st.encrypted = true;
            st.transport = if use_opus { "relay".into() } else { "lan".into() };
            st.code = room_code.clone();
            st.host_name = device_name.clone();
            st.host_playing = false;
            st.host_port = port.unwrap_or(syncspeaker_network::DEFAULT_PORT);
            st.now_playing = Some(NowPlayingInfo {
                title: default_title.clone(),
                artist: Some(device_name),
                source: default_source.clone(),
                playing: false,
                position_ms: 0,
                duration_ms: 0,
                artwork_url: None,
            });
        }

        let srv = server.clone();
        let st_ref = self.state.clone();
        let meter = self.meter.clone();
        let eq = self.eq.clone();
        let flag = playing.clone();
        let rcode = room_code.clone();
        let events_ref = self.host_events.clone();

        let main_task = self.rt.spawn(async move {
            let addr = match srv.start().await {
                Ok(a) => a,
                Err(e) => {
                    set_error(&st_ref, format!("Could not start live host server: {e:#}"));
                    return;
                }
            };
            st_ref.lock().unwrap_or_else(|e| e.into_inner()).host_port = addr.port();
            let _relay_task = relay_url.map(|url| {
                let c = rcode.clone();
                tokio::spawn(async move {
                    let _ = relay::run_host_bridge_with_retry(&url, &c, addr.port(), || {}).await;
                })
            });

            let mut msg_rx = srv.subscribe_client_messages();
            let flag_ctrl = flag.clone();
            let srv_ctrl = srv.clone();
            let st_ctrl = st_ref.clone();
            let ev_ctrl = events_ref.clone();
            let _ctrl_task = tokio::spawn(async move {
                while let Some(ClientMessage { device_id, device_name, message }) = msg_rx.recv().await {
                    match message {
                        Message::RemoteControl(RemoteControlCommand::PlayPause) => {
                            let next = !flag_ctrl.load(Ordering::Relaxed);
                            flag_ctrl.store(next, Ordering::Relaxed);
                            {
                                let mut st = st_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                                st.host_playing = next;
                                if let Some(np) = st.now_playing.as_mut() {
                                    np.playing = next;
                                }
                            }
                            if !next {
                                let _ = srv_ctrl.broadcast_message(&Message::Pause);
                            }
                            push_host_event(&ev_ctrl, HostControlEvent {
                                action: "play_pause".into(),
                                position_ms: None, id: None, title: None, artist: None, source: None, uri: None, duration_ms: None,
                            });
                        }
                        Message::RemoteControl(RemoteControlCommand::Next) => {
                            push_host_event(&ev_ctrl, HostControlEvent {
                                action: "next".into(),
                                position_ms: None, id: None, title: None, artist: None, source: None, uri: None, duration_ms: None,
                            });
                        }
                        Message::RemoteControl(RemoteControlCommand::Prev) => {
                            push_host_event(&ev_ctrl, HostControlEvent {
                                action: "prev".into(),
                                position_ms: None, id: None, title: None, artist: None, source: None, uri: None, duration_ms: None,
                            });
                        }
                        Message::RemoteControl(RemoteControlCommand::Seek { position_ms }) => {
                            push_host_event(&ev_ctrl, HostControlEvent {
                                action: "seek".into(),
                                position_ms: Some(position_ms), id: None, title: None, artist: None, source: None, uri: None, duration_ms: None,
                            });
                        }
                        Message::QueueAddMusic(m) => {
                            let item = QueueItem {
                                id: uuid::Uuid::new_v4().to_string(),
                                title: m.title.clone(),
                                file_name: m.uri.clone(),
                                duration_ms: m.duration_ms,
                                added_by: device_name,
                                added_by_id: device_id,
                                source: m.source.clone(),
                            };
                            let snap = {
                                let mut st = st_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                                st.queue.items.push(item.clone());
                                if st.queue.current_id.is_none() {
                                    st.queue.current_id = Some(item.id.clone());
                                }
                                st.queue.clone()
                            };
                            let _ = srv_ctrl.broadcast_message(&Message::QueueState(snap));
                            push_host_event(&ev_ctrl, HostControlEvent {
                                action: "queue_add".into(),
                                position_ms: None,
                                id: Some(item.id),
                                title: Some(m.title),
                                artist: m.artist,
                                source: Some(m.source),
                                uri: Some(m.uri),
                                duration_ms: Some(m.duration_ms),
                            });
                        }
                        Message::QueueRemove(r) => {
                            let (snap, removed_item) = {
                                let mut st = st_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                                let item = st.queue.items.iter().find(|i| i.id == r.id).cloned();
                                remove_queue_item(&mut st.queue, &r.id);
                                (st.queue.clone(), item)
                            };
                            let _ = srv_ctrl.broadcast_message(&Message::QueueState(snap));
                            push_host_event(&ev_ctrl, HostControlEvent {
                                action: "queue_remove".into(),
                                position_ms: None,
                                id: Some(r.id),
                                title: removed_item.as_ref().map(|i| i.title.clone()),
                                artist: None,
                                source: removed_item.as_ref().map(|i| i.source.clone()),
                                uri: removed_item.map(|i| i.file_name),
                                duration_ms: None,
                            });
                        }
                        Message::QueueAction(cmd) => {
                            let (snap, ev) = {
                                let mut st = st_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                                let ev = apply_queue_command(&mut st.queue, cmd);
                                (st.queue.clone(), ev)
                            };
                            let _ = srv_ctrl.broadcast_message(&Message::QueueState(snap));
                            if let Some(ev) = ev {
                                push_host_event(&ev_ctrl, ev);
                            }
                        }
                        _ => {}
                    }
                }
            });

            let mut opus_enc: Option<OpusEncoder> = if use_opus {
                OpusEncoder::new(DEFAULT_SAMPLE_RATE as i32, DEFAULT_CHANNELS as usize, Application::Audio)
                    .ok()
                    .map(|mut enc| {
                        enc.bitrate_bps = HOST_OPUS_BITRATE_BPS;
                        enc
                    })
            } else {
                None
            };
            let mut opus_buf = [0u8; 1500];

            let chunk_floats = SAMPLES_PER_CHUNK * 2;
            let max_pending = chunk_floats * 16;
            let delay_ns = PLAYOUT_DELAY_MS * 1_000_000;
            let mut pending: Vec<f32> = Vec::with_capacity(chunk_floats * 4);
            let mut seq = 1u32;
            let mut last_np = tokio::time::Instant::now() - Duration::from_secs(5);
            let mut last_status = tokio::time::Instant::now();

            loop {
                tokio::select! {
                    maybe_samples = audio_rx.recv() => {
                        let Some(mut incoming) = maybe_samples else { break };
                        if !flag.load(Ordering::Relaxed) {
                            pending.clear();
                            meter.lock().unwrap_or_else(|e| e.into_inner()).decay_silent();
                            continue;
                        }
                        pending.append(&mut incoming);
                        if pending.len() > max_pending {
                            let excess = pending.len() - max_pending;
                            pending.drain(..excess);
                        }
                        while pending.len() >= chunk_floats {
                            let mut chunk: Vec<f32> = pending.drain(..chunk_floats).collect();
                            eq.lock().unwrap_or_else(|e| e.into_inner()).process_interleaved(&mut chunk);
                            meter.lock().unwrap_or_else(|e| e.into_inner()).push_interleaved(&chunk, DEFAULT_SAMPLE_RATE);
                            let timestamp = proto::now_ns() + delay_ns;
                            if let Some(enc) = opus_enc.as_mut() {
                                if let Ok(len) = enc.encode(&chunk, FRAMES_PER_CHUNK, &mut opus_buf) {
                                    let _ = srv.broadcast_opus(&OpusPacket {
                                        stream_id: 1,
                                        sequence: seq,
                                        timestamp,
                                        data: opus_buf[..len].to_vec(),
                                    });
                                    seq = seq.wrapping_add(1);
                                    continue;
                                }
                            }
                            let pkt = AudioPacket {
                                stream_id: 1,
                                sequence: seq,
                                timestamp,
                                samples: chunk,
                            };
                            seq = seq.wrapping_add(1);
                            let _ = srv.broadcast_audio(&pkt);
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                }

                if last_status.elapsed() >= Duration::from_millis(250) {
                    last_status = tokio::time::Instant::now();
                    let clients = srv.clients().len();
                    let is_play = flag.load(Ordering::Relaxed);
                    let np_to_send = {
                        let mut st = st_ref.lock().unwrap_or_else(|e| e.into_inner());
                        st.host_clients = clients;
                        st.host_playing = is_play;
                        if let Some(np) = st.now_playing.as_mut() {
                            np.playing = is_play;
                        }
                        st.now_playing.clone()
                    };
                    if last_np.elapsed() >= Duration::from_secs(2) {
                        last_np = tokio::time::Instant::now();
                        if let Some(np) = np_to_send {
                            let _ = srv.broadcast_message(&Message::NowPlaying(np));
                        }
                    }
                }
            }
        });

        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveSession {
            tasks: vec![main_task],
            outgoing: None,
            host_server: Some(server),
            host_playing: playing,
            live_audio_tx: Some(audio_tx),
            _relay_bridge: None,
        });
        Ok(room_code)
    }

    pub fn push_host_audio(&self, samples: &[f32]) -> bool {
        if samples.is_empty() {
            return false;
        }
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = guard.as_ref().and_then(|s| s.live_audio_tx.as_ref()) {
            return tx.try_send(samples.to_vec()).is_ok();
        }
        false
    }

    pub fn set_host_now_playing(&self, info: NowPlayingInfo) {
        let is_empty = info.title.trim().is_empty();
        let playing = !is_empty && info.playing;
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.now_playing = if is_empty { None } else { Some(info.clone()) };
            if st.mode == "host" {
                st.host_playing = playing;
            }
        }
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(sess) = guard.as_ref() {
            if sess.host_server.is_some() {
                sess.host_playing.store(playing, Ordering::Relaxed);
            }
            if let Some(srv) = sess.host_server.as_ref() {
                if !is_empty {
                    let _ = srv.broadcast_message(&Message::NowPlaying(info));
                }
                if !playing {
                    let _ = srv.broadcast_message(&Message::Pause);
                }
            }
        }
    }

    /// Host a local audio file (MP3, FLAC, OGG, M4A, AAC, WAV) from iOS/Android
    /// so macOS, Windows, Linux, and other mobile devices can play in sync!
    pub fn start_file_host(
        &self,
        path: String,
        device_name: String,
        code: Option<String>,
        relay_url: Option<String>,
    ) -> Result<String> {
        self.disconnect();
        let room_code = code
            .and_then(|c| discovery::normalize_code(&c))
            .unwrap_or_else(discovery::generate_code);
        let title = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Shared Track")
            .to_string();
        let samples = decode_file_stereo_48k(Path::new(&path))?;
        let duration_ms = ((samples.len() as f64 / 2.0) / DEFAULT_SAMPLE_RATE as f64 * 1000.0) as u64;
        let port = discovery::code_as_port(&room_code);
        let server = Arc::new(
            StreamServer::new(port, room_code.clone())
                .with_host_name(device_name.clone())
                .with_encryption(true),
        );
        let playing = Arc::new(AtomicBool::new(true));

        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.mode = "host".into();
            st.connected = true;
            st.ready = true;
            st.encrypted = true;
            st.transport = if relay_url.is_some() { "relay".into() } else { "lan".into() };
            st.code = room_code.clone();
            st.host_name = device_name;
            st.host_playing = true;
            st.host_duration_ms = duration_ms;
            st.now_playing = Some(NowPlayingInfo {
                title: title.clone(),
                artist: None,
                source: "file".into(),
                playing: true,
                position_ms: 0,
                duration_ms,
                artwork_url: None,
            });
        }

        let srv = server.clone();
        let st_ref = self.state.clone();
        let ring = self.ring.clone();
        let meter = self.meter.clone();
        let eq = self.eq.clone();
        let spk = self.speaker_settings.clone();
        let vol = self.local_volume.clone();
        let mute = self.local_muted.clone();
        let flag = playing.clone();
        let rcode = room_code.clone();

        let main_task = self.rt.spawn(async move {
            let addr = match srv.start().await {
                Ok(a) => a,
                Err(e) => {
                    set_error(&st_ref, format!("Could not start host server: {e:#}"));
                    return;
                }
            };
            let _relay_task = relay_url.map(|url| {
                let c = rcode.clone();
                tokio::spawn(async move {
                    let _ = relay::run_host_bridge_with_retry(&url, &c, addr.port(), || {}).await;
                })
            });

            let mut msg_rx = srv.subscribe_client_messages();
            let flag_ctrl = flag.clone();
            let srv_ctrl = srv.clone();
            let _ctrl_task = tokio::spawn(async move {
                while let Some(ClientMessage { message, .. }) = msg_rx.recv().await {
                    if let Message::RemoteControl(RemoteControlCommand::PlayPause) = message {
                        let next = !flag_ctrl.load(Ordering::Relaxed);
                        flag_ctrl.store(next, Ordering::Relaxed);
                        if !next {
                            let _ = srv_ctrl.broadcast_message(&Message::Pause);
                        }
                    }
                }
            });

            let chunk_floats = SAMPLES_PER_CHUNK * 2;
            let delay_ns = PLAYOUT_DELAY_MS * 1_000_000;
            let mut cursor = 0usize;
            let mut seq = 1u32;
            let mut ticker = tokio::time::interval(Duration::from_nanos(CHUNK_DURATION_NS));
            let mut last_np = tokio::time::Instant::now() - Duration::from_secs(5);
            loop {
                ticker.tick().await;
                let is_play = flag.load(Ordering::Relaxed);
                let clients = srv.clients().len();
                let pos_ms = ((cursor as f64 / 2.0) / DEFAULT_SAMPLE_RATE as f64 * 1000.0) as u64;
                {
                    let mut st = st_ref.lock().unwrap_or_else(|e| e.into_inner());
                    st.host_clients = clients;
                    st.host_playing = is_play;
                    st.host_position_ms = pos_ms;
                    if let Some(np) = st.now_playing.as_mut() {
                        np.playing = is_play;
                        np.position_ms = pos_ms;
                    }
                }
                if last_np.elapsed() >= Duration::from_secs(1) {
                    last_np = tokio::time::Instant::now();
                    let _ = srv.broadcast_message(&Message::NowPlaying(NowPlayingInfo {
                        title: title.clone(),
                        artist: None,
                        source: "file".into(),
                        playing: is_play,
                        position_ms: pos_ms,
                        duration_ms,
                        artwork_url: None,
                    }));
                }
                if !is_play || samples.is_empty() {
                    meter.lock().unwrap_or_else(|e| e.into_inner()).decay_silent();
                    continue;
                }
                let mut chunk = vec![0.0_f32; chunk_floats];
                for slot in &mut chunk {
                    *slot = samples[cursor % samples.len()];
                    cursor = (cursor + 1) % samples.len();
                }
                let pkt = AudioPacket {
                    stream_id: 1,
                    sequence: seq,
                    timestamp: proto::now_ns() + delay_ns,
                    samples: chunk.clone(),
                };
                seq = seq.wrapping_add(1);
                let _ = srv.broadcast_audio(&pkt);

                eq.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .process_interleaved(&mut chunk);
                let s = *spk.lock().unwrap_or_else(|e| e.into_inner());
                let v = f32::from_bits(vol.load(Ordering::Relaxed));
                let m = mute.load(Ordering::Relaxed);
                apply_speaker_settings(&mut chunk, &s, v, m);
                meter
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push_interleaved(&chunk, DEFAULT_SAMPLE_RATE);
                ring.push_interleaved(&chunk);
            }
        });

        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveSession {
            tasks: vec![main_task],
            outgoing: None,
            host_server: Some(server),
            host_playing: playing,
            live_audio_tx: None,
            _relay_bridge: None,
        });
        Ok(room_code)
    }

    pub fn send_remote_control(&self, cmd: RemoteControlCommand) -> bool {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sess) = guard.as_ref() else {
            return false;
        };
        if sess.host_server.is_some() {
            if matches!(cmd, RemoteControlCommand::PlayPause) {
                let next = !sess.host_playing.load(Ordering::Relaxed);
                sess.host_playing.store(next, Ordering::Relaxed);
                {
                    let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    st.host_playing = next;
                    if let Some(np) = st.now_playing.as_mut() {
                        np.playing = next;
                    }
                }
                if !next {
                    if let Some(srv) = &sess.host_server {
                        let _ = srv.broadcast_message(&Message::Pause);
                    }
                }
                return true;
            }
            return false;
        }
        if let Some(tx) = &sess.outgoing {
            return tx.try_send(Message::RemoteControl(cmd)).is_ok();
        }
        false
    }

    pub fn send_queue_add_music(&self, msg: QueueAddMusicMessage) -> bool {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(srv) = guard.as_ref().and_then(|s| s.host_server.as_ref()) {
            let (host_name, snap) = {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let item = QueueItem {
                    id: uuid::Uuid::new_v4().to_string(),
                    title: msg.title,
                    file_name: msg.uri,
                    duration_ms: msg.duration_ms,
                    added_by: st.host_name.clone(),
                    added_by_id: uuid::Uuid::nil(),
                    source: msg.source,
                };
                st.queue.items.push(item.clone());
                if st.queue.current_id.is_none() {
                    st.queue.current_id = Some(item.id);
                }
                (st.host_name.clone(), st.queue.clone())
            };
            let _ = host_name;
            let _ = srv.broadcast_message(&Message::QueueState(snap));
            return true;
        }
        drop(guard);
        self.send_msg(Message::QueueAddMusic(msg))
    }

    pub fn send_queue_remove(&self, id: String) -> bool {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(srv) = guard.as_ref().and_then(|s| s.host_server.as_ref()) {
            let snap = {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                remove_queue_item(&mut st.queue, &id);
                st.queue.clone()
            };
            let _ = srv.broadcast_message(&Message::QueueState(snap));
            return true;
        }
        drop(guard);
        self.send_msg(Message::QueueRemove(QueueRemoveMessage { id }))
    }

    pub fn send_queue_command(&self, cmd: QueueCommand) -> bool {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(srv) = guard.as_ref().and_then(|s| s.host_server.as_ref()) {
            let snap = {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let _ = apply_queue_command(&mut st.queue, cmd);
                st.queue.clone()
            };
            let _ = srv.broadcast_message(&Message::QueueState(snap));
            return true;
        }
        drop(guard);
        self.send_msg(Message::QueueAction(cmd))
    }

    fn send_msg(&self, msg: Message) -> bool {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = guard.as_ref().and_then(|s| s.outgoing.as_ref()) {
            return tx.try_send(msg).is_ok();
        }
        false
    }
}

fn set_error(state: &Arc<Mutex<SharedState>>, msg: String) {
    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
    st.mode = "idle".into();
    st.connected = false;
    st.ready = false;
    st.error = Some(msg);
}

fn push_host_event(events: &Arc<Mutex<VecDeque<HostControlEvent>>>, ev: HostControlEvent) {
    let mut q = events.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= 64 {
        q.pop_front();
    }
    q.push_back(ev);
}

fn remove_queue_item(queue: &mut QueueSnapshot, id: &str) {
    if let Some(pos) = queue.items.iter().position(|i| i.id == id) {
        queue.items.remove(pos);
        if queue.current_id.as_deref() == Some(id) {
            queue.current_id = queue
                .items
                .get(pos)
                .or_else(|| queue.items.first())
                .map(|i| i.id.clone());
        }
    }
}

fn apply_queue_command(queue: &mut QueueSnapshot, cmd: QueueCommand) -> Option<HostControlEvent> {
    match cmd {
        QueueCommand::Clear => {
            queue.items.clear();
            queue.current_id = None;
            Some(HostControlEvent {
                action: "queue_clear".into(),
                position_ms: None, id: None, title: None, artist: None, source: None, uri: None, duration_ms: None,
            })
        }
        QueueCommand::Jump { id } => {
            if queue.items.iter().any(|i| i.id == id) {
                queue.current_id = Some(id.clone());
                Some(HostControlEvent {
                    action: "queue_jump".into(),
                    position_ms: None, id: Some(id), title: None, artist: None, source: None, uri: None, duration_ms: None,
                })
            } else {
                None
            }
        }
        QueueCommand::Next => {
            if queue.items.is_empty() {
                return None;
            }
            let next_idx = match queue.current_id.as_deref().and_then(|c| queue.items.iter().position(|i| i.id == c)) {
                Some(i) => (i + 1) % queue.items.len(),
                None => 0,
            };
            let id = queue.items[next_idx].id.clone();
            queue.current_id = Some(id.clone());
            Some(HostControlEvent {
                action: "queue_jump".into(),
                position_ms: None, id: Some(id), title: None, artist: None, source: None, uri: None, duration_ms: None,
            })
        }
        QueueCommand::Prev => {
            if queue.items.is_empty() {
                return None;
            }
            let prev_idx = match queue.current_id.as_deref().and_then(|c| queue.items.iter().position(|i| i.id == c)) {
                Some(i) => (i + queue.items.len() - 1) % queue.items.len(),
                None => 0,
            };
            let id = queue.items[prev_idx].id.clone();
            queue.current_id = Some(id.clone());
            Some(HostControlEvent {
                action: "queue_jump".into(),
                position_ms: None, id: Some(id), title: None, artist: None, source: None, uri: None, duration_ms: None,
            })
        }
    }
}

async fn connect_once(
    relay_url: Option<&str>,
    target: &str,
    clean_code: &str,
    device_name: &str,
) -> std::result::Result<(syncspeaker_network::Connection, Option<ClientBridge>, String, &'static str), String> {
    if let Some(url) = relay_url {
        let b = relay::open_client_bridge_with_retry(url, clean_code)
            .await
            .map_err(|e| format!("Relay connection failed: {e:#}"))?;
        let client = StreamClient::new(device_name.to_string());
        let c = client
            .connect("127.0.0.1", b.local_port, clean_code)
            .await
            .map_err(|e| format!("Host handshake failed: {e}"))?;
        return Ok((c, Some(b), clean_code.to_string(), "relay"));
    }

    let parsed = discovery::parse_join_input(target)?;
    let code = parsed.code().to_string();
    let client = Arc::new(StreamClient::new(device_name.to_string()));
    let conn = match parsed {
        JoinTarget::Direct { host, port, code } => {
            let p = port.unwrap_or(syncspeaker_network::DEFAULT_PORT);
            match client.connect(&host, p, &code).await {
                Ok(c) => Some(c),
                Err(_) if port.is_none() => {
                    if let Some(alt) = discovery::code_as_port(&code) {
                        if alt != p {
                            client.connect(&host, alt, &code).await.ok()
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                Err(_) => None,
            }
        }
        JoinTarget::Code(code) => {
            let mdns = tokio::task::spawn_blocking({
                let c = code.clone();
                move || discovery::find_host(&c, Duration::from_millis(1800))
            })
            .await
            .ok()
            .and_then(|r| r.ok())
            .flatten();
            let mut found = None;
            if let Some(h) = mdns {
                for addr in h.addresses {
                    if let Ok(c) = client.connect(&addr.to_string(), h.port, &code).await {
                        found = Some(c);
                        break;
                    }
                }
            }
            if found.is_none() {
                let port = syncspeaker_network::DEFAULT_PORT;
                let targets: Vec<SocketAddr> = discovery::lan_scan_targets()
                    .into_iter()
                    .map(|ip| SocketAddr::from((ip, port)))
                    .collect();
                found = client.connect_first(targets, &code).await.map(|(_, c)| c);
            }
            found
        }
    };
    let Some(c) = conn else {
        return Err(format!("No Unison session with code {code} found on LAN."));
    };
    Ok((c, None, code, "lan"))
}

#[allow(clippy::too_many_arguments)]
async fn run_client_loop(
    mut conn: syncspeaker_network::Connection,
    code: String,
    transport: &str,
    state: Arc<Mutex<SharedState>>,
    ring: Arc<AudioRing>,
    meter: Arc<Mutex<AudioMeter>>,
    eq: Arc<Mutex<StereoEq>>,
    spk: Arc<Mutex<SpeakerSettings>>,
    vol: Arc<AtomicU32>,
    mute: Arc<AtomicBool>,
    trim_ms: Arc<AtomicI64>,
    out_lat: Arc<AtomicU32>,
    rx_count: Arc<AtomicU64>,
    drop_count: Arc<AtomicU64>,
) -> bool {
    let host_name = conn
        .stream
        .host_name
        .clone()
        .unwrap_or_else(|| "Unison Host".into());
    {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        st.mode = "client".into();
        st.connected = true;
        st.encrypted = conn.encrypted;
        st.transport = transport.into();
        st.code = code;
        st.host_name = host_name;
    }

    let sync = Arc::new(Mutex::new(ClockSync::new()));
    let jitter = Arc::new(Mutex::new(JitterBuffer::new(256)));
    let out = conn.outgoing.clone();

    // Clock sync ping loop
    let sync_out = out.clone();
    let sync_state = sync.clone();
    let ping_task = tokio::spawn(async move {
        loop {
            let _ = sync_out
                .send(Message::SyncRequest(SyncRequest {
                    client_send_time: proto::now_ns(),
                }))
                .await;
            let wait = sync_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .suggested_interval();
            tokio::time::sleep(wait).await;
        }
    });

    // Playout scheduler task (2 ms tick)
    let sched_sync = sync.clone();
    let sched_jit = jitter.clone();
    let sched_ring = ring.clone();
    let sched_meter = meter.clone();
    let sched_eq = eq.clone();
    let sched_spk = spk.clone();
    let sched_vol = vol.clone();
    let sched_mute = mute.clone();
    let sched_trim = trim_ms.clone();
    let sched_lat = out_lat.clone();
    let sched_drops = drop_count.clone();
    let sched_state = state.clone();
    let sched_out = out.clone();
    let sched_rx = rx_count.clone();

    let sched_task = tokio::spawn(async move {
        let mut last_report = tokio::time::Instant::now();
        loop {
            let (diag, ready, offset_ns) = {
                let s = sched_sync.lock().unwrap_or_else(|e| e.into_inner());
                let d = s.diagnostics();
                let r = d.state == SyncState::Synchronized || d.state == SyncState::Drifting;
                (d, r, s.offset_ns())
            };
            let trim_ns = sched_trim.load(Ordering::Relaxed) * 1_000_000;
            let due_packets = if ready {
                let now_local = proto::now_ns() as i128;
                let host_now = (now_local + offset_ns as i128 - trim_ns as i128).max(0) as u64;
                let mut j = sched_jit.lock().unwrap_or_else(|e| e.into_inner());
                let due = j.pop_due(host_now);
                sched_drops.store(j.late_drops, Ordering::Relaxed);
                due
            } else {
                Vec::new()
            };

            if due_packets.is_empty() {
                if sched_ring.buffered_ms() < 5.0 {
                    sched_meter.lock().unwrap_or_else(|e| e.into_inner()).decay_silent();
                }
            } else {
                let settings = *sched_spk.lock().unwrap_or_else(|e| e.into_inner());
                let v = f32::from_bits(sched_vol.load(Ordering::Relaxed));
                let m = sched_mute.load(Ordering::Relaxed);
                for mut pkt in due_packets {
                    sched_eq
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .process_interleaved(&mut pkt.samples);
                    apply_speaker_settings(&mut pkt.samples, &settings, v, m);
                    sched_meter
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push_interleaved(&pkt.samples, DEFAULT_SAMPLE_RATE);
                    sched_ring.push_interleaved(&pkt.samples);
                }
            }

            let buf_ms = sched_jit.lock().unwrap_or_else(|e| e.into_inner()).buffer_ms();
            {
                let mut st = sched_state.lock().unwrap_or_else(|e| e.into_inner());
                st.ready = ready;
                st.sync_state = format!("{:?}", diag.state).to_lowercase();
                st.offset_ms = diag.offset_ms;
                st.rtt_ms = diag.rtt_ms;
                st.drift_ms_per_s = diag.drift_ms_per_sec;
                st.buffer_ms = buf_ms;
            }

            if last_report.elapsed() >= REPORT_INTERVAL {
                last_report = tokio::time::Instant::now();
                let lat = f32::from_bits(sched_lat.load(Ordering::Relaxed));
                let _ = sched_out
                    .send(Message::SpeakerReport(SpeakerReport {
                        synced: ready,
                        clock_offset_ms: diag.offset_ms as f32,
                        rtt_ms: diag.rtt_ms as f32,
                        drift_ms_per_s: diag.drift_ms_per_sec as f32,
                        buffer_ms: buf_ms as f32,
                        output_latency_ms: lat,
                        packets_received: sched_rx.load(Ordering::Relaxed),
                        packets_dropped: sched_drops.load(Ordering::Relaxed),
                    }))
                    .await;
            }
            tokio::time::sleep(SCHEDULER_TICK).await;
        }
    });

    let mut opus_dec: Option<OpusDecoder> = None;
    let mut removed = false;
    while let Some(rec) = conn.incoming.recv().await {
        match rec.message {
            Message::SyncResponse(r) => {
                sync.lock().unwrap_or_else(|e| e.into_inner()).add_measurement(
                    r.client_send_time,
                    r.host_recv_time,
                    r.host_send_time,
                    rec.received_at_ns,
                );
            }
            Message::AudioData(pkt) => {
                rx_count.fetch_add(1, Ordering::Relaxed);
                jitter.lock().unwrap_or_else(|e| e.into_inner()).push(pkt);
            }
            Message::AudioOpus(opus) => {
                if opus_dec.is_none() {
                    opus_dec = OpusDecoder::new(DEFAULT_SAMPLE_RATE as i32, DEFAULT_CHANNELS as usize)
                        .map_err(|e| warn!("Could not initialize Opus decoder: {e}"))
                        .ok();
                }
                if let Some(dec) = opus_dec.as_mut() {
                    let ch = DEFAULT_CHANNELS as usize;
                    let mut samples = vec![0.0_f32; FRAMES_PER_CHUNK * ch];
                    match dec.decode(&opus.data, FRAMES_PER_CHUNK, &mut samples) {
                        Ok(frames) => {
                            samples.truncate(frames * ch);
                            rx_count.fetch_add(1, Ordering::Relaxed);
                            jitter.lock().unwrap_or_else(|e| e.into_inner()).push(AudioPacket {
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
            Message::NowPlaying(np) => {
                state.lock().unwrap_or_else(|e| e.into_inner()).now_playing = Some(np);
            }
            Message::QueueState(q) => {
                state.lock().unwrap_or_else(|e| e.into_inner()).queue = q;
            }
            Message::SpeakerSettings(s) => {
                *spk.lock().unwrap_or_else(|e| e.into_inner()) = s;
            }
            Message::Volume(v) => {
                spk.lock().unwrap_or_else(|e| e.into_inner()).volume = v.volume;
            }
            Message::Pause | Message::Stop | Message::Seek(_) => {
                jitter.lock().unwrap_or_else(|e| e.into_inner()).clear();
                ring.clear();
            }
            Message::Error(e) if e.code == proto::error_codes::REMOVED => {
                removed = true;
                state.lock().unwrap_or_else(|e| e.into_inner()).error = Some(e.message);
                break;
            }
            Message::Disconnect => {
                removed = true;
                break;
            }
            _ => {}
        }
    }

    ping_task.abort();
    sched_task.abort();
    warn!("UnisonCore client loop ended (removed={removed})");
    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
    st.connected = false;
    st.ready = false;
    if removed {
        st.mode = "idle".into();
    }
    removed
}

/// Pure-Rust decoder (Symphonia) for local-file hosting on iOS / Android.
fn decode_file_stereo_48k(path: &Path) -> Result<Vec<f32>> {
    let file = std::fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .context("unsupported audio format")?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .context("no playable audio track found")?;
    let track_id = track.id;
    let src_rate = track.codec_params.sample_rate.unwrap_or(DEFAULT_SAMPLE_RATE);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("could not create audio decoder")?;

    let mut raw: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(_)) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        push_audio_buf_stereo(&decoded, &mut raw);
    }
    if raw.is_empty() {
        bail!("audio file decoded to silence");
    }
    if src_rate == DEFAULT_SAMPLE_RATE {
        return Ok(raw);
    }
    // Linear resample to canonical 48 kHz stereo bus
    let in_frames = raw.len() / 2;
    let ratio = src_rate as f64 / DEFAULT_SAMPLE_RATE as f64;
    let out_frames = (in_frames as f64 / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let next = (idx + 1).min(in_frames - 1);
        out.push(raw[idx * 2] * (1.0 - frac) + raw[next * 2] * frac);
        out.push(raw[idx * 2 + 1] * (1.0 - frac) + raw[next * 2 + 1] * frac);
    }
    Ok(out)
}

fn push_audio_buf_stereo(buf: &AudioBufferRef<'_>, out: &mut Vec<f32>) {
    let spec_ch = buf.spec().channels.count();
    let frames = buf.frames();
    macro_rules! copy_buf {
        ($b:expr, $conv:expr) => {{
            let ch0 = $b.chan(0);
            let ch1 = if spec_ch > 1 { $b.chan(1) } else { ch0 };
            for i in 0..frames {
                out.push($conv(ch0[i]));
                out.push($conv(ch1[i]));
            }
        }};
    }
    match buf {
        AudioBufferRef::F32(b) => copy_buf!(b, |s: f32| s),
        AudioBufferRef::F64(b) => copy_buf!(b, |s: f64| s as f32),
        AudioBufferRef::S16(b) => copy_buf!(b, |s: i16| s as f32 / 32768.0),
        AudioBufferRef::S24(b) => copy_buf!(b, |s: symphonia::core::sample::i24| s.inner() as f32 / 8_388_608.0),
        AudioBufferRef::S32(b) => copy_buf!(b, |s: i32| s as f32 / 2_147_483_648.0),
        AudioBufferRef::U8(b) => copy_buf!(b, |s: u8| (s as f32 - 128.0) / 128.0),
        _ => info!("Skipping unsupported sample format chunk"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_opus::{Application, OpusEncoder};

    #[test]
    fn opus_roundtrip_and_malformed_packet_safety() {
        let mut enc = OpusEncoder::new(DEFAULT_SAMPLE_RATE as i32, DEFAULT_CHANNELS as usize, Application::Audio).unwrap();
        let mut dec = OpusDecoder::new(DEFAULT_SAMPLE_RATE as i32, DEFAULT_CHANNELS as usize).unwrap();
        let mut pcm = Vec::with_capacity(FRAMES_PER_CHUNK * 2);
        for i in 0..FRAMES_PER_CHUNK {
            let s = (2.0 * std::f32::consts::PI * 440.0 * i as f32 / DEFAULT_SAMPLE_RATE as f32).sin() * 0.5;
            pcm.push(s);
            pcm.push(s);
        }
        let mut pkt = [0u8; 1500];
        let len = enc.encode(&pcm, FRAMES_PER_CHUNK, &mut pkt).unwrap();
        let mut out = vec![0.0_f32; FRAMES_PER_CHUNK * 2];
        let frames = dec.decode(&pkt[..len], FRAMES_PER_CHUNK, &mut out).unwrap();
        assert_eq!(frames, FRAMES_PER_CHUNK);
        let peak = out.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
        assert!(peak > 0.05, "expected audible Opus decode peak, got {peak}");
        // Malformed frame must return Err, never panic
        assert!(dec.decode(&[0xFF, 0x03], FRAMES_PER_CHUNK, &mut out).is_err());
    }

    #[test]
    fn live_host_client_play_pause_eq_and_restart_monkey_test() {
        let host = UnisonCore::new().unwrap();
        let client = UnisonCore::new().unwrap();

        for iter in 0..2 {
            let code = host
                .start_live_host("Monkey-iPhone".into(), None, None, "Test Track".into(), "youtube_music".into())
                .unwrap();
            std::thread::sleep(Duration::from_millis(80));
            let hs = host.snapshot();
            assert_eq!(hs.mode, "host");
            assert!(!hs.host_playing, "host must start paused on iter {iter}");
            assert!(hs.host_port > 0);
            assert!(hs.encrypted);

            // Apply BASS EQ preset & verify host accepts volume/trim/mute fuzz safely
            host.set_eq(EqSettings { low_db: 6.0, mid_db: -0.5, high_db: 1.5, limiter_enabled: true });
            host.set_volume(5.0);
            host.set_trim_ms(-999);
            assert_eq!(host.snapshot().local_volume, 1.0);
            assert_eq!(host.snapshot().trim_ms, -MAX_TRIM_MS);

            // Connect listener directly over loopback TCP
            client.connect_lan_managed(format!("{code}@127.0.0.1:{}", hs.host_port), "Monkey-Mac".into());
            let mut joined = false;
            for _ in 0..40 {
                if client.snapshot().mode == "client" && client.snapshot().connected {
                    joined = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(joined, "client failed to join live host on iter {iter}");

            // Push audio while PAUSED -> must NOT broadcast or trigger host meter
            let mut sine = Vec::with_capacity(SAMPLES_PER_CHUNK * 2);
            for i in 0..SAMPLES_PER_CHUNK {
                let s = (2.0 * std::f32::consts::PI * 220.0 * i as f32 / DEFAULT_SAMPLE_RATE as f32).sin() * 0.6;
                sine.push(s);
                sine.push(s);
            }
            for _ in 0..4 {
                let _ = host.push_host_audio(&sine);
            }
            std::thread::sleep(Duration::from_millis(80));
            assert_eq!(client.snapshot().packets_received, 0, "paused host must not leak audio");

            // Play via set_host_now_playing (exact path used by in-app YouTube!)
            host.set_host_now_playing(NowPlayingInfo {
                title: "Monkey Song".into(),
                artist: Some("Tester".into()),
                source: "youtube_music".into(),
                playing: true,
                position_ms: 0,
                duration_ms: 180_000,
                artwork_url: None,
            });
            assert!(host.snapshot().host_playing);
            for _ in 0..10 {
                let _ = host.push_host_audio(&sine);
                std::thread::sleep(Duration::from_millis(12));
            }
            std::thread::sleep(Duration::from_millis(150));
            let hs2 = host.snapshot();
            let cs2 = client.snapshot();
            assert!(hs2.rms > 0.05, "host meter must be live, got {}", hs2.rms);
            assert!(cs2.packets_received >= 5, "client should receive audio chunks, got {}", cs2.packets_received);
            assert_eq!(cs2.now_playing.as_ref().map(|n| n.title.as_str()), Some("Monkey Song"));

            // Remote PlayPause from listener must pause the host
            assert!(client.send_remote_control(RemoteControlCommand::PlayPause));
            std::thread::sleep(Duration::from_millis(120));
            assert!(!host.snapshot().host_playing, "remote PlayPause must pause host");
            assert_eq!(host.pop_host_event().map(|e| e.action), Some("play_pause".into()));

            // Remote Next/Prev/Seek & collaborative Queue add/next/prev/remove/clear
            assert!(client.send_remote_control(RemoteControlCommand::Next));
            assert!(client.send_remote_control(RemoteControlCommand::Prev));
            assert!(client.send_remote_control(RemoteControlCommand::Seek { position_ms: 42_000 }));
            assert!(client.send_queue_add_music(QueueAddMusicMessage {
                title: "Guest Track".into(),
                artist: Some("Guest".into()),
                source: "youtube_music".into(),
                uri: "https://music.youtube.com/watch?v=7wtfhZwyrcc".into(),
                duration_ms: 204_000,
            }));
            std::thread::sleep(Duration::from_millis(120));
            assert_eq!(host.snapshot().queue.items.len(), 1);
            assert_eq!(client.snapshot().queue.items.len(), 1);
            let qid = host.snapshot().queue.items[0].id.clone();
            assert!(client.send_queue_remove(qid));
            std::thread::sleep(Duration::from_millis(100));
            assert!(host.snapshot().queue.items.is_empty());

            client.disconnect();
            host.disconnect();
            assert_eq!(host.snapshot().mode, "idle");
            assert_eq!(client.snapshot().mode, "idle");
        }
    }

    #[test]
    fn host_opus_encoding_roundtrip() {
        let mut enc = OpusEncoder::new(DEFAULT_SAMPLE_RATE as i32, DEFAULT_CHANNELS as usize, Application::Audio).unwrap();
        enc.bitrate_bps = HOST_OPUS_BITRATE_BPS;
        let mut dec = OpusDecoder::new(DEFAULT_SAMPLE_RATE as i32, DEFAULT_CHANNELS as usize).unwrap();
        let mut pcm = Vec::with_capacity(FRAMES_PER_CHUNK * 2);
        for i in 0..FRAMES_PER_CHUNK {
            let s = (2.0 * std::f32::consts::PI * 330.0 * i as f32 / DEFAULT_SAMPLE_RATE as f32).sin() * 0.4;
            pcm.push(s);
            pcm.push(s);
        }
        let mut buf = [0u8; 1500];
        let n = enc.encode(&pcm, FRAMES_PER_CHUNK, &mut buf).unwrap();
        assert!(n < 1000, "Opus packet should be well under raw PCM (7680 B), got {n} B");
        let mut out = vec![0.0_f32; FRAMES_PER_CHUNK * 2];
        let frames = dec.decode(&buf[..n], FRAMES_PER_CHUNK, &mut out).unwrap();
        assert_eq!(frames, FRAMES_PER_CHUNK);
    }
}
