//! SyncSpeaker Binary Protocol
//!
//! Defines all message types for the SyncSpeaker wire protocol.
//! See docs/protocol.md for the full specification.

pub mod messages;
pub mod codec;
pub mod crypto;
pub mod error;

pub use messages::*;
pub use codec::*;
pub use crypto::*;
pub use error::*;

/// Protocol version
pub const PROTOCOL_VERSION: u8 = 3;

/// Magic bytes: "SS" (SyncSpeaker)
pub const MAGIC: [u8; 2] = [0x53, 0x53];

/// Maximum payload size (64 KiB)
pub const MAX_PAYLOAD_SIZE: u32 = 65536;

/// Header size in bytes
pub const HEADER_SIZE: usize = 8;

/// Default audio chunk duration in milliseconds
pub const CHUNK_DURATION_MS: u32 = 20;

/// Default sample rate
pub const DEFAULT_SAMPLE_RATE: u32 = 48000;

/// Default number of channels
pub const DEFAULT_CHANNELS: u16 = 2;

/// Frames per chunk at default settings (48000 * 20 / 1000)
pub const FRAMES_PER_CHUNK: usize = 960;

/// Samples per chunk (frames * channels)
pub const SAMPLES_PER_CHUNK: usize = FRAMES_PER_CHUNK * DEFAULT_CHANNELS as usize;

/// How far in the future (on the host clock) captured audio is scheduled to play.
/// This is the budget for network transit plus jitter buffering; every device,
/// including the host's own monitor output, plays a chunk this long after capture.
pub const PLAYOUT_DELAY_MS: u64 = 500;

/// Duration of one audio chunk in nanoseconds
pub const CHUNK_DURATION_NS: u64 = CHUNK_DURATION_MS as u64 * 1_000_000;

/// Current wall-clock time in nanoseconds since the Unix epoch.
///
/// Every timestamp on the wire (audio playback times, clock sync exchanges)
/// is read from this one clock so they can be compared with each other.
pub fn now_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}
