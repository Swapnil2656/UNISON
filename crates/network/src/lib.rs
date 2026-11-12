//! SyncSpeaker Networking
//!
//! TCP server for hosting audio streams and TCP client for receiving them.
//! All messages are framed using the protocol codec.
//!
//! Handshake (protocol v2):
//!
//! 1. host → client: `Welcome` (sent immediately on accept, so a client can
//!    tell it reached a SyncSpeaker host before it sends anything)
//! 2. client → host: `Hello` carrying the session code
//! 3. host → client: `StreamInfo` if the code matches, otherwise `Error`

pub mod client;
pub mod server;

pub use client::*;
pub use server::*;

use std::time::Duration;

use syncspeaker_protocol::{self as proto, Message, ProtocolError};
use tokio::io::{AsyncRead, AsyncReadExt};

/// Default port for the SyncSpeaker service
pub const DEFAULT_PORT: u16 = 4953; // "SS" in ASCII added together, roughly

/// How long either side waits for the other during the handshake
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// Read exactly one framed message from a stream.
pub(crate) async fn read_message<R: AsyncRead + Unpin>(
    stream: &mut R,
) -> Result<Message, ProtocolError> {
    let mut frame = vec![0u8; proto::HEADER_SIZE];
    stream.read_exact(&mut frame).await?;

    if frame[..2] != proto::MAGIC {
        return Err(ProtocolError::InvalidMagic);
    }
    // Check the declared length before allocating anything for it.
    let payload_len = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
    if payload_len > proto::MAX_PAYLOAD_SIZE {
        return Err(ProtocolError::PayloadTooLarge {
            size: payload_len,
            max: proto::MAX_PAYLOAD_SIZE,
        });
    }

    frame.resize(proto::HEADER_SIZE + payload_len as usize, 0);
    stream.read_exact(&mut frame[proto::HEADER_SIZE..]).await?;

    let (message, _) = proto::decode(&frame)?;
    Ok(message)
}

/// Accumulates bytes from a stream and yields complete messages.
pub(crate) struct FrameReader {
    pending: Vec<u8>,
    chunk: Vec<u8>,
}

impl FrameReader {
    pub(crate) fn new() -> Self {
        Self {
            pending: Vec::new(),
            chunk: vec![0u8; 64 * 1024],
        }
    }

    /// Take the next complete message out of the bytes received so far.
    pub(crate) fn next_message(&mut self) -> Result<Option<Message>, ProtocolError> {
        if self.pending.len() < proto::HEADER_SIZE {
            return Ok(None);
        }
        match proto::decode(&self.pending) {
            Ok((message, consumed)) => {
                self.pending.drain(..consumed);
                Ok(Some(message))
            }
            Err(ProtocolError::IncompleteMessage { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Read more bytes from the stream. Returns `false` once the peer has
    /// closed the connection. Safe to use as a `tokio::select!` branch.
    pub(crate) async fn fill<R: AsyncRead + Unpin>(
        &mut self,
        stream: &mut R,
    ) -> std::io::Result<bool> {
        let n = stream.read(&mut self.chunk).await?;
        self.pending.extend_from_slice(&self.chunk[..n]);
        Ok(n > 0)
    }
}
