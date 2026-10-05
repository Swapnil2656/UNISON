//! TCP client for receiving SyncSpeaker audio streams

use tokio::net::TcpStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use anyhow::{Context, Result};
use tracing::{info, warn, debug};
use syncspeaker_protocol::{self as proto, Message};

/// Client connection state
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Streaming,
    Error(String),
}

/// Callback for received messages
pub type MessageCallback = Box<dyn Fn(Message) + Send + 'static>;

/// Stream client that connects to a SyncSpeaker host
pub struct StreamClient {
    device_id: uuid::Uuid,
    device_name: String,
    state: ConnectionState,
}

impl StreamClient {
    pub fn new(device_name: String) -> Self {
        Self {
            device_id: uuid::Uuid::new_v4(),
            device_name,
            state: ConnectionState::Disconnected,
        }
    }

    /// Connect to a host and start receiving audio.
    /// Returns a channel receiver for incoming messages.
    pub async fn connect(
        &mut self,
        host: &str,
        port: u16,
    ) -> Result<(tokio::sync::mpsc::Receiver<Message>, tokio::sync::mpsc::Sender<Message>)> {
        self.state = ConnectionState::Connecting;
        info!("Connecting to {}:{}", host, port);

        let mut stream = TcpStream::connect(format!("{}:{}", host, port))
            .await
            .with_context(|| format!("Failed to connect to {}:{}", host, port))?;
            
        stream.set_nodelay(true)?;

        // Send Hello
        let hello = Message::Hello(proto::HelloMessage {
            device_id: self.device_id,
            device_name: self.device_name.clone(),
            platform: proto::Platform::current(),
        });
        let hello_bytes = proto::encode(&hello)?;
        stream.write_all(&hello_bytes).await?;

        // Read Welcome
        let mut header_buf = [0u8; proto::HEADER_SIZE];
        stream.read_exact(&mut header_buf).await?;
        let payload_len =
            u32::from_le_bytes([header_buf[4], header_buf[5], header_buf[6], header_buf[7]])
                as usize;
        let mut payload_buf = vec![0u8; payload_len];
        stream.read_exact(&mut payload_buf).await?;

        let mut full_msg = Vec::with_capacity(proto::HEADER_SIZE + payload_len);
        full_msg.extend_from_slice(&header_buf);
        full_msg.extend_from_slice(&payload_buf);

        let (msg, _) = proto::decode(&full_msg)?;
        match &msg {
            Message::Welcome(welcome) => {
                info!(
                    "Connected to host. Session: {}, {} Hz, {} ch, {:?}",
                    welcome.session_id,
                    welcome.sample_rate,
                    welcome.channels,
                    welcome.codec
                );
            }
            _ => {
                anyhow::bail!("Expected Welcome message, got {:?}", msg.msg_type());
            }
        }

        self.state = ConnectionState::Connected;

        let (mut read_half, mut write_half) = stream.into_split();

        // Create message channels
        let (rx_tx, rx_rx) = tokio::sync::mpsc::channel(512); // From server to UI
        let (tx_tx, mut tx_rx) = tokio::sync::mpsc::channel::<Message>(512); // From UI to server

        // Spawn writer task
        tokio::spawn(async move {
            while let Some(msg) = tx_rx.recv().await {
                if let Ok(bytes) = proto::encode(&msg) {
                    if write_half.write_all(&bytes).await.is_err() {
                        break;
                    }
                }
            }
        });

        // Spawn reader task
        tokio::spawn(async move {
            let mut read_buf = vec![0u8; 65536 + proto::HEADER_SIZE];
            let mut partial = Vec::new();

            loop {
                match read_half.read(&mut read_buf).await {
                    Ok(0) => {
                        info!("Host disconnected");
                        break;
                    }
                    Ok(n) => {
                        partial.extend_from_slice(&read_buf[..n]);

                        // Try to decode all complete messages in the buffer
                        loop {
                            if partial.len() < proto::HEADER_SIZE {
                                break;
                            }

                            match proto::decode(&partial) {
                                Ok((msg, consumed)) => {
                                    debug!("Received {:?}", msg.msg_type());
                                    if rx_tx.send(msg).await.is_err() {
                                        return; // receiver dropped
                                    }
                                    partial.drain(..consumed);
                                }
                                Err(proto::ProtocolError::IncompleteMessage { .. }) => {
                                    break; // need more data
                                }
                                Err(e) => {
                                    warn!("Protocol decode error: {}. Dropping partial buffer.", e);
                                    partial.clear();
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        warn!("Read error: {}", e);
                        break;
                    }
                }
            }
        });

        self.state = ConnectionState::Streaming;
        Ok((rx_rx, tx_tx))
    }

    pub fn state(&self) -> &ConnectionState {
        &self.state
    }

    pub fn device_id(&self) -> uuid::Uuid {
        self.device_id
    }
}
