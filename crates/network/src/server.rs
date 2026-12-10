//! TCP server for hosting SyncSpeaker audio streams
//!
//! Accepts client connections, checks the session code, and streams
//! timestamped audio packets to all connected clients.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

type ClientList = Arc<Mutex<Vec<ConnectedClient>>>;

/// Something for one client's connection to do, besides streaming
enum Control {
    Send(Arc<Vec<u8>>),
    /// Tell the client why, then close its connection
    Remove(String),
}

type Controls = Arc<Mutex<HashMap<uuid::Uuid, mpsc::UnboundedSender<Control>>>>;

/// Audio stream server
pub struct StreamServer {
    port: u16,
    join_code: String,
    host_name: Option<String>,
    clients: ClientList,
    controls: Controls,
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
            clients: Arc::new(Mutex::new(Vec::new())),
            controls: Arc::new(Mutex::new(HashMap::new())),
            audio_tx,
            accept_task: Mutex::new(None),
        }
    }

    /// Name shown to the people who join, e.g. this computer's name
    pub fn with_host_name(mut self, name: impl Into<String>) -> Self {
        self.host_name = Some(name.into());
        self
    }

    /// Snapshot of the currently connected clients
    pub fn clients(&self) -> Vec<ConnectedClient> {
        self.clients.lock().unwrap().clone()
    }

    /// Send a message to one client. False if it is not connected.
    pub fn send_to(&self, device_id: uuid::Uuid, msg: &Message) -> bool {
        let Ok(encoded) = proto::encode(msg) else { return false };
        match self.controls.lock().unwrap().get(&device_id) {
            Some(control) => control.send(Control::Send(Arc::new(encoded))).is_ok(),
            None => false,
        }
    }

    /// Disconnect one client, telling it `reason`. False if it is not connected.
    pub fn remove_client(&self, device_id: uuid::Uuid, reason: &str) -> bool {
        match self.controls.lock().unwrap().get(&device_id) {
            Some(control) => control.send(Control::Remove(reason.to_string())).is_ok(),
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
                    "Port {} is already in use. Is another SyncSpeaker host running on this computer?",
                    self.port
                )
            })?;

        let addr = listener.local_addr()?;
        info!("SyncSpeaker server listening on {}", addr);

        let clients = self.clients.clone();
        let controls = self.controls.clone();
        let audio_tx = self.audio_tx.clone();
        let join_code = self.join_code.clone();
        let host_name = self.host_name.clone();

        let task = tokio::spawn(async move {
            // Handlers live in this set so that they die with the accept loop.
            let mut handlers = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => match accepted {
                        Ok((stream, peer_addr)) => {
                            info!("New connection from {}", peer_addr);
                            let clients = clients.clone();
                            let controls = controls.clone();
                            let audio_rx = audio_tx.subscribe();
                            let join_code = join_code.clone();
                            let host_name = host_name.clone();
                            handlers.spawn(async move {
                                let peer = peer_addr.to_string();
                                match handle_client(stream, peer.clone(), join_code, host_name, clients, controls, audio_rx).await {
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

        if let Some(previous) = self.accept_task.lock().unwrap().replace(task) {
            previous.abort();
        }

        Ok(addr)
    }

    /// Stop accepting connections and disconnect every client.
    pub fn stop(&self) {
        if let Some(task) = self.accept_task.lock().unwrap().take() {
            task.abort();
        }
        self.clients.lock().unwrap().clear();
        self.controls.lock().unwrap().clear();
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Removes a client from the list when its handler ends, however it ends.
struct Registration {
    clients: ClientList,
    controls: Controls,
    device_id: uuid::Uuid,
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.clients
            .lock()
            .unwrap()
            .retain(|c| c.device_id != self.device_id);
        self.controls.lock().unwrap().remove(&self.device_id);
    }
}

async fn send<W: AsyncWrite + Unpin>(writer: &mut W, bytes: &[u8]) -> Result<()> {
    tokio::time::timeout(WRITE_TIMEOUT, writer.write_all(bytes))
        .await
        .context("client stopped reading")??;
    Ok(())
}

/// Handle a single client connection
async fn handle_client(
    mut stream: TcpStream,
    address: String,
    join_code: String,
    host_name: Option<String>,
    clients: ClientList,
    controls: Controls,
    mut audio_rx: broadcast::Receiver<Arc<Vec<u8>>>,
) -> Result<()> {
    let _ = stream.set_nodelay(true);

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
        let rejection = Message::Error(proto::ErrorMessage {
            code: proto::error_codes::INVALID_CODE,
            message: "That session code does not match this host.".to_string(),
        });
        let _ = send(&mut stream, &proto::encode(&rejection)?).await;
        anyhow::bail!("wrong session code from {}", hello.device_name);
    }

    // List the client before accepting it, so that by the time its connect
    // returns the host already shows it. If accepting fails, dropping the
    // registration takes it off the list again.
    {
        let mut list = clients.lock().unwrap();
        list.retain(|c| c.device_id != hello.device_id);
        list.push(ConnectedClient {
            device_id: hello.device_id,
            device_name: hello.device_name.clone(),
            platform: hello.platform,
            address: address.clone(),
            report: None,
        });
    }
    let (control_tx, mut control_rx) = mpsc::unbounded_channel();
    controls.lock().unwrap().insert(hello.device_id, control_tx);
    let registration = Registration {
        clients,
        controls,
        device_id: hello.device_id,
    };

    // Accept: tell the client what the stream looks like.
    let accept = Message::StreamInfo(proto::StreamInfo {
        stream_id: 1,
        sample_rate: proto::DEFAULT_SAMPLE_RATE,
        channels: proto::DEFAULT_CHANNELS,
        codec: proto::Codec::PcmF32,
        chunk_duration_ms: proto::CHUNK_DURATION_MS,
        total_frames: None,
        host_name,
    });
    send(&mut stream, &proto::encode(&accept)?).await?;
    info!("Client {} ({}) joined", hello.device_name, address);

    let (mut reader, mut writer) = stream.into_split();
    let mut frames = FrameReader::new();

    loop {
        tokio::select! {
            audio = audio_rx.recv() => match audio {
                Ok(bytes) => send(&mut writer, &bytes).await?,
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    warn!("Client {} fell behind, skipped {} packets", hello.device_name, n);
                }
                Err(broadcast::error::RecvError::Closed) => return Ok(()), // host stopped
            },
            control = control_rx.recv() => match control {
                Some(Control::Send(bytes)) => send(&mut writer, &bytes).await?,
                Some(Control::Remove(reason)) => {
                    let notice = Message::Error(proto::ErrorMessage {
                        code: proto::error_codes::REMOVED,
                        message: reason,
                    });
                    let _ = send(&mut writer, &proto::encode(&notice)?).await;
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
                while let Some(message) = frames.next_message()? {
                    match message {
                        Message::SyncRequest(req) => {
                            let response = Message::SyncResponse(proto::SyncResponse {
                                client_send_time: req.client_send_time,
                                host_recv_time,
                                host_send_time: proto::now_ns(),
                            });
                            send(&mut writer, &proto::encode(&response)?).await?;
                        }
                        Message::SpeakerReport(report) => {
                            let mut list = registration.clients.lock().unwrap();
                            if let Some(client) = list.iter_mut().find(|c| c.device_id == hello.device_id) {
                                client.report = Some(report);
                            }
                        }
                        Message::Disconnect => return Ok(()),
                        _ => {}
                    }
                }
            }
        }
    }
}
