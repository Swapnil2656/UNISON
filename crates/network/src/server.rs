//! TCP server for hosting SyncSpeaker audio streams
//!
//! Accepts client connections, performs handshake, and streams
//! timestamped audio packets to all connected clients.

use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use anyhow::{Context, Result};
use tracing::{info, warn, error};
use syncspeaker_protocol::{self as proto, Message, AudioPacket};

use crate::DEFAULT_PORT;

/// Connected client information
#[derive(Debug, Clone)]
pub struct ConnectedClient {
    pub device_id: uuid::Uuid,
    pub device_name: String,
    pub platform: proto::Platform,
    pub address: String,
}

/// Audio stream server
pub struct StreamServer {
    port: u16,
    clients: Arc<Mutex<Vec<ConnectedClient>>>,
    /// Broadcast channel for sending audio packets to all client handler tasks
    audio_tx: broadcast::Sender<Vec<u8>>,
    /// Handle to the accept loop task, aborted on drop
    accept_task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl StreamServer {
    pub fn new(port: Option<u16>) -> Self {
        let (audio_tx, _) = broadcast::channel(256);
        Self {
            port: port.unwrap_or(DEFAULT_PORT),
            clients: Arc::new(Mutex::new(Vec::new())),
            audio_tx,
            accept_task: Arc::new(Mutex::new(None)),
        }
    }

    /// Get a reference to connected clients
    pub fn clients(&self) -> Arc<Mutex<Vec<ConnectedClient>>> {
        self.clients.clone()
    }

    /// Send an audio packet to all connected clients
    pub fn broadcast_audio(&self, packet: &AudioPacket) -> Result<()> {
        let msg = Message::AudioData(packet.clone());
        let encoded = proto::encode(&msg)?;
        // Ignore error (no receivers is fine, they just haven't connected yet)
        let _ = self.audio_tx.send(encoded);
        Ok(())
    }

    /// Send a control message to all connected clients
    pub fn broadcast_message(&self, msg: &Message) -> Result<()> {
        let encoded = proto::encode(msg)?;
        let _ = self.audio_tx.send(encoded);
        Ok(())
    }

    /// Start the TCP server. This spawns a background task.
    /// Returns the local address the server is bound to.
    pub async fn start(&self) -> Result<std::net::SocketAddr> {
        let listener = TcpListener::bind(format!("0.0.0.0:{}", self.port))
            .await
            .with_context(|| format!("Failed to bind to port {}", self.port))?;

        let addr = listener.local_addr()?;
        info!("SyncSpeaker server listening on {}", addr);

        let clients = self.clients.clone();
        let audio_tx = self.audio_tx.clone();

        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, peer_addr)) => {
                        info!("New connection from {}", peer_addr);
                        let _ = stream.set_nodelay(true);
                        let clients = clients.clone();
                        let audio_rx = audio_tx.subscribe();

                        tokio::spawn(async move {
                            if let Err(e) = handle_client(stream, peer_addr.to_string(), clients, audio_rx).await {
                                warn!("Client {} disconnected: {}", peer_addr, e);
                            }
                        });
                    }
                    Err(e) => {
                        error!("Failed to accept connection: {}", e);
                    }
                }
            }
        });

        // Store the task handle so it can be aborted when StreamServer is dropped
        let mut handle_lock = self.accept_task.lock().await;
        *handle_lock = Some(task);

        Ok(addr)
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        if let Ok(mut handle_lock) = self.accept_task.try_lock() {
            if let Some(task) = handle_lock.take() {
                task.abort();
            }
        }
    }
}

/// Handle a single client connection
async fn handle_client(
    mut stream: TcpStream,
    address: String,
    clients: Arc<Mutex<Vec<ConnectedClient>>>,
    mut audio_rx: broadcast::Receiver<Vec<u8>>,
) -> Result<()> {
    // Read the Hello message
    let mut header_buf = [0u8; proto::HEADER_SIZE];
    stream.read_exact(&mut header_buf).await?;

    // Parse header to get payload length
    let payload_len = u32::from_le_bytes([header_buf[4], header_buf[5], header_buf[6], header_buf[7]]) as usize;
    let mut payload_buf = vec![0u8; payload_len];
    stream.read_exact(&mut payload_buf).await?;

    let mut full_msg = Vec::with_capacity(proto::HEADER_SIZE + payload_len);
    full_msg.extend_from_slice(&header_buf);
    full_msg.extend_from_slice(&payload_buf);

    let (msg, _) = proto::decode(&full_msg)?;

    let client_info = match msg {
        Message::Hello(hello) => {
            info!("Client introduced: {} ({})", hello.device_name, hello.device_id);
            ConnectedClient {
                device_id: hello.device_id,
                device_name: hello.device_name.clone(),
                platform: hello.platform,
                address: address.clone(),
            }
        }
        _ => {
            warn!("Expected Hello message, got {:?}", msg.msg_type());
            anyhow::bail!("Protocol violation: expected Hello");
        }
    };

    // Send Welcome
    let welcome = Message::Welcome(proto::WelcomeMessage {
        session_id: uuid::Uuid::new_v4(),
        sample_rate: proto::DEFAULT_SAMPLE_RATE,
        channels: proto::DEFAULT_CHANNELS,
        codec: proto::Codec::PcmF32,
    });
    let welcome_bytes = proto::encode(&welcome)?;
    stream.write_all(&welcome_bytes).await?;

    // Register client
    {
        let mut clients = clients.lock().await;
        clients.push(client_info.clone());
    }

    info!("Client {} registered, streaming audio", client_info.device_name);

    // Split the TCP stream for concurrent read/write
    let (mut reader, mut writer) = stream.into_split();
    
    // Channel for sending control messages back to the client
    let (control_tx, mut control_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(32);

    // Forward audio packets and control messages to this client
    let client_name = client_info.device_name.clone();
    let forward_handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                audio_res = audio_rx.recv() => {
                    match audio_res {
                        Ok(data) => {
                            if let Err(e) = writer.write_all(&data).await {
                                warn!("Failed to send audio to {}: {}", client_name, e);
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(n)) => {
                            warn!("Client {} lagged by {} messages", client_name, n);
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            break;
                        }
                    }
                }
                control_res = control_rx.recv() => {
                    if let Some(data) = control_res {
                        if let Err(e) = writer.write_all(&data).await {
                            warn!("Failed to send control msg to {}: {}", client_name, e);
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
        }
    });

    // Read incoming messages from client (sync requests, control)
    let device_id = client_info.device_id;
    let _read_handle = tokio::spawn(async move {
        let mut read_buf = vec![0u8; 65536];
        let mut partial = Vec::new();
        
        loop {
            match reader.read(&mut read_buf).await {
                Ok(0) => break, // connection closed
                Ok(n) => {
                    partial.extend_from_slice(&read_buf[..n]);
                    
                    loop {
                        if partial.len() < proto::HEADER_SIZE {
                            break;
                        }
                        match proto::decode(&partial) {
                            Ok((msg, consumed)) => {
                                if let Message::SyncRequest(req) = msg {
                                    let host_recv_time = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .unwrap()
                                        .as_nanos() as u64;
                                        
                                    let host_send_time = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .unwrap()
                                        .as_nanos() as u64;
                                        
                                    let resp = Message::SyncResponse(proto::SyncResponse {
                                        client_send_time: req.client_send_time,
                                        host_recv_time,
                                        host_send_time,
                                    });
                                    
                                    if let Ok(bytes) = proto::encode(&resp) {
                                        let _ = control_tx.send(bytes).await;
                                    }
                                }
                                partial.drain(..consumed);
                            }
                            Err(proto::ProtocolError::IncompleteMessage { .. }) => {
                                break;
                            }
                            Err(e) => {
                                warn!("Server decode error: {}", e);
                                partial.clear();
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    warn!("Read error from client: {}", e);
                    break;
                }
            }
        }
    });

    // Wait for the forward task to finish (client disconnected)
    let _ = forward_handle.await;

    // Unregister client
    {
        let mut clients = clients.lock().await;
        clients.retain(|c| c.device_id != device_id);
    }

    info!("Client {} disconnected", address);
    Ok(())
}
