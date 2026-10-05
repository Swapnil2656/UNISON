//! SyncSpeaker Binary Protocol
//!
//! Defines all message types for the SyncSpeaker wire protocol.
//! See docs/protocol.md for the full specification.

pub mod messages;
pub mod codec;
pub mod error;

pub use messages::*;
pub use codec::*;
pub use error::*;

/// Protocol version
pub const PROTOCOL_VERSION: u8 = 1;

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
