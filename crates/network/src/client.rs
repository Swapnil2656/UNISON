//! TCP client for receiving SyncSpeaker audio streams

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use syncspeaker_protocol::{self as proto, Message, ProtocolError};
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tracing::{info, warn};

use crate::{read_message, FrameReader, HANDSHAKE_TIMEOUT};

/// How long to wait for the TCP connection itself
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// How long to wait for each address when trying many at once. Computers on
/// the same network answer within a few milliseconds or not at all.
const SCAN_CONNECT_TIMEOUT: Duration = Duration::from_millis(700);

/// Most connection attempts `connect_first` has open at once. Each one is
/// an open file, and programs on macOS start with a limit of 256 of those.
pub const MAX_ATTEMPTS_IN_FLIGHT: usize = 128;

/// Why a connection attempt failed
#[derive(Debug, Error)]
pub enum ConnectError {
    /// Nothing answered at that address
    #[error("could not reach {0}")]
    Unreachable(String),
    /// Something answered, but it is not a SyncSpeaker host
    #[error("{0} is not a SyncSpeaker host")]
    NotSyncSpeaker(String),
    /// The other computer runs an incompatible version of the app
    #[error("the host runs a different SyncSpeaker version (protocol v{0}); update both computers to the same version")]
    VersionMismatch(u8),
    /// The host refused us, e.g. because the session code is wrong
    #[error("{0}")]
    Rejected(String),
    #[error("connection lost during handshake: {0}")]
    Io(#[from] std::io::Error),
    #[error("protocol error: {0}")]
    Protocol(ProtocolError),
}

impl ConnectError {
    /// True if trying another address for the same host could still succeed.
    pub fn should_try_next_address(&self) -> bool {
        matches!(self, Self::Unreachable(_) | Self::NotSyncSpeaker(_) | Self::Io(_))
    }
}

/// A message from the host together with the local time it arrived
#[derive(Debug)]
pub struct Received {
    pub message: Message,
    /// `proto::now_ns()` taken as soon as the bytes came off the socket
    pub received_at_ns: u64,
}

/// An established connection to a host.
///
/// Dropping both channels closes the connection.
pub struct Connection {
    /// Messages from the host. Yields `None` once the host is gone.
    pub incoming: mpsc::Receiver<Received>,
    /// Messages to the host
    pub outgoing: mpsc::Sender<Message>,
    /// Stream parameters announced by the host
    pub stream: proto::StreamInfo,
    /// True when post-handshake traffic is authenticated and encrypted
    pub encrypted: bool,
}

/// Stream client that connects to a SyncSpeaker host
pub struct StreamClient {
    device_id: uuid::Uuid,
    device_name: String,
}

impl StreamClient {
    pub fn new(device_name: String) -> Self {
        Self {
            device_id: uuid::Uuid::new_v4(),
            device_name,
        }
    }

    pub fn device_id(&self) -> uuid::Uuid {
        self.device_id
    }

    /// Connect to a host, present the session code, and start receiving.
    pub async fn connect(
        &self,
        host: &str,
        port: u16,
        join_code: &str,
    ) -> Result<Connection, ConnectError> {
        info!("Connecting to {}:{}", host, port);
        self.connect_within(host, port, join_code, CONNECT_TIMEOUT).await
    }

    /// Try every address at once and join the first host that accepts the
    /// session code. Returns that host's address with the connection, or
    /// `None` if none of them is a host for this code.
    ///
    /// This is how a session is found on a network where discovery does not
    /// work: addresses with nothing listening fail fast, and a SyncSpeaker
    /// host with a different code turns the attempt away.
    pub async fn connect_first(
        self: &Arc<Self>,
        addresses: impl IntoIterator<Item = SocketAddr>,
        join_code: &str,
    ) -> Option<(SocketAddr, Connection)> {
        let mut waiting = addresses.into_iter();
        let mut attempts = JoinSet::new();
        let start = |attempts: &mut JoinSet<_>, address: SocketAddr| {
            let client = self.clone();
            let code = join_code.to_string();
            attempts.spawn(async move {
                client
                    .connect_within(&address.ip().to_string(), address.port(), &code, SCAN_CONNECT_TIMEOUT)
                    .await
                    .map(|connection| (address, connection))
            });
        };

        // Keep at most MAX_ATTEMPTS_IN_FLIGHT open; start the next as each ends.
        for address in waiting.by_ref().take(MAX_ATTEMPTS_IN_FLIGHT) {
            start(&mut attempts, address);
        }
        while let Some(finished) = attempts.join_next().await {
            if let Ok(Ok(joined)) = finished {
                // Dropping the set cancels the attempts still in flight.
                info!("Found the session at {}", joined.0);
                return Some(joined);
            }
            if let Some(address) = waiting.next() {
                start(&mut attempts, address);
            }
        }
        None
    }

    async fn connect_within(
        &self,
        host: &str,
        port: u16,
        join_code: &str,
        connect_timeout: Duration,
    ) -> Result<Connection, ConnectError> {
        let target = format!("{host}:{port}");

        let mut stream =
            match tokio::time::timeout(connect_timeout, TcpStream::connect((host, port))).await {
                Ok(Ok(stream)) => stream,
                Ok(Err(e)) => return Err(ConnectError::Unreachable(format!("{target} ({e})"))),
                Err(_) => return Err(ConnectError::Unreachable(format!("{target} (timed out)"))),
            };
        let _ = stream.set_nodelay(true);

        // The host speaks first. Wait for its banner before sending anything
        // about this computer, in case the address belongs to something else.
        match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_message(&mut stream)).await {
            Ok(Ok(Message::Welcome(welcome))) => {
                info!(
                    "Reached SyncSpeaker host: {} Hz, {} ch, {:?}",
                    welcome.sample_rate, welcome.channels, welcome.codec
                );
            }
            Ok(Err(ProtocolError::UnsupportedVersion(v))) => {
                return Err(ConnectError::VersionMismatch(v))
            }
            Ok(Ok(_)) | Ok(Err(_)) | Err(_) => return Err(ConnectError::NotSyncSpeaker(target)),
        }

        let hello = Message::Hello(proto::HelloMessage {
            device_id: self.device_id,
            device_name: self.device_name.clone(),
            platform: proto::Platform::current(),
            join_code: join_code.to_string(),
        });
        stream
            .write_all(&proto::encode(&hello).map_err(ConnectError::Protocol)?)
            .await?;

        let stream_info = match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_message(&mut stream))
            .await
        {
            Ok(Ok(Message::StreamInfo(info))) => info,
            Ok(Ok(Message::Error(e))) => return Err(ConnectError::Rejected(e.message)),
            Ok(Ok(other)) => {
                return Err(ConnectError::Protocol(ProtocolError::InvalidPayload(format!(
                    "unexpected {:?} during handshake",
                    other.msg_type()
                ))))
            }
            Ok(Err(ProtocolError::Io(e))) => return Err(ConnectError::Io(e)),
            Ok(Err(e)) => return Err(ConnectError::Protocol(e)),
            Err(_) => {
                return Err(ConnectError::Io(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "host did not answer",
                )))
            }
        };

        let encrypted = stream_info.encrypted;
        let (mut tx_cipher, rx_cipher) = if encrypted {
            let host_pub = match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_message(&mut stream)).await {
                Ok(Ok(Message::KeyExchange(key))) => key,
                Ok(Ok(other)) => {
                    return Err(ConnectError::Protocol(ProtocolError::InvalidPayload(format!(
                        "expected KeyExchange, got {:?}",
                        other.msg_type()
                    ))))
                }
                Ok(Err(ProtocolError::Io(e))) => return Err(ConnectError::Io(e)),
                Ok(Err(e)) => return Err(ConnectError::Protocol(e)),
                Err(_) => {
                    return Err(ConnectError::Io(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "host did not complete key exchange",
                    )))
                }
            };
            let client_kex = proto::KeyExchange::generate();
            stream
                .write_all(&proto::encode(&Message::KeyExchange(client_kex.public_bytes())).map_err(ConnectError::Protocol)?)
                .await?;
            let tx = client_kex.derive_cipher(host_pub, join_code, *b"C->H");
            let rx = client_kex.derive_cipher(host_pub, join_code, *b"H->C");
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };

        let (mut read_half, mut write_half) = stream.into_split();
        let (incoming_tx, incoming_rx) = mpsc::channel::<Received>(512);
        let (outgoing_tx, mut outgoing_rx) = mpsc::channel::<Message>(64);

        // Writer: ends (and closes our side) when the sender is dropped.
        tokio::spawn(async move {
            while let Some(msg) = outgoing_rx.recv().await {
                let encoded = match proto::encode(&msg) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        warn!("Could not encode outgoing message: {}", e);
                        continue;
                    }
                };
                let wire = match tx_cipher.as_mut() {
                    Some(cipher) => match cipher.encrypt(&encoded).and_then(|s| proto::encode(&Message::EncryptedFrame(s))) {
                        Ok(bytes) => bytes,
                        Err(e) => {
                            warn!("Could not encrypt outgoing message: {}", e);
                            continue;
                        }
                    },
                    None => encoded,
                };
                if write_half.write_all(&wire).await.is_err() {
                    break;
                }
            }
            let _ = write_half.shutdown().await;
        });

        // Reader: ends when the host goes away, stops answering, or the receiver is dropped.
        const READ_TIMEOUT: Duration = Duration::from_secs(15);
        tokio::spawn(async move {
            let mut frames = FrameReader::new();
            loop {
                tokio::select! {
                    _ = incoming_tx.closed() => return,
                    res = tokio::time::timeout(READ_TIMEOUT, frames.fill(&mut read_half)) => match res {
                        Ok(Ok(true)) => {}
                        Ok(Ok(false)) => {
                            info!("Host closed the connection");
                            return;
                        }
                        Ok(Err(e)) => {
                            warn!("Connection to host lost: {}", e);
                            return;
                        }
                        Err(_) => {
                            warn!("Connection to host timed out after {:?}", READ_TIMEOUT);
                            return;
                        }
                    },
                }

                let received_at_ns = proto::now_ns();
                loop {
                    match frames.next_message() {
                        Ok(Some(raw_message)) => {
                            let message = match (&rx_cipher, raw_message) {
                                (Some(cipher), Message::EncryptedFrame(sealed)) => {
                                    match cipher.decrypt(&sealed).and_then(|plain| proto::decode(&plain)) {
                                        Ok((inner, _)) => inner,
                                        Err(e) => {
                                            warn!("Failed to decrypt/decode frame from host: {}", e);
                                            return;
                                        }
                                    }
                                }
                                (Some(_), other) => {
                                    warn!("Rejected unencrypted {:?} on encrypted session", other.msg_type());
                                    return;
                                }
                                (None, msg) => msg,
                            };
                            let received = Received { message, received_at_ns };
                            if incoming_tx.send(received).await.is_err() {
                                return; // receiver dropped
                            }
                        }
                        Ok(None) => break, // need more bytes
                        Err(e) => {
                            // The byte stream cannot be re-synchronized after
                            // a framing error, so give up on the connection.
                            warn!("Protocol error from host: {}", e);
                            return;
                        }
                    }
                }
            }
        });

        Ok(Connection {
            incoming: incoming_rx,
            outgoing: outgoing_tx,
            stream: stream_info,
            encrypted,
        })
    }
}
