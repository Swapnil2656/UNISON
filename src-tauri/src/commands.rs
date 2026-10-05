//! Tauri commands — the bridge between the React UI and the Rust core engine.

use serde::{Deserialize, Serialize};

use std::sync::{Mutex, OnceLock};

static STOP_HOST_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static STOP_CLIENT_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static GLOBAL_SYNC: OnceLock<std::sync::Arc<tokio::sync::RwLock<syncspeaker_sync::ClockSync>>> = OnceLock::new();
static GLOBAL_JITTER: OnceLock<std::sync::Arc<std::sync::Mutex<syncspeaker_audio::JitterBuffer>>> = OnceLock::new();
static ACTIVE_SERVER: OnceLock<Mutex<Option<syncspeaker_network::StreamServer>>> = OnceLock::new();

/// Application info returned to the frontend
#[derive(Debug, Serialize, Deserialize)]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub protocol_version: u8,
}

/// Status response for the frontend
#[derive(Debug, Serialize, Deserialize)]
pub struct AppStatus {
    pub mode: String, // "idle", "host", "client"
    pub is_playing: bool,
    pub connected_clients: usize,
    pub message: String,
}

/// Get application info
#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        protocol_version: syncspeaker_protocol::PROTOCOL_VERSION,
    }
}

/// Start hosting (load a WAV file and begin streaming)
#[tauri::command]
pub async fn start_host(file_path: String) -> Result<String, String> {
    tracing::info!("Starting host with file: {}", file_path);

    // Decode WAV file
    let audio = syncspeaker_audio::decode_wav(&file_path)
        .map_err(|e| format!("Failed to decode audio: {}", e))?;

    tracing::info!(
        "Decoded: {:.2}s, {} Hz, {} channels, {} frames",
        audio.duration_secs(),
        audio.sample_rate,
        audio.channels,
        audio.total_frames
    );

    // Schedule playback to start in 500ms
    let start_system_time = std::time::SystemTime::now() + std::time::Duration::from_millis(500);
    let start_time_ns = start_system_time.duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;

    // Chunk the audio with absolute timestamps
    let packets = syncspeaker_audio::chunk_audio(&audio, 1, start_time_ns);
    tracing::info!("Created {} audio packets starting at {}", packets.len(), start_time_ns);

    // Start the network server
    let server = syncspeaker_network::StreamServer::new(None);
    let addr = server.start().await.map_err(|e| format!("Failed to start server: {}", e))?;

    // Store server in global state
    ACTIVE_SERVER.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(server);

    // Start local playback on a dedicated thread to keep it alive (cpal Stream is !Send)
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
            tracing::error!("Failed to start audio: {}", e);
            return;
        }
        // Block until stop is requested
        let _ = stop_rx.recv();
        player.stop();
    });
    
    let buffer = buffer_rx.recv().unwrap();
    STOP_HOST_TX.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(stop_tx);

    let jitter = std::sync::Arc::new(std::sync::Mutex::new(syncspeaker_audio::JitterBuffer::new(0, 5000, 20)));

    // Scheduler task for Host
    let jitter_clone = jitter.clone();
    let buffer_clone = buffer.clone();
    tokio::spawn(async move {
        loop {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
            
            let mut popped = false;
            {
                let mut jb = jitter_clone.lock().unwrap();
                while let Some(ts) = jb.peek_timestamp() {
                    if now >= ts {
                        if let Some(packet) = jb.pop() {
                            let mut buf = buffer_clone.lock().unwrap();
                            buf.extend(packet.samples.iter());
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

    // Feed audio to local jitter buffer and broadcast to clients
    let packets_clone = packets.clone();
    tokio::spawn(async move {
        tracing::info!("Starting stream for selected file");
        for packet in &packets_clone {
            // Push to local jitter buffer
            {
                let mut jb = jitter.lock().unwrap();
                jb.push(packet.clone());
            }

            // Broadcast to network clients
            if let Some(m) = ACTIVE_SERVER.get() {
                if let Some(server) = m.lock().unwrap().as_ref() {
                    if let Err(e) = server.broadcast_audio(packet) {
                        tracing::warn!("Broadcast error: {}", e);
                    }
                }
            }

            // Pace the streaming ahead of playback time
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        tracing::info!("Finished streaming all packets");
    });

    // Get local IPs
    let mut ips = Vec::new();
    if let Ok(interfaces) = local_ip_address::list_afinet_netifas() {
        for (name, ip) in interfaces {
            if ip.is_loopback() { continue; }
            if ip.is_ipv4() {
                ips.push(format!("IPv4: {}", ip));
            } else if ip.is_ipv6() {
                // For link-local IPv6, we might need the scope id, but this is a good start
                ips.push(format!("IPv6: [{}]", ip));
            }
        }
    }
    
    let ips_str = if ips.is_empty() {
        "Unknown IP".to_string()
    } else {
        ips.join(", ")
    };

    Ok(format!(
        "Host started! Try connecting to:\n{}\n\nStreaming {:.1}s of audio ({} packets)",
        ips_str,
        audio.duration_secs(),
        packets.len()
    ))
}

/// Stop hosting
#[tauri::command]
pub fn stop_host() -> Result<String, String> {
    tracing::info!("Stopping host");
    if let Some(m) = STOP_HOST_TX.get() {
        if let Some(tx) = m.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }
    if let Some(m) = ACTIVE_SERVER.get() {
        m.lock().unwrap().take();
    }
    Ok("Host stopped".to_string())
}

/// Connect to a host as a client
#[tauri::command]
pub async fn connect_client(host: String, port: Option<u16>) -> Result<String, String> {
    let port = port.unwrap_or(syncspeaker_network::DEFAULT_PORT);
    tracing::info!("Connecting to host {}:{}", host, port);

    let hostname = gethostname::gethostname();
    let device_name = hostname.to_string_lossy().to_string();

    let mut client = syncspeaker_network::StreamClient::new(device_name);
    let (mut rx, tx) = client
        .connect(&host, port)
        .await
        .map_err(|e| format!("Connection failed: {}", e))?;

    // Start audio player on a dedicated thread
    let (buffer_tx, buffer_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();
    
    std::thread::spawn(move || {
        let mut player = syncspeaker_audio::AudioPlayer::new(syncspeaker_audio::AudioConfig::default());
        let _ = buffer_tx.send(player.buffer());
        if let Err(e) = player.start() {
            tracing::error!("Failed to start audio: {}", e);
            return;
        }
        let _ = stop_rx.recv();
        player.stop();
    });
    
    let buffer = buffer_rx.recv().unwrap();
    STOP_CLIENT_TX.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(stop_tx);

    // Initialize Sync Engine
    let sync_engine = GLOBAL_SYNC.get_or_init(|| {
        std::sync::Arc::new(tokio::sync::RwLock::new(syncspeaker_sync::ClockSync::new()))
    }).clone();
    
    // Reset sync on new connection
    {
        let mut sync = sync_engine.blocking_write();
        sync.reset();
    }
    
    let jitter = GLOBAL_JITTER.get_or_init(|| {
        std::sync::Arc::new(std::sync::Mutex::new(syncspeaker_audio::JitterBuffer::new(50, 1000, 20)))
    }).clone();
    
    // Reset jitter on new connection
    {
        let mut jb = jitter.lock().unwrap();
        *jb = syncspeaker_audio::JitterBuffer::new(50, 1000, 20);
    }

    // Scheduler task for Client
    let jitter_clone = jitter.clone();
    let buffer_clone = buffer.clone();
    let sync_clone = sync_engine.clone();
    tokio::spawn(async move {
        loop {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
            
            let mut popped = false;
            let mut host_ts_to_check = None;
            {
                let jb = jitter_clone.lock().unwrap();
                host_ts_to_check = jb.peek_timestamp();
            }

            if let Some(host_ts) = host_ts_to_check {
                // Convert host timestamp to local timestamp
                let local_ts = sync_clone.read().await.host_to_local(host_ts);
                
                if now >= local_ts {
                    let mut jb = jitter_clone.lock().unwrap();
                    if let Some(ts) = jb.peek_timestamp() {
                        if ts == host_ts {
                            if let Some(packet) = jb.pop() {
                                let mut buf = buffer_clone.lock().unwrap();
                                buf.extend(packet.samples.iter());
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

    // Process incoming messages
    let sync_for_rx = sync_engine.clone();
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match msg {
                syncspeaker_protocol::Message::AudioData(packet) => {
                    let mut jb = jitter.lock().unwrap();
                    jb.push(packet);
                }
                syncspeaker_protocol::Message::SyncResponse(resp) => {
                    let client_recv_time = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos() as u64;
                    
                    let mut sync = sync_for_rx.write().await;
                    sync.add_measurement(
                        resp.client_send_time,
                        resp.host_recv_time,
                        resp.host_send_time,
                        client_recv_time
                    );
                }
                syncspeaker_protocol::Message::Play => {
                    tracing::info!("Received Play command");
                }
                syncspeaker_protocol::Message::Pause => {
                    tracing::info!("Received Pause command");
                }
                syncspeaker_protocol::Message::Stop => {
                    tracing::info!("Received Stop command");
                }
                _ => {
                    tracing::debug!("Received message: {:?}", msg.msg_type());
                }
            }
        }
        tracing::info!("Message channel closed");
    });

    // Clock Sync background task (sends SyncRequests)
    let sync_for_tx = sync_engine.clone();
    tokio::spawn(async move {
        loop {
            let interval = sync_for_tx.read().await.suggested_interval();
            tokio::time::sleep(interval).await;
            
            let client_send_time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64;
                
            let req = syncspeaker_protocol::SyncRequest { client_send_time };
            if tx.send(syncspeaker_protocol::Message::SyncRequest(req)).await.is_err() {
                break; // Disconnected
            }
        }
    });

    Ok(format!("Connected to {}:{}", host, port))
}

/// Disconnect from host
#[tauri::command]
pub fn disconnect_client() -> Result<String, String> {
    tracing::info!("Disconnecting from host");
    if let Some(m) = STOP_CLIENT_TX.get() {
        if let Some(tx) = m.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }
    Ok("Disconnected".to_string())
}

/// Get current application status
#[tauri::command]
pub fn get_status() -> AppStatus {
    AppStatus {
        mode: "idle".to_string(),
        is_playing: false,
        connected_clients: 0,
        message: "Ready".to_string(),
    }
}

#[derive(serde::Serialize)]
pub struct SyncDiagnosticsDto {
    pub offset_ms: f64,
    pub rtt_ms: f64,
    pub drift_ms_per_sec: f64,
    pub buffer_ms: f64,
}

#[tauri::command]
pub async fn get_sync_diagnostics() -> Result<SyncDiagnosticsDto, String> {
    let (offset_ms, rtt_ms, drift_ms_per_sec) = if let Some(sync_arc) = GLOBAL_SYNC.get() {
        let sync = sync_arc.read().await;
        let diag = sync.diagnostics();
        (diag.offset_ms, diag.rtt_ms, diag.drift_ms_per_sec)
    } else {
        (0.0, 0.0, 0.0)
    };
    
    let buffer_ms = if let Some(jitter_arc) = GLOBAL_JITTER.get() {
        let jb = jitter_arc.lock().unwrap();
        jb.stats().level_ms
    } else {
        0.0
    };

    Ok(SyncDiagnosticsDto {
        offset_ms,
        rtt_ms,
        drift_ms_per_sec,
        buffer_ms,
    })
}
