//! TCP server for hosting SyncSpeaker audio streams
//!
//! Accepts client connections, checks the session code, and streams
//! timestamped audio packets to all connected clients.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use syncspeaker_protocol::{self as proto, AudioPacket, Message};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};
use tokio::task::{JoinHandle, JoinSet};
use tracing::{error, info, warn};

use crate::{read_message, FrameReader, DEFAULT_PORT, HANDSHAKE_TIMEOUT};

/// A client that stops reading for this long is dropped, so one stalled
/// speaker cannot hold up its own connection forever.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// How often the host sends a keepalive heartbeat to each connected client so
/// paused or silent sessions do not hit the client's 15-second read timeout.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);

/// Maximum simultaneous connections accepted by the host.
const MAX_CONNECTIONS: usize = 64;

/// Maximum failed session-code attempts allowed per IP within `AUTH_WINDOW`.
const MAX_AUTH_FAILURES: u32 = 10;
const AUTH_WINDOW: Duration = Duration::from_secs(60);

/// Connected client information
#[derive(Debug, Clone)]
pub struct ConnectedClient {
    pub device_id: uuid::Uuid,
    pub device_name: String,
    pub platform: proto::Platform,
    pub address: String,
    /// The speaker's latest report about itself, once it has sent one
    pub report: Option<proto::SpeakerReport>,
}

/// A control/queue/upload message sent by a connected client to the host
#[derive(Debug, Clone)]
pub struct ClientMessage {
    pub device_id: uuid::Uuid,
    pub device_name: String,
    pub message: Message,
}

type ClientList = Arc<Mutex<Vec<ConnectedClient>>>;
type InboundSender = Arc<Mutex<Option<mpsc::UnboundedSender<ClientMessage>>>>;

/// Something for one client's connection to do, besides streaming
enum Control {
    Send(Arc<Vec<u8>>),
    /// Tell the client why, then close its connection
    Remove(String),
}

type Controls = Arc<Mutex<HashMap<uuid::Uuid, (u64, mpsc::UnboundedSender<Control>)>>>;
type AuthFailures = Arc<Mutex<HashMap<IpAddr, (u32, Instant)>>>;

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Audio stream server
pub struct StreamServer {
    port: u16,
    join_code: String,
    host_name: Option<String>,
    encrypted: bool,
    codec: proto::Codec,
    clients: ClientList,
    controls: Controls,
    auth_failures: AuthFailures,
    inbound_tx: InboundSender,
    /// Broadcast channel for sending encoded messages to all client handler tasks
    audio_tx: broadcast::Sender<Arc<Vec<u8>>>,
    /// Accept loop; aborting it also aborts every client handler it spawned
    accept_task: Mutex<Option<JoinHandle<()>>>,
}

impl StreamServer {
    /// Create a server for the session identified by `join_code`.
    /// Clients that present a different code are turned away.
    pub fn new(port: Option<u16>, join_code: impl Into<String>) -> Self {
        let (audio_tx, _) = broadcast::channel(256);
        Self {
            port: port.unwrap_or(DEFAULT_PORT),
            join_code: join_code.into(),
            host_name: None,
            encrypted: false,
            codec: proto::Codec::PcmF32,
            clients: Arc::new(Mutex::new(Vec::new())),
            controls: Arc::new(Mutex::new(HashMap::new())),
            auth_failures: Arc::new(Mutex::new(HashMap::new())),
            inbound_tx: Arc::new(Mutex::new(None)),
            audio_tx,
            accept_task: Mutex::new(None),
        }
    }

    /// Receive non-audio messages sent by connected clients (queue actions,
    /// track uploads, etc.). Calling this again replaces the receiver.
    pub fn subscribe_client_messages(&self) -> mpsc::UnboundedReceiver<ClientMessage> {
        let (tx, rx) = mpsc::unbounded_channel();
        *lock(&self.inbound_tx) = Some(tx);
        rx
    }

    /// Name shown to the people who join, e.g. this computer's name
    pub fn with_host_name(mut self, name: impl Into<String>) -> Self {
        self.host_name = Some(name.into());
        self
    }

    /// Enable end-to-end authenticated encryption (X25519 + ChaCha20-Poly1305)
    /// for all post-handshake traffic.
    pub fn with_encryption(mut self, enabled: bool) -> Self {
        self.encrypted = enabled;
        self
    }

    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    /// Advertise the wire codec (`PcmF32` or `Opus`) sent to clients.
    pub fn with_codec(mut self, codec: proto::Codec) -> Self {
        self.codec = codec;
        self
    }

    pub fn codec(&self) -> proto::Codec {
        self.codec
    }

    /// Send an Opus-compressed audio packet to all connected clients
    pub fn broadcast_opus(&self, packet: &proto::OpusPacket) -> Result<()> {
        self.broadcast_message(&Message::AudioOpus(packet.clone()))
    }

    /// Snapshot of the currently connected clients
    pub fn clients(&self) -> Vec<ConnectedClient> {
        lock(&self.clients).clone()
    }

    /// Send a message to one client. False if it is not connected.
    pub fn send_to(&self, device_id: uuid::Uuid, msg: &Message) -> bool {
        let Ok(encoded) = proto::encode(msg) else { return false };
        match lock(&self.controls).get(&device_id) {
            Some((_, control)) => control.send(Control::Send(Arc::new(encoded))).is_ok(),
            None => false,
        }
    }

    /// Disconnect one client, telling it `reason`. False if it is not connected.
    pub fn remove_client(&self, device_id: uuid::Uuid, reason: &str) -> bool {
        match lock(&self.controls).get(&device_id) {
            Some((_, control)) => control.send(Control::Remove(reason.to_string())).is_ok(),
            None => false,
        }
    }

    /// Send an audio packet to all connected clients
    pub fn broadcast_audio(&self, packet: &AudioPacket) -> Result<()> {
        self.broadcast_message(&Message::AudioData(packet.clone()))
    }

    /// Send a message to all connected clients
    pub fn broadcast_message(&self, msg: &Message) -> Result<()> {
        // Skip the encoding work while nobody is listening.
        if self.audio_tx.receiver_count() == 0 {
            return Ok(());
        }
        let encoded = proto::encode(msg)?;
        // An error only means the last client left in the meantime.
        let _ = self.audio_tx.send(Arc::new(encoded));
        Ok(())
    }

    /// Start the TCP server. This spawns a background task.
    /// Returns the local address the server is bound to.
    pub async fn start(&self) -> Result<std::net::SocketAddr> {
        let listener = TcpListener::bind(("0.0.0.0", self.port))
            .await
            .with_context(|| {
                format!(
                    "Port {} is already in use. Is another Unison host running on this computer?",
                    self.port
                )
            })?;

        let addr = listener.local_addr()?;
        info!("Unison server listening on {}", addr);

        let clients = self.clients.clone();
        let controls = self.controls.clone();
        let auth_failures = self.auth_failures.clone();
        let inbound_tx = self.inbound_tx.clone();
        let audio_tx = self.audio_tx.clone();
        let join_code = self.join_code.clone();
        let host_name = self.host_name.clone();
        let encrypted = self.encrypted;
        let codec = self.codec;

        let task = tokio::spawn(async move {
            // Handlers live in this set so that they die with the accept loop.
            let mut handlers = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => match accepted {
                        Ok((stream, peer_addr)) => {
                            if handlers.len() >= MAX_CONNECTIONS {
                                warn!("Rejecting connection from {}: server at capacity ({})", peer_addr, MAX_CONNECTIONS);
                                drop(stream);
                                continue;
                            }
                            info!("New connection from {}", peer_addr);
                            let clients = clients.clone();
                            let controls = controls.clone();
                            let auth_failures = auth_failures.clone();
                            let inbound_tx = inbound_tx.clone();
                            let audio_rx = audio_tx.subscribe();
                            let join_code = join_code.clone();
                            let host_name = host_name.clone();
                            handlers.spawn(async move {
                                let peer = peer_addr.to_string();
                                match handle_client(
                                    stream,
                                    peer_addr.ip(),
                                    peer.clone(),
                                    join_code,
                                    host_name,
                                    encrypted,
                                    codec,
                                    clients,
                                    controls,
                                    auth_failures,
                                    inbound_tx,
                                    audio_rx,
                                )
                                .await
                                {
                                    Ok(()) => info!("Client {} disconnected", peer),
                                    Err(e) => warn!("Client {} dropped: {:#}", peer, e),
                                }
                            });
                        }
                        Err(e) => {
                            error!("Failed to accept connection: {}", e);
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    },
                    Some(_) = handlers.join_next(), if !handlers.is_empty() => {}
                }
            }
        });

        if let Some(previous) = lock(&self.accept_task).replace(task) {
            previous.abort();
        }

        Ok(addr)
    }

    /// Stop accepting connections and disconnect every client.
    pub fn stop(&self) {
        if let Some(task) = lock(&self.accept_task).take() {
            task.abort();
        }
        lock(&self.clients).clear();
        lock(&self.controls).clear();
        lock(&self.auth_failures).clear();
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Removes a client from the list when its handler ends, only if this handler
/// is still the active connection for `device_id`.
struct Registration {
    clients: ClientList,
    controls: Controls,
    device_id: uuid::Uuid,
    conn_id: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut controls = lock(&self.controls);
        let is_current = controls
            .get(&self.device_id)
            .is_some_and(|(id, _)| *id == self.conn_id);
        if is_current {
            controls.remove(&self.device_id);
            lock(&self.clients).retain(|c| c.device_id != self.device_id);
        }
    }
}

fn is_rate_limited(auth_failures: &AuthFailures, ip: IpAddr) -> bool {
    let mut map = lock(auth_failures);
    let now = Instant::now();
    map.retain(|_, (_, since)| now.duration_since(*since) < AUTH_WINDOW);
    map.get(&ip)
        .is_some_and(|(count, _)| *count >= MAX_AUTH_FAILURES)
}

fn record_auth_failure(auth_failures: &AuthFailures, ip: IpAddr) {
    let mut map = lock(auth_failures);
    let now = Instant::now();
    let entry = map.entry(ip).or_insert((0, now));
    if now.duration_since(entry.1) >= AUTH_WINDOW {
        *entry = (1, now);
    } else {
        entry.0 = entry.0.saturating_add(1);
    }
}

async fn send<W: AsyncWrite + Unpin>(writer: &mut W, bytes: &[u8]) -> Result<()> {
    tokio::time::timeout(WRITE_TIMEOUT, writer.write_all(bytes))
        .await
        .context("client stopped reading")??;
    Ok(())
}

async fn send_maybe_encrypted<W: AsyncWrite + Unpin>(
    writer: &mut W,
    cipher: Option<&mut proto::SessionCipher>,
    bytes: &[u8],
) -> Result<()> {
    match cipher {
        Some(c) => {
            let sealed = c.encrypt(bytes)?;
            let wrapped = proto::encode(&Message::EncryptedFrame(sealed))?;
            send(writer, &wrapped).await
        }
        None => send(writer, bytes).await,
    }
}

/// Handle a single client connection
#[allow(clippy::too_many_arguments)]
async fn handle_client(
    mut stream: TcpStream,
    peer_ip: IpAddr,
    address: String,
    join_code: String,
    host_name: Option<String>,
    encrypted: bool,
    codec: proto::Codec,
    clients: ClientList,
    controls: Controls,
    auth_failures: AuthFailures,
    inbound_tx: InboundSender,
    mut audio_rx: broadcast::Receiver<Arc<Vec<u8>>>,
) -> Result<()> {
    let _ = stream.set_nodelay(true);

    if is_rate_limited(&auth_failures, peer_ip) {
        let rejection = Message::Error(proto::ErrorMessage {
            code: proto::error_codes::INVALID_CODE,
            message: "Too many failed attempts. Please wait a minute and try again.".to_string(),
        });
        let _ = send(&mut stream, &proto::encode(&rejection)?).await;
        anyhow::bail!("rate-limited peer {}", peer_ip);
    }

    // Speak first, so the client knows what it reached before it sends anything.
    let welcome = Message::Welcome(proto::WelcomeMessage {
        session_id: uuid::Uuid::new_v4(),
        sample_rate: proto::DEFAULT_SAMPLE_RATE,
        channels: proto::DEFAULT_CHANNELS,
        codec: proto::Codec::PcmF32,
    });
    send(&mut stream, &proto::encode(&welcome)?).await?;

    let hello = match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_message(&mut stream))
        .await
        .context("no Hello received")??
    {
        Message::Hello(hello) => hello,
        other => anyhow::bail!("expected Hello, got {:?}", other.msg_type()),
    };

    if hello.join_code != join_code {
        record_auth_failure(&auth_failures, peer_ip);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let rejection = Message::Error(proto::ErrorMessage {
            code: proto::error_codes::INVALID_CODE,
            message: "That session code does not match this host.".to_string(),
        });
        let _ = send(&mut stream, &proto::encode(&rejection)?).await;
        anyhow::bail!("wrong session code from {}", hello.device_name);
    }

    let conn_id = NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed);

    let (control_tx, mut control_rx) = mpsc::unbounded_channel();
    // List the client and register its control channel together under the same
    // lock order as Registration::drop (controls -> clients), so a concurrent
    // stale disconnect cannot evict this newer connection.
    {
        let mut control_map = lock(&controls);
        let mut list = lock(&clients);
        list.retain(|c| c.device_id != hello.device_id);
        list.push(ConnectedClient {
            device_id: hello.device_id,
            device_name: hello.device_name.clone(),
            platform: hello.platform,
            address: address.clone(),
            report: None,
        });
        control_map.insert(hello.device_id, (conn_id, control_tx));
    }
    let registration = Registration {
        clients,
        controls,
        device_id: hello.device_id,
        conn_id,
    };

    // Accept: tell the client what the stream looks like.
    let accept = Message::StreamInfo(proto::StreamInfo {
        stream_id: 1,
        sample_rate: proto::DEFAULT_SAMPLE_RATE,
        channels: proto::DEFAULT_CHANNELS,
        codec,
        chunk_duration_ms: proto::CHUNK_DURATION_MS,
        total_frames: None,
        host_name,
        encrypted,
    });
    send(&mut stream, &proto::encode(&accept)?).await?;

    // Optional X25519 key exchange for end-to-end encrypted sessions.
    let (mut tx_cipher, rx_cipher) = if encrypted {
        let host_kex = proto::KeyExchange::generate();
        send(&mut stream, &proto::encode(&Message::KeyExchange(host_kex.public_bytes()))?).await?;
        let client_pub = match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_message(&mut stream)).await {
            Ok(Ok(Message::KeyExchange(key))) => key,
            Ok(Ok(other)) => anyhow::bail!("expected KeyExchange, got {:?}", other.msg_type()),
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => anyhow::bail!("timed out waiting for client KeyExchange"),
        };
        let tx = host_kex.derive_cipher(client_pub, &join_code, *b"H->C");
        let rx = host_kex.derive_cipher(client_pub, &join_code, *b"C->H");
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };

    info!("Client {} ({}) joined (encrypted={})", hello.device_name, address, encrypted);

    let (mut reader, mut writer) = stream.into_split();
    let mut frames = FrameReader::new();
    let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Skip the immediate first tick right after StreamInfo was sent.
    heartbeat.tick().await;

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                let hb = Message::Heartbeat(proto::HeartbeatMessage {
                    timestamp: proto::now_ns(),
                });
                send_maybe_encrypted(&mut writer, tx_cipher.as_mut(), &proto::encode(&hb)?).await?;
            }
            audio = audio_rx.recv() => match audio {
                Ok(bytes) => send_maybe_encrypted(&mut writer, tx_cipher.as_mut(), &bytes).await?,
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    warn!("Client {} fell behind, skipped {} packets", hello.device_name, n);
                }
                Err(broadcast::error::RecvError::Closed) => return Ok(()), // host stopped
            },
            control = control_rx.recv() => match control {
                Some(Control::Send(bytes)) => send_maybe_encrypted(&mut writer, tx_cipher.as_mut(), &bytes).await?,
                Some(Control::Remove(reason)) => {
                    let notice = Message::Error(proto::ErrorMessage {
                        code: proto::error_codes::REMOVED,
                        message: reason,
                    });
                    let _ = send_maybe_encrypted(&mut writer, tx_cipher.as_mut(), &proto::encode(&notice)?).await;
                    info!("Removed {} from the session", hello.device_name);
                    return Ok(());
                }
                None => return Ok(()), // host stopped
            },
            more = frames.fill(&mut reader) => {
                if !more? {
                    return Ok(()); // client closed the connection
                }
                let host_recv_time = proto::now_ns();
                while let Some(raw_message) = frames.next_message()? {
                    let message = match (&rx_cipher, raw_message) {
                        (Some(cipher), Message::EncryptedFrame(sealed)) => {
                            let plain = cipher.decrypt(&sealed)?;
                            let (inner, _) = proto::decode(&plain)?;
                            inner
                        }
                        (Some(_), other) => {
                            anyhow::bail!("rejected unencrypted {:?} on encrypted session", other.msg_type());
                        }
                        (None, msg) => msg,
                    };
                    match message {
                        Message::SyncRequest(req) => {
                            let response = Message::SyncResponse(proto::SyncResponse {
                                client_send_time: req.client_send_time,
                                host_recv_time,
                                host_send_time: proto::now_ns(),
                            });
                            send_maybe_encrypted(&mut writer, tx_cipher.as_mut(), &proto::encode(&response)?).await?;
                        }
                        Message::Heartbeat(hb) => {
                            send_maybe_encrypted(&mut writer, tx_cipher.as_mut(), &proto::encode(&Message::Heartbeat(hb))?).await?;
                        }
                        Message::SpeakerReport(report) => {
                            let mut list = lock(&registration.clients);
                            if let Some(client) = list.iter_mut().find(|c| c.device_id == hello.device_id) {
                                client.report = Some(report);
                            }
                        }
                        Message::Disconnect => return Ok(()),
                        other @ (Message::QueueAddMusic(_)
                        | Message::RemoteControl(_)
                        | Message::QueueRemove(_)
                        | Message::QueueMove(_)
                        | Message::QueueAction(_)
                        | Message::TrackUploadStart(_)
                        | Message::TrackUploadChunk(_)
                        | Message::TrackUploadEnd(_)) => {
                            let tx = lock(&inbound_tx).clone();
                            if let Some(tx) = tx {
                                let _ = tx.send(ClientMessage {
                                    device_id: hello.device_id,
                                    device_name: hello.device_name.clone(),
                                    message: other,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}
