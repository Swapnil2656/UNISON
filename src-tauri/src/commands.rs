//! Tauri commands — the bridge between the React UI and the Rust core engine.

use serde::{Deserialize, Serialize};

use std::sync::{Mutex, OnceLock};

static STOP_HOST_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static STOP_CLIENT_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();
static GLOBAL_SYNC: OnceLock<std::sync::Arc<tokio::sync::RwLock<syncspeaker_sync::ClockSync>>> = OnceLock::new();
static GLOBAL_JITTER: OnceLock<std::sync::Arc<std::sync::Mutex<syncspeaker_audio::JitterBuffer>>> = OnceLock::new();
static ACTIVE_SERVER: OnceLock<Mutex<Option<syncspeaker_network::StreamServer>>> = OnceLock::new();
static TUNNEL_PROCESS: OnceLock<Mutex<Option<std::process::Child>>> = OnceLock::new();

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

/// List available audio devices (input and output)
#[tauri::command]
pub fn list_audio_devices() -> Result<serde_json::Value, String> {
    let input_devices = syncspeaker_audio::list_input_devices();
    let output_devices = syncspeaker_audio::list_output_devices();
    
    Ok(serde_json::json!({
        "input": input_devices,
        "output": output_devices
    }))
}

/// Start hosting (capture system audio and stream it)
#[tauri::command]
pub async fn start_host(input_device: Option<String>, output_device: Option<String>) -> Result<String, String> {
    tracing::info!("Starting host with LIVE system audio capture");
    tracing::info!("Input device: {:?}, Output device: {:?}", input_device, output_device);

    let audio_config = syncspeaker_audio::AudioConfig::default();

    // Start the network server
    let server = syncspeaker_network::StreamServer::new(None);
    let addr = server.start().await.map_err(|e| format!("Failed to start server: {}", e))?;

    // Store server in global state
    ACTIVE_SERVER.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(server);

    // Set up local playback on a SPECIFIC output device (for monitoring)
    let (buffer_tx, buffer_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();
    
    let audio_config_clone = audio_config.clone();
    let output_device_clone = output_device.clone();
    std::thread::spawn(move || {
        let mut player = if let Some(dev) = output_device_clone {
            syncspeaker_audio::AudioPlayer::new_with_device(audio_config_clone, dev)
        } else {
            syncspeaker_audio::AudioPlayer::new(audio_config_clone)
        };
        let _ = buffer_tx.send(player.buffer());
        if let Err(e) = player.start() {
            tracing::error!("Failed to start audio player: {}", e);
            return;
        }
        // Block until stop is requested
        let _ = stop_rx.recv();
        player.stop();
    });
    
    let buffer = buffer_rx.recv().unwrap();
    STOP_HOST_TX.get_or_init(|| Mutex::new(None)).lock().unwrap().replace(stop_tx);

    let jitter = std::sync::Arc::new(std::sync::Mutex::new(syncspeaker_audio::JitterBuffer::new(0, 5000, 20)));

    // Scheduler task for Host (playback locally)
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

    // Start Live Audio Capture
    let (packet_tx, mut packet_rx) = tokio::sync::mpsc::unbounded_channel();
    
    std::thread::spawn(move || {
        let mut capture = if let Some(dev) = input_device {
            syncspeaker_audio::AudioCapture::new_with_device(audio_config, packet_tx, dev)
        } else {
            syncspeaker_audio::AudioCapture::new(audio_config, packet_tx)
        };
        if let Err(e) = capture.start() {
            tracing::error!("Failed to start live capture: {}", e);
            return;
        }
        // Run indefinitely (stops when host stops and channel closes)
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });

    // Process and broadcast captured packets
    tokio::spawn(async move {
        tracing::info!("Listening for live audio packets...");
        while let Some(packet) = packet_rx.recv().await {
            // Push to local jitter buffer
            {
                let mut jb = jitter.lock().unwrap();
                jb.push(packet.clone());
            }

            // Broadcast to network clients
            if let Some(m) = ACTIVE_SERVER.get() {
                if let Some(server) = m.lock().unwrap().as_ref() {
                    if let Err(e) = server.broadcast_audio(&packet) {
                        tracing::warn!("Broadcast error: {}", e);
                    }
                }
            }
        }
        tracing::info!("Live audio broadcast stopped");
    });

    // Get local IPs
    let mut ips = Vec::new();
    if let Ok(interfaces) = local_ip_address::list_afinet_netifas() {
        for (_name, ip) in interfaces {
            if ip.is_loopback() { continue; }
            if ip.is_ipv4() {
                ips.push(format!("IPv4: {}", ip));
            } else if ip.is_ipv6() {
                ips.push(format!("IPv6: [{}]", ip));
            }
        }
    }
    let ips_str = if ips.is_empty() { "Unknown IP".to_string() } else { ips.join(", ") };

    // Try to spawn bore for a public join code
    let mut join_code = None;
    
    let bore_path = format!("{}/.cargo/bin/bore", std::env::var("HOME").unwrap_or_default());
    let mut bore_missing = false;
    
    if !std::path::Path::new(&bore_path).exists() {
        bore_missing = true;
        tracing::warn!("bore-cli not found at {}", bore_path);
    } else if let Ok(mut child) = std::process::Command::new(&bore_path)
        .args(["local", &syncspeaker_network::DEFAULT_PORT.to_string(), "--to", "bore.pub"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        let (tx, rx) = std::sync::mpsc::channel();
        
        let tx1 = tx.clone();
        if let Some(stdout) = child.stdout.take() {
            std::thread::spawn(move || {
                use std::io::BufRead;
                let reader = std::io::BufReader::new(stdout);
                for line in reader.lines().flatten() {
                    tracing::info!("bore stdout: {}", line);
                    if let Some(idx) = line.find("listening at bore.pub:") {
                        let port_str = &line[idx + 22..];
                        let port: String = port_str.chars().filter(|c| c.is_ascii_digit()).collect();
                        let _ = tx1.send(port);
                        break;
                    }
                }
            });
        }
        
        let tx2 = tx.clone();
        if let Some(stderr) = child.stderr.take() {
            std::thread::spawn(move || {
                use std::io::BufRead;
                let reader = std::io::BufReader::new(stderr);
                for line in reader.lines().flatten() {
                    tracing::info!("bore stderr: {}", line);
                    if let Some(idx) = line.find("listening at bore.pub:") {
                        let port_str = &line[idx + 22..];
                        let port: String = port_str.chars().filter(|c| c.is_ascii_digit()).collect();
                        let _ = tx2.send(port);
                        break;
                    }
                }
            });
        }

        if let Ok(port) = rx.recv_timeout(std::time::Duration::from_secs(8)) {
            join_code = Some(port);
        }
        
        // Save the process so we can kill it later
        if let Some(m) = TUNNEL_PROCESS.get() {
            *m.lock().unwrap() = Some(child);
        } else {
            let _ = TUNNEL_PROCESS.set(Mutex::new(Some(child)));
        }
    }

    let relay_msg = if let Some(code) = join_code {
        format!("Public Join Code: {}\n\nLocal IPs:\n{}", code, ips_str)
    } else if bore_missing {
        format!("WARNING: bore-cli is not installed on this Mac!\nRun 'cargo install bore-cli' to enable Join Codes.\n\nLocal IPs:\n{}", ips_str)
    } else {
        format!("Failed to generate Join Code (timeout)\n\nLocal IPs:\n{}", ips_str)
    };

    Ok(format!(
        "Host started (Live Capture)!\n{}",
        relay_msg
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
    if let Some(m) = TUNNEL_PROCESS.get() {
        if let Some(mut child) = m.lock().unwrap().take() {
            let _ = child.kill();
        }
    }
    Ok("Host stopped".to_string())
}

/// Connect to a host as a client
#[tauri::command]
pub async fn connect_client(host: String, port: Option<u16>, output_device: Option<String>) -> Result<String, String> {
    let host = host.trim().to_string();
    
    // Auto-detect if user just typed the 5-digit bore.pub join code
    let (actual_host, actual_port) = if host.chars().all(|c| c.is_ascii_digit()) && !host.is_empty() {
        ("bore.pub".to_string(), host.parse::<u16>().unwrap_or(syncspeaker_network::DEFAULT_PORT))
    } else if host.contains(':') {
        let parts: Vec<&str> = host.split(':').collect();
        let p = parts.get(1).and_then(|p| p.parse::<u16>().ok()).unwrap_or(syncspeaker_network::DEFAULT_PORT);
        (parts[0].to_string(), p)
    } else if host.contains('.') && !host.contains("bore") {
        // Direct IP without port, use default port
        (host.clone(), port.unwrap_or(syncspeaker_network::DEFAULT_PORT))
    } else {
        (host.clone(), port.unwrap_or(syncspeaker_network::DEFAULT_PORT))
    };
    tracing::info!("Connecting to host {}:{}", actual_host, actual_port);

    let hostname = gethostname::gethostname();
    let device_name = hostname.to_string_lossy().to_string();

    let mut client = syncspeaker_network::StreamClient::new(device_name);
    let (mut rx, tx) = client
        .connect(&actual_host, actual_port)
        .await
        .map_err(|e| format!("Connection failed: {}", e))?;

    // Start audio player on a dedicated thread
    let (buffer_tx, buffer_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();
    
    let output_device_clone = output_device.clone();
    std::thread::spawn(move || {
        let mut player = if let Some(dev) = output_device_clone {
            syncspeaker_audio::AudioPlayer::new_with_device(syncspeaker_audio::AudioConfig::default(), dev)
        } else {
            syncspeaker_audio::AudioPlayer::new(syncspeaker_audio::AudioConfig::default())
        };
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
        let mut sync = sync_engine.write().await;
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

    Ok(format!("Connected to {}:{}", actual_host, actual_port))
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
    // Check if we are running as Host
    if let Some(m) = ACTIVE_SERVER.get() {
        if let Some(server) = m.lock().unwrap().as_ref() {
            let count = server.clients().try_lock().map(|g| g.len()).unwrap_or(0);
            return AppStatus {
                mode: "host".to_string(),
                is_playing: true,
                connected_clients: count,
                message: "Streaming Audio".to_string(),
            };
        }
    }

    // Check if we are running as Client
    if let Some(sync_arc) = GLOBAL_SYNC.get() {
        if let Ok(sync) = sync_arc.try_read() {
            if sync.state() != syncspeaker_sync::SyncState::Unsynchronized {
                return AppStatus {
                    mode: "client".to_string(),
                    is_playing: true,
                    connected_clients: 0,
                    message: "Synchronized".to_string(),
                };
            }
        }
    }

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
