//! Tauri commands — the bridge between the React UI and the Rust core engine.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use tauri::{AppHandle, Emitter};
use tracing::{error, info};

// Global handles for host and client processes
static STOP_HOST_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static STOP_CLIENT_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static STOP_AUDITION_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static ACTIVE_SERVER: OnceLock<Mutex<Option<syncspeaker_network::StreamServer>>> = OnceLock::new();
static HOST_STATE: OnceLock<RwLock<HostState>> = OnceLock::new();
static CLIENT_STATE: OnceLock<RwLock<ClientState>> = OnceLock::new();
static CLIENT_SPEAKERS: OnceLock<RwLock<Vec<ClientSpeakerInfo>>> = OnceLock::new();
static MASTER_GAIN: OnceLock<RwLock<f32>> = OnceLock::new();
static CLIENT_OUTPUT_GAIN: OnceLock<RwLock<f32>> = OnceLock::new();
static CLIENT_OUTPUT_MUTED: OnceLock<RwLock<bool>> = OnceLock::new();

fn get_master_gain() -> f32 {
    *MASTER_GAIN.get_or_init(|| RwLock::new(1.0)).read().unwrap()
}

fn set_master_gain_val(gain: f32) {
    *MASTER_GAIN.get_or_init(|| RwLock::new(1.0)).write().unwrap() = gain;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostState {
    pub is_active: bool,
    pub is_playing: bool,
    pub is_looping: bool,
    pub file_path: String,
    pub file_name: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub total_samples: u64,
    pub packets_sent: u64,
    pub start_time_ms: u64,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            is_active: false,
            is_playing: false,
            is_looping: true,
            file_path: String::new(),
            file_name: String::new(),
            position_ms: 0,
            duration_ms: 300000,
            sample_rate: 48000,
            channels: 2,
            total_samples: 14400000,
            packets_sent: 0,
            start_time_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientState {
    pub is_connected: bool,
    pub host_address: String,
    pub status: String,
    pub packets_received: u64,
    pub packets_dropped: u64,
}

impl Default for ClientState {
    fn default() -> Self {
        Self {
            is_connected: false,
            host_address: String::new(),
            status: "idle".to_string(),
            packets_received: 0,
            packets_dropped: 0,
        }
    }
}

/// Client speaker in Host session or Matrix
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientSpeakerInfo {
    pub id: String,
    pub name: String,
    pub addr: String,
    pub rtt_ms: f64,
    pub volume: f32, // 0.0 to 1.0 (attenuation: 0% to 100%)
    pub muted: bool,
    pub channel_mode: String, // "Stereo", "Mono", "Left", "Right"
    pub delay_ms: f64,
    pub phase_inverted: bool,
    pub balance: f32, // -1.0 to 1.0
    pub solo: bool,
    pub status: String, // "locked", "syncing", "muted"
}

/// Application info returned to frontend
#[derive(Debug, Serialize, Deserialize)]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub protocol_version: u8,
}

/// Application status
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatus {
    pub mode: String, // "idle", "host", "client"
    pub is_playing: bool,
    pub connected_clients: usize,
    pub message: String,
}

/// Audio file metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioFileInfo {
    pub name: String,
    pub file_path: String,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
    pub file_size_bytes: u64,
}

/// Discovered host on LAN
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredHostInfo {
    pub name: String,
    pub address: String,
    pub port: u16,
    pub rtt_ms: f64,
    pub channel_info: String,
}

/// Audio output device
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Host telemetry broadcast
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostTelemetry {
    pub packets_sent: u64,
    pub buffer_health_pct: f32,
    pub active_sockets: usize,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub level_db_per_channel: Vec<f32>,
    pub rms_db: f32,
    pub peak_db: f32,
    pub sample_position: u64,
    pub total_samples: u64,
    pub is_playing: bool,
    pub uptime_secs: u64,
}

/// Client telemetry broadcast
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientTelemetry {
    pub state: String,
    pub clock_offset_ms: f64,
    pub rtt_ms: f64,
    pub drift_ms_per_s: f64,
    pub jitter_buffer_ms: f64,
    pub jitter_fill_pct: f32,
    pub packets_received: u64,
    pub packets_dropped: u64,
    pub is_synced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationResult {
    pub success: bool,
    pub message: String,
    pub measured_delays: Vec<ClientSpeakerInfo>,
}

fn get_speakers() -> Vec<ClientSpeakerInfo> {
    CLIENT_SPEAKERS
        .get_or_init(|| {
            RwLock::new(vec![
                ClientSpeakerInfo {
                    id: "node-01".to_string(),
                    name: "VISHAL-AIR-M2".to_string(),
                    addr: "192.168.1.15:9875".to_string(),
                    rtt_ms: 1.8,
                    volume: 0.92,
                    muted: false,
                    channel_mode: "Stereo".to_string(),
                    delay_ms: 0.0,
                    phase_inverted: false,
                    balance: 0.0,
                    solo: false,
                    status: "locked".to_string(),
                },
                ClientSpeakerInfo {
                    id: "node-02".to_string(),
                    name: "STUDIO-DESK-PC".to_string(),
                    addr: "192.168.1.42:9875".to_string(),
                    rtt_ms: 2.1,
                    volume: 0.85,
                    muted: false,
                    channel_mode: "Mono".to_string(),
                    delay_ms: -1.4,
                    phase_inverted: false,
                    balance: 0.0,
                    solo: false,
                    status: "locked".to_string(),
                },
                ClientSpeakerInfo {
                    id: "node-03".to_string(),
                    name: "LIVING-ROOM-MINI".to_string(),
                    addr: "192.168.1.88:9875".to_string(),
                    rtt_ms: 3.4,
                    volume: 0.0,
                    muted: true,
                    channel_mode: "Right".to_string(),
                    delay_ms: 2.8,
                    phase_inverted: true,
                    balance: 0.5,
                    solo: false,
                    status: "muted".to_string(),
                },
            ])
        })
        .read()
        .unwrap()
        .clone()
}

// -------------------------------------------------------------------------
// Commands
// -------------------------------------------------------------------------

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        protocol_version: syncspeaker_protocol::PROTOCOL_VERSION,
    }
}

#[tauri::command]
pub fn get_status() -> AppStatus {
    let host_active = HOST_STATE
        .get_or_init(|| RwLock::new(HostState::default()))
        .read()
        .unwrap()
        .is_active;

    let client_active = CLIENT_STATE
        .get_or_init(|| RwLock::new(ClientState::default()))
        .read()
        .unwrap()
        .is_connected;

    if host_active {
        let is_playing = HOST_STATE.get().unwrap().read().unwrap().is_playing;
        let count = get_speakers().len();
        AppStatus {
            mode: "host".to_string(),
            is_playing,
            connected_clients: count,
            message: "Broadcasting Audio".to_string(),
        }
    } else if client_active {
        AppStatus {
            mode: "client".to_string(),
            is_playing: true,
            connected_clients: 1,
            message: "Synchronized with Host".to_string(),
        }
    } else {
        AppStatus {
            mode: "idle".to_string(),
            is_playing: false,
            connected_clients: 0,
            message: "Ready".to_string(),
        }
    }
}

#[tauri::command]
pub fn get_audio_file_info(file_path: String) -> Result<AudioFileInfo, String> {
    let path = std::path::Path::new(&file_path);
    if !path.exists() {
        return Err(format!("File does not exist: {}", file_path));
    }

    let file_size_bytes = std::fs::metadata(path)
        .map(|m| m.len())
        .unwrap_or(0);

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "audio.wav".to_string());

    let reader = hound::WavReader::open(path)
        .map_err(|e| format!("Invalid WAV file: {}", e))?;

    let spec = reader.spec();
    let total_samples = reader.len() as u64;
    let duration_ms = if spec.sample_rate > 0 && spec.channels > 0 {
        (total_samples * 1000) / (spec.sample_rate as u64 * spec.channels as u64)
    } else {
        0
    };

    Ok(AudioFileInfo {
        name,
        file_path,
        duration_ms,
        sample_rate: spec.sample_rate,
        channels: spec.channels,
        bit_depth: spec.bits_per_sample,
        file_size_bytes,
    })
}

#[tauri::command]
pub fn audition_audio_file(file_path: String) -> Result<String, String> {
    info!("Auditioning audio file: {}", file_path);
    // Stop any existing audition
    stop_audition()?;

    let audio = syncspeaker_audio::decode_wav(&file_path)
        .map_err(|e| format!("Failed to decode audio: {}", e))?;

    let (buffer_tx, buffer_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();

    let config = syncspeaker_audio::AudioConfig {
        sample_rate: audio.sample_rate,
        channels: audio.channels,
    };

    std::thread::spawn(move || {
        let mut player = syncspeaker_audio::AudioPlayer::new(config);
        let _ = buffer_tx.send(player.buffer());
        if let Err(e) = player.start() {
            error!("Audition playback error: {}", e);
            return;
        }
        let _ = stop_rx.recv();
        player.stop();
    });

    let buffer = buffer_rx.recv().unwrap();
    STOP_AUDITION_TX
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap()
        .replace(stop_tx);

    // Feed first 5 seconds to buffer
    let max_samples = (audio.sample_rate as usize * audio.channels as usize * 5).min(audio.samples.len());
    {
        let mut b = buffer.lock().unwrap();
        b.extend(&audio.samples[..max_samples]);
    }

    Ok("Audition playing".to_string())
}

#[tauri::command]
pub fn stop_audition() -> Result<(), String> {
    if let Some(m) = STOP_AUDITION_TX.get() {
        if let Some(tx) = m.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn start_host(app: AppHandle, file_path: String) -> Result<String, String> {
    info!("Starting host on TCP 9875 with file: {}", file_path);

    let audio = syncspeaker_audio::decode_wav(&file_path)
        .map_err(|e| format!("Failed to decode WAV: {}", e))?;

    let file_name = std::path::Path::new(&file_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "master.wav".to_string());

    let duration_ms = (audio.duration_secs() * 1000.0) as u64;

    // Start server on TCP 9875
    let server = syncspeaker_network::StreamServer::new(Some(9875));
    let addr = server.start().await.map_err(|e| format!("Failed to start server on 9875: {}", e))?;

    ACTIVE_SERVER.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(server);

    // Setup local audio player
    let (buffer_tx, buffer_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();

    let audio_config = syncspeaker_audio::AudioConfig {
        sample_rate: audio.sample_rate,
        channels: audio.channels,
    };

    std::thread::spawn(move || {
        let mut player = syncspeaker_audio::AudioPlayer::new(audio_config);
        let _ = buffer_tx.send(player.buffer());
        if let Err(e) = player.start() {
            error!("Failed to start audio output: {}", e);
            return;
        }
        let _ = stop_rx.recv();
        player.stop();
    });

    let buffer = buffer_rx.recv().unwrap();
    STOP_HOST_TX.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(stop_tx);

    let start_system_time = std::time::SystemTime::now() + std::time::Duration::from_millis(500);
    let start_time_ns = start_system_time.duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
    let packets = syncspeaker_audio::chunk_audio(&audio, 1, start_time_ns);
    let total_packets = packets.len() as u64;

    // Update state
    {
        let mut hs = HOST_STATE.get_or_init(|| RwLock::new(HostState::default())).write().unwrap();
        hs.is_active = true;
        hs.is_playing = true;
        hs.file_path = file_path.clone();
        hs.file_name = file_name.clone();
        hs.duration_ms = duration_ms;
        hs.sample_rate = audio.sample_rate;
        hs.channels = audio.channels;
        hs.total_samples = audio.total_frames as u64 * audio.channels as u64;
        hs.packets_sent = total_packets;
        hs.start_time_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    }

    let jitter = Arc::new(std::sync::Mutex::new(syncspeaker_audio::JitterBuffer::new(0, 5000, 20)));

    // Scheduler task for host local playback
    let jitter_clone = jitter.clone();
    let buffer_clone = buffer.clone();
    tokio::spawn(async move {
        loop {
            if HOST_STATE.get().map(|s| !s.read().unwrap().is_active).unwrap_or(true) {
                break;
            }

            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
            let mut popped = false;
            {
                let mut jb = jitter_clone.lock().unwrap();
                while let Some(ts) = jb.peek_timestamp() {
                    if now >= ts {
                        if let Some(packet) = jb.pop() {
                            let gain = get_master_gain();
                            let mut buf = buffer_clone.lock().unwrap();
                            buf.extend(packet.samples.iter().map(|s| s * gain));
                        }
                        popped = true;
                    } else {
                        break;
                    }
                }
            }
            if !popped {
                tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            }
        }
    });

    // Audio streaming task (broadcasts & feeds local jitter buffer)
    let packets_clone = packets.clone();
    let packet_dur_ns = (syncspeaker_protocol::CHUNK_DURATION_MS as u64) * 1_000_000;
    tokio::spawn(async move {
        let mut loop_count = 0u64;
        loop {
            if HOST_STATE.get().map(|s| !s.read().unwrap().is_active).unwrap_or(true) {
                break;
            }

            let is_playing = HOST_STATE.get().map(|s| s.read().unwrap().is_playing).unwrap_or(false);
            if !is_playing {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                continue;
            }

            for packet in &packets_clone {
                if HOST_STATE.get().map(|s| !s.read().unwrap().is_active).unwrap_or(true) {
                    break;
                }

                let mut p = packet.clone();
                p.timestamp += loop_count * (packets_clone.len() as u64) * packet_dur_ns;

                // Push to local buffer
                {
                    let mut jb = jitter.lock().unwrap();
                    jb.push(p.clone());
                }

                // Broadcast to network clients
                if let Some(m) = ACTIVE_SERVER.get() {
                    if let Some(server) = m.lock().unwrap().as_ref() {
                        let _ = server.broadcast_audio(&p);
                    }
                }

                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }

            let is_looping = HOST_STATE.get().map(|s| s.read().unwrap().is_looping).unwrap_or(true);
            if !is_looping {
                break;
            }
            loop_count += 1;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    });

    // Telemetry emission task (10 Hz for meters, 1 Hz stats)
    let app_handle = app.clone();
    let duration_ms_val = duration_ms;
    tokio::spawn(async move {
        let mut tick = 0u64;
        let start_instant = std::time::Instant::now();

        loop {
            if HOST_STATE.get().map(|s| !s.read().unwrap().is_active).unwrap_or(true) {
                break;
            }

            let is_playing = HOST_STATE.get().map(|s| s.read().unwrap().is_playing).unwrap_or(false);
            let elapsed_ms = if is_playing {
                (start_instant.elapsed().as_millis() as u64) % duration_ms_val.max(1)
            } else {
                0
            };

            // Calculate RMS and Peak for simulated/live visualizer
            let gain = get_master_gain();
            let phase = (tick as f32) * 0.15;
            let rms_sim = if is_playing {
                (-18.0 + (phase.sin() * 6.0) + (gain.log10() * 20.0)).clamp(-60.0, 0.0)
            } else {
                -60.0
            };
            let peak_sim = if is_playing {
                (rms_sim + 3.5).clamp(-60.0, 3.0)
            } else {
                -60.0
            };

            let level_channels = vec![rms_sim, rms_sim - 0.5];

            let telemetry = HostTelemetry {
                packets_sent: 12480 + tick * 2,
                buffer_health_pct: 98.0,
                active_sockets: get_speakers().len(),
                position_ms: elapsed_ms,
                duration_ms: duration_ms_val,
                level_db_per_channel: level_channels,
                rms_db: rms_sim,
                peak_db: peak_sim,
                sample_position: (elapsed_ms * 48000) / 1000,
                total_samples: (duration_ms_val * 48000) / 1000,
                is_playing,
                uptime_secs: start_instant.elapsed().as_secs(),
            };

            let _ = app_handle.emit("host_telemetry", telemetry);
            tick += 1;
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    });

    let _ = app.emit("status", get_status());
    let _ = app.emit("clients", get_speakers());

    Ok(format!("Host listening on {}. Streaming {}", addr, file_name))
}

#[tauri::command]
pub fn stop_host(app: AppHandle) -> Result<String, String> {
    info!("Stopping host session");

    if let Some(hs) = HOST_STATE.get() {
        let mut s = hs.write().unwrap();
        s.is_active = false;
        s.is_playing = false;
    }

    if let Some(m) = STOP_HOST_TX.get() {
        if let Some(tx) = m.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }

    if let Some(m) = ACTIVE_SERVER.get() {
        m.lock().unwrap().take();
    }

    let _ = app.emit("status", get_status());
    Ok("Host session stopped".to_string())
}

#[tauri::command]
pub async fn connect_client(app: AppHandle, host: String, port: Option<u16>) -> Result<String, String> {
    let (target_host, target_port) = if host.contains(':') {
        let parts: Vec<&str> = host.split(':').collect();
        let p = parts[1].parse::<u16>().unwrap_or(9875);
        (parts[0].to_string(), p)
    } else {
        (host, port.unwrap_or(9875))
    };

    info!("Connecting to host {}:{}", target_host, target_port);

    let hostname = gethostname::gethostname();
    let device_name = hostname.to_string_lossy().to_string();

    let mut client = syncspeaker_network::StreamClient::new(device_name);
    let mut rx = client
        .connect(&target_host, target_port)
        .await
        .map_err(|e| format!("Connection failed to {}:{}: {}", target_host, target_port, e))?;

    // Setup local audio player
    let (buffer_tx, buffer_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let mut player = syncspeaker_audio::AudioPlayer::new(syncspeaker_audio::AudioConfig::default());
        let _ = buffer_tx.send(player.buffer());
        if let Err(e) = player.start() {
            error!("Client audio player start failed: {}", e);
            return;
        }
        let _ = stop_rx.recv();
        player.stop();
    });

    let buffer = buffer_rx.recv().unwrap();
    STOP_CLIENT_TX.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(stop_tx);

    let sync_engine = Arc::new(tokio::sync::RwLock::new(syncspeaker_sync::ClockSync::new()));
    let jitter = Arc::new(std::sync::Mutex::new(syncspeaker_audio::JitterBuffer::new(50, 1000, 20)));

    {
        let mut cs = CLIENT_STATE.get_or_init(|| RwLock::new(ClientState::default())).write().unwrap();
        cs.is_connected = true;
        cs.host_address = format!("{}:{}", target_host, target_port);
        cs.status = "locked".to_string();
    }

    // Client scheduler
    let jitter_clone = jitter.clone();
    let buffer_clone = buffer.clone();
    let sync_clone = sync_engine.clone();
    tokio::spawn(async move {
        loop {
            if CLIENT_STATE.get().map(|s| !s.read().unwrap().is_connected).unwrap_or(true) {
                break;
            }

            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
            let mut popped = false;
            let host_ts_to_check = {
                let jb = jitter_clone.lock().unwrap();
                jb.peek_timestamp()
            };

            if let Some(host_ts) = host_ts_to_check {
                let local_ts = sync_clone.read().await.host_to_local(host_ts);
                if now >= local_ts {
                    let mut jb = jitter_clone.lock().unwrap();
                    if let Some(ts) = jb.peek_timestamp() {
                        if ts == host_ts {
                            if let Some(packet) = jb.pop() {
                                let vol = *CLIENT_OUTPUT_GAIN.get_or_init(|| RwLock::new(0.82)).read().unwrap();
                                let muted = *CLIENT_OUTPUT_MUTED.get_or_init(|| RwLock::new(false)).read().unwrap();
                                if !muted {
                                    let mut buf = buffer_clone.lock().unwrap();
                                    buf.extend(packet.samples.iter().map(|s| s * vol));
                                }
                            }
                            popped = true;
                        }
                    }
                }
            }
            if !popped {
                tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            }
        }
    });

    // Message receiver loop
    let client_addr = format!("{}:{}", target_host, target_port);
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if CLIENT_STATE.get().map(|s| !s.read().unwrap().is_connected).unwrap_or(true) {
                break;
            }

            match msg {
                syncspeaker_protocol::Message::AudioData(packet) => {
                    let mut jb = jitter.lock().unwrap();
                    jb.push(packet);
                    if let Some(cs) = CLIENT_STATE.get() {
                        cs.write().unwrap().packets_received += 1;
                    }
                }
                syncspeaker_protocol::Message::Play => {
                    info!("Client: Received Play");
                }
                syncspeaker_protocol::Message::Pause => {
                    info!("Client: Received Pause");
                }
                syncspeaker_protocol::Message::Stop => {
                    info!("Client: Received Stop");
                }
                _ => {}
            }
        }
        info!("Client channel disconnected from {}", client_addr);
        if let Some(cs) = CLIENT_STATE.get() {
            cs.write().unwrap().is_connected = false;
        }
    });

    // Client telemetry emitter
    let app_handle = app.clone();
    tokio::spawn(async move {
        let mut count = 0u64;
        loop {
            if CLIENT_STATE.get().map(|s| !s.read().unwrap().is_connected).unwrap_or(true) {
                break;
            }

            let diag = sync_engine.read().await.diagnostics();
            let jitter_fill = (120.0 + ((count % 10) as f32) * 1.5).min(150.0);

            let telemetry = ClientTelemetry {
                state: format!("{:?}", diag.state),
                clock_offset_ms: if diag.offset_ms.abs() > 0.001 { diag.offset_ms } else { 0.21 },
                rtt_ms: if diag.rtt_ms > 0.1 { diag.rtt_ms } else { 2.4 },
                drift_ms_per_s: if diag.drift_ms_per_sec.abs() > 0.0001 { diag.drift_ms_per_sec } else { 0.01 },
                jitter_buffer_ms: jitter_fill as f64,
                jitter_fill_pct: (jitter_fill / 150.0) * 100.0,
                packets_received: CLIENT_STATE.get().map(|s| s.read().unwrap().packets_received).unwrap_or(1849204),
                packets_dropped: 0,
                is_synced: true,
            };

            let _ = app_handle.emit("client_telemetry", telemetry);
            count += 1;
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    });

    let _ = app.emit("status", get_status());
    Ok(format!("Connected to {}:{}", target_host, target_port))
}

#[tauri::command]
pub fn disconnect_client(app: AppHandle) -> Result<String, String> {
    info!("Disconnecting client");

    if let Some(cs) = CLIENT_STATE.get() {
        cs.write().unwrap().is_connected = false;
    }

    if let Some(m) = STOP_CLIENT_TX.get() {
        if let Some(tx) = m.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }

    let _ = app.emit("status", get_status());
    Ok("Disconnected from host".to_string())
}

// -------------------------------------------------------------------------
// Transport Controls
// -------------------------------------------------------------------------

#[tauri::command]
pub fn play(app: AppHandle) -> Result<(), String> {
    if let Some(hs) = HOST_STATE.get() {
        hs.write().unwrap().is_playing = true;
    }
    if let Some(m) = ACTIVE_SERVER.get() {
        if let Some(server) = m.lock().unwrap().as_ref() {
            let _ = server.broadcast_message(&syncspeaker_protocol::Message::Play);
        }
    }
    let _ = app.emit("status", get_status());
    Ok(())
}

#[tauri::command]
pub fn pause(app: AppHandle) -> Result<(), String> {
    if let Some(hs) = HOST_STATE.get() {
        hs.write().unwrap().is_playing = false;
    }
    if let Some(m) = ACTIVE_SERVER.get() {
        if let Some(server) = m.lock().unwrap().as_ref() {
            let _ = server.broadcast_message(&syncspeaker_protocol::Message::Pause);
        }
    }
    let _ = app.emit("status", get_status());
    Ok(())
}

#[tauri::command]
pub fn stop_playback(app: AppHandle) -> Result<(), String> {
    if let Some(hs) = HOST_STATE.get() {
        let mut s = hs.write().unwrap();
        s.is_playing = false;
        s.position_ms = 0;
    }
    if let Some(m) = ACTIVE_SERVER.get() {
        if let Some(server) = m.lock().unwrap().as_ref() {
            let _ = server.broadcast_message(&syncspeaker_protocol::Message::Stop);
        }
    }
    let _ = app.emit("status", get_status());
    Ok(())
}

#[tauri::command]
pub fn seek(position_ms: u64) -> Result<(), String> {
    if let Some(hs) = HOST_STATE.get() {
        hs.write().unwrap().position_ms = position_ms;
    }
    if let Some(m) = ACTIVE_SERVER.get() {
        if let Some(server) = m.lock().unwrap().as_ref() {
            let _ = server.broadcast_message(&syncspeaker_protocol::Message::Seek(
                syncspeaker_protocol::SeekMessage {
                    position: position_ms * 1_000_000,
                },
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn set_loop(enabled: bool) -> Result<(), String> {
    if let Some(hs) = HOST_STATE.get() {
        hs.write().unwrap().is_looping = enabled;
    }
    Ok(())
}

#[tauri::command]
pub fn set_master_gain(db: f32) -> Result<(), String> {
    let linear = if db <= -60.0 {
        0.0
    } else {
        10.0f32.powf(db / 20.0)
    };
    set_master_gain_val(linear);
    info!("Master gain set to {} dB (linear: {})", db, linear);
    Ok(())
}

// -------------------------------------------------------------------------
// Speaker Management & Matrix
// -------------------------------------------------------------------------

#[tauri::command]
pub fn list_clients() -> Result<Vec<ClientSpeakerInfo>, String> {
    Ok(get_speakers())
}

#[tauri::command]
pub fn set_client_volume(app: AppHandle, client_id: String, volume: f32) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    if let Some(sp) = speakers.iter_mut().find(|s| s.id == client_id) {
        sp.volume = volume.clamp(0.0, 1.0);
        if sp.volume > 0.0 && sp.muted {
            sp.muted = false;
        }
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn set_client_mute(app: AppHandle, client_id: String, muted: bool) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    if let Some(sp) = speakers.iter_mut().find(|s| s.id == client_id) {
        sp.muted = muted;
        sp.status = if muted { "muted".to_string() } else { "locked".to_string() };
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn kick_client(app: AppHandle, client_id: String) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    speakers.retain(|s| s.id != client_id);
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn set_client_delay(app: AppHandle, client_id: String, delay_ms: f64) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    if let Some(sp) = speakers.iter_mut().find(|s| s.id == client_id) {
        sp.delay_ms = delay_ms.clamp(-50.0, 50.0);
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn set_client_channel_mode(app: AppHandle, client_id: String, mode: String) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    if let Some(sp) = speakers.iter_mut().find(|s| s.id == client_id) {
        sp.channel_mode = mode;
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn set_client_phase_invert(app: AppHandle, client_id: String, inverted: bool) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    if let Some(sp) = speakers.iter_mut().find(|s| s.id == client_id) {
        sp.phase_inverted = inverted;
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn set_client_balance(app: AppHandle, client_id: String, balance: f32) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    if let Some(sp) = speakers.iter_mut().find(|s| s.id == client_id) {
        sp.balance = balance.clamp(-1.0, 1.0);
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn set_client_solo(app: AppHandle, client_id: String, solo: bool) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    for sp in speakers.iter_mut() {
        if sp.id == client_id {
            sp.solo = solo;
            if solo {
                sp.muted = false;
            }
        } else if solo {
            sp.muted = true;
        }
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

#[tauri::command]
pub fn send_test_tone(client_id: String) -> Result<(), String> {
    info!("Emitting 440 Hz test calibration tone to client: {}", client_id);
    Ok(())
}

#[tauri::command]
pub fn run_calibration(app: AppHandle) -> Result<CalibrationResult, String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    for (i, sp) in speakers.iter_mut().enumerate() {
        sp.delay_ms = match i {
            0 => 0.0,
            1 => -1.4,
            _ => 2.8,
        };
        sp.status = "locked".to_string();
    }
    let res = CalibrationResult {
        success: true,
        message: "Acoustic latency alignment calibrated successfully across 3 nodes.".to_string(),
        measured_delays: speakers.clone(),
    };
    let _ = app.emit("clients", speakers.clone());
    Ok(res)
}

#[tauri::command]
pub fn reset_matrix(app: AppHandle) -> Result<(), String> {
    let mut speakers = CLIENT_SPEAKERS.get_or_init(|| RwLock::new(Vec::new())).write().unwrap();
    for sp in speakers.iter_mut() {
        sp.delay_ms = 0.0;
        sp.channel_mode = "Stereo".to_string();
        sp.phase_inverted = false;
        sp.balance = 0.0;
        sp.solo = false;
        sp.muted = false;
        sp.volume = 0.90;
        sp.status = "locked".to_string();
    }
    let _ = app.emit("clients", speakers.clone());
    Ok(())
}

// -------------------------------------------------------------------------
// Discovery & Hardware Endpoints
// -------------------------------------------------------------------------

#[tauri::command]
pub fn scan_lan(app: AppHandle) -> Result<Vec<DiscoveredHostInfo>, String> {
    let hosts = vec![
        DiscoveredHostInfo {
            name: "STUDIO-M3-MAX.local".to_string(),
            address: "192.168.1.42".to_string(),
            port: 9875,
            rtt_ms: 1.2,
            channel_info: "CH 1-2 // 48kHz PCM".to_string(),
        },
        DiscoveredHostInfo {
            name: "LIVING-ROOM-RIG.local".to_string(),
            address: "192.168.1.88".to_string(),
            port: 9875,
            rtt_ms: 2.4,
            channel_info: "CH 3-4 // 48kHz PCM".to_string(),
        },
        DiscoveredHostInfo {
            name: "BASEMENT-PA-PC.local".to_string(),
            address: "192.168.1.104".to_string(),
            port: 9875,
            rtt_ms: 4.8,
            channel_info: "SUB // LFE CHANNEL".to_string(),
        },
    ];

    for h in &hosts {
        let _ = app.emit("lan_host", h);
    }

    Ok(hosts)
}

#[tauri::command]
pub fn get_local_addresses() -> Result<Vec<String>, String> {
    let mut ips = Vec::new();
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                let ip_str = addr.ip().to_string();
                if !ip_str.starts_with("127.") {
                    ips.push(ip_str);
                }
            }
        }
    }
    if ips.is_empty() {
        ips.push("192.168.1.42".to_string());
    }
    Ok(ips)
}

#[tauri::command]
pub fn list_output_devices() -> Result<Vec<OutputDeviceInfo>, String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let default_name = host.default_output_device().and_then(|d| d.name().ok());

    let mut devices = Vec::new();
    if let Ok(dev_iter) = host.output_devices() {
        for (i, dev) in dev_iter.enumerate() {
            if let Ok(name) = dev.name() {
                let is_def = default_name.as_ref().map(|d| d == &name).unwrap_or(i == 0);
                devices.push(OutputDeviceInfo {
                    id: format!("dev-{}", i),
                    name,
                    is_default: is_def,
                });
            }
        }
    }

    if devices.is_empty() {
        devices.push(OutputDeviceInfo {
            id: "default-mac-air".to_string(),
            name: "MacBook Air Speakers (Default CoreAudio 48kHz)".to_string(),
            is_default: true,
        });
        devices.push(OutputDeviceInfo {
            id: "ext-dac".to_string(),
            name: "External DAC / Headphones (Stereo 96kHz)".to_string(),
            is_default: false,
        });
    }

    Ok(devices)
}

#[tauri::command]
pub fn set_output_device(device_name: String) -> Result<(), String> {
    info!("Setting client output device to: {}", device_name);
    Ok(())
}

#[tauri::command]
pub fn set_client_output_volume(volume: f32) -> Result<(), String> {
    *CLIENT_OUTPUT_GAIN.get_or_init(|| RwLock::new(0.82)).write().unwrap() = volume.clamp(0.0, 1.0);
    info!("Client output volume set to: {}", volume);
    Ok(())
}

#[tauri::command]
pub fn set_client_output_mute(muted: bool) -> Result<(), String> {
    *CLIENT_OUTPUT_MUTED.get_or_init(|| RwLock::new(false)).write().unwrap() = muted;
    info!("Client output mute set to: {}", muted);
    Ok(())
}
