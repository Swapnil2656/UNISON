//! Protocol message types
//!
//! All message structures for the SyncSpeaker binary protocol.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Message type identifiers
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MessageType {
    Hello = 0x01,
    Welcome = 0x02,
    SyncRequest = 0x03,
    SyncResponse = 0x04,
    StreamInfo = 0x10,
    AudioData = 0x11,
    Play = 0x20,
    Pause = 0x21,
    Stop = 0x22,
    Seek = 0x23,
    Volume = 0x24,
    Heartbeat = 0x30,
    Disconnect = 0x31,
    Error = 0xFF,
}

impl MessageType {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(Self::Hello),
            0x02 => Some(Self::Welcome),
            0x03 => Some(Self::SyncRequest),
            0x04 => Some(Self::SyncResponse),
            0x10 => Some(Self::StreamInfo),
            0x11 => Some(Self::AudioData),
            0x20 => Some(Self::Play),
            0x21 => Some(Self::Pause),
            0x22 => Some(Self::Stop),
            0x23 => Some(Self::Seek),
            0x24 => Some(Self::Volume),
            0x30 => Some(Self::Heartbeat),
            0x31 => Some(Self::Disconnect),
            0xFF => Some(Self::Error),
            _ => None,
        }
    }
}

/// Platform identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Platform {
    MacOS = 0x01,
    Windows = 0x02,
    Linux = 0x03,
}

impl Platform {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(Self::MacOS),
            0x02 => Some(Self::Windows),
            0x03 => Some(Self::Linux),
            _ => None,
        }
    }

    /// Detect the current platform at compile time
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        { Self::MacOS }
        #[cfg(target_os = "windows")]
        { Self::Windows }
        #[cfg(target_os = "linux")]
        { Self::Linux }
    }
}

/// Audio codec identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Codec {
    PcmF32 = 0x01,
    Opus = 0x02,
}

impl Codec {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(Self::PcmF32),
            0x02 => Some(Self::Opus),
            _ => None,
        }
    }
}

/// Message header (8 bytes)
#[derive(Debug, Clone)]
pub struct Header {
    pub magic: [u8; 2],
    pub version: u8,
    pub msg_type: MessageType,
    pub payload_length: u32,
}

/// Client introduction, sent after the host's `Welcome` banner
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloMessage {
    pub device_id: Uuid,
    pub device_name: String,
    pub platform: Platform,
    /// Session code the user typed. The host rejects the connection if it
    /// does not match the code of the session it is hosting.
    pub join_code: String,
}

/// Host banner, sent as soon as a client connects
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WelcomeMessage {
    pub session_id: Uuid,
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: Codec,
}

/// Clock synchronization request (sent by client)
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SyncRequest {
    /// Client send timestamp (nanoseconds, monotonic)
    pub client_send_time: u64,
}

/// Clock synchronization response (sent by host)
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SyncResponse {
    /// Original client send timestamp
    pub client_send_time: u64,
    /// Host receive timestamp
    pub host_recv_time: u64,
    /// Host send timestamp
    pub host_send_time: u64,
}

/// Stream information (sent before audio data begins)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamInfo {
    pub stream_id: u32,
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: Codec,
    pub chunk_duration_ms: u32,
    pub total_frames: Option<u64>,
    /// Display name of the host computer. Absent from hosts that predate it.
    #[serde(default)]
    pub host_name: Option<String>,
}

/// A single timestamped audio chunk
#[derive(Debug, Clone)]
pub struct AudioPacket {
    /// Stream identifier
    pub stream_id: u32,
    /// Monotonically increasing sequence number
    pub sequence: u32,
    /// Playback timestamp in nanoseconds on the host's monotonic clock
    pub timestamp: u64,
    /// PCM audio samples (interleaved, f32)
    pub samples: Vec<f32>,
}

/// Volume control
#[derive(Debug, Clone, Copy)]
pub struct VolumeMessage {
    /// Volume level 0.0 to 1.0
    pub volume: f32,
}

/// Seek to position
#[derive(Debug, Clone, Copy)]
pub struct SeekMessage {
    /// Position in nanoseconds on the host timeline
    pub position: u64,
}

/// Heartbeat keepalive
#[derive(Debug, Clone, Copy)]
pub struct HeartbeatMessage {
    /// Current timestamp in nanoseconds
    pub timestamp: u64,
}

/// Error notification
#[derive(Debug, Clone)]
pub struct ErrorMessage {
    pub code: u8,
    pub message: String,
}

/// Error codes
pub mod error_codes {
    pub const VERSION_MISMATCH: u8 = 0x01;
    pub const UNSUPPORTED_CODEC: u8 = 0x02;
    pub const STREAM_NOT_FOUND: u8 = 0x03;
    pub const INTERNAL_ERROR: u8 = 0x04;
    pub const INVALID_CODE: u8 = 0x05;
}

/// All possible protocol messages
#[derive(Debug, Clone)]
pub enum Message {
    Hello(HelloMessage),
    Welcome(WelcomeMessage),
    SyncRequest(SyncRequest),
    SyncResponse(SyncResponse),
    StreamInfo(StreamInfo),
    AudioData(AudioPacket),
    Play,
    Pause,
    Stop,
    Seek(SeekMessage),
    Volume(VolumeMessage),
    Heartbeat(HeartbeatMessage),
    Disconnect,
    Error(ErrorMessage),
}

impl Message {
    pub fn msg_type(&self) -> MessageType {
        match self {
            Message::Hello(_) => MessageType::Hello,
            Message::Welcome(_) => MessageType::Welcome,
            Message::SyncRequest(_) => MessageType::SyncRequest,
            Message::SyncResponse(_) => MessageType::SyncResponse,
            Message::StreamInfo(_) => MessageType::StreamInfo,
            Message::AudioData(_) => MessageType::AudioData,
            Message::Play => MessageType::Play,
            Message::Pause => MessageType::Pause,
            Message::Stop => MessageType::Stop,
            Message::Seek(_) => MessageType::Seek,
            Message::Volume(_) => MessageType::Volume,
            Message::Heartbeat(_) => MessageType::Heartbeat,
            Message::Disconnect => MessageType::Disconnect,
            Message::Error(_) => MessageType::Error,
        }
    }
}
