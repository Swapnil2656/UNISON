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
    AudioOpus = 0x12,
    Play = 0x20,
    Pause = 0x21,
    Stop = 0x22,
    Seek = 0x23,
    Volume = 0x24,
    SpeakerSettings = 0x25,
    TestTone = 0x26,
    SpeakerReport = 0x27,
    Heartbeat = 0x30,
    Disconnect = 0x31,
    QueueState = 0x40,
    QueueRemove = 0x41,
    QueueMove = 0x42,
    QueueAction = 0x43,
    TrackUploadStart = 0x44,
    TrackUploadChunk = 0x45,
    TrackUploadEnd = 0x46,
    TrackUploadError = 0x47,
    QueueAddMusic = 0x48,
    NowPlaying = 0x49,
    RemoteControl = 0x4A,
    KeyExchange = 0x50,
    EncryptedFrame = 0x51,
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
            0x12 => Some(Self::AudioOpus),
            0x20 => Some(Self::Play),
            0x21 => Some(Self::Pause),
            0x22 => Some(Self::Stop),
            0x23 => Some(Self::Seek),
            0x24 => Some(Self::Volume),
            0x25 => Some(Self::SpeakerSettings),
            0x26 => Some(Self::TestTone),
            0x27 => Some(Self::SpeakerReport),
            0x30 => Some(Self::Heartbeat),
            0x31 => Some(Self::Disconnect),
            0x40 => Some(Self::QueueState),
            0x41 => Some(Self::QueueRemove),
            0x42 => Some(Self::QueueMove),
            0x43 => Some(Self::QueueAction),
            0x44 => Some(Self::TrackUploadStart),
            0x45 => Some(Self::TrackUploadChunk),
            0x46 => Some(Self::TrackUploadEnd),
            0x47 => Some(Self::TrackUploadError),
            0x48 => Some(Self::QueueAddMusic),
            0x49 => Some(Self::NowPlaying),
            0x4A => Some(Self::RemoteControl),
            0x50 => Some(Self::KeyExchange),
            0x51 => Some(Self::EncryptedFrame),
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
    IOS = 0x04,
    Android = 0x05,
}

impl Platform {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(Self::MacOS),
            0x02 => Some(Self::Windows),
            0x03 => Some(Self::Linux),
            0x04 => Some(Self::IOS),
            0x05 => Some(Self::Android),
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
        #[cfg(target_os = "ios")]
        { Self::IOS }
        #[cfg(target_os = "android")]
        { Self::Android }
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
    /// True when post-handshake traffic is encrypted with X25519 + ChaCha20-Poly1305.
    #[serde(default)]
    pub encrypted: bool,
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

/// A single timestamped Opus-compressed audio chunk
#[derive(Debug, Clone, PartialEq)]
pub struct OpusPacket {
    pub stream_id: u32,
    pub sequence: u32,
    pub timestamp: u64,
    pub data: Vec<u8>,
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

/// Which part of the stereo stream a speaker plays
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ChannelMode {
    /// Left and right as they are
    #[default]
    Stereo = 0,
    /// The left channel on both outputs (a dedicated left speaker)
    Left = 1,
    /// The right channel on both outputs (a dedicated right speaker)
    Right = 2,
    /// (L + R) / 2 on both outputs (a centre or fill speaker)
    Mono = 3,
}

impl ChannelMode {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Stereo),
            1 => Some(Self::Left),
            2 => Some(Self::Right),
            3 => Some(Self::Mono),
            _ => None,
        }
    }
}

/// How one speaker plays the stream, set by the host (host → speaker)
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpeakerSettings {
    /// Gain, 0.0 to 1.0
    pub volume: f32,
    /// Silenced, by its own mute or because another speaker is soloed
    pub muted: bool,
    pub channel_mode: ChannelMode,
    /// Plays this much later (negative: earlier), in milliseconds, to make
    /// up for the speaker's distance from the listener
    pub delay_ms: f32,
    /// Waveform flipped (s = -s)
    pub phase_inverted: bool,
    /// -1.0 (left only) to +1.0 (right only)
    pub balance: f32,
}

impl Default for SpeakerSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            channel_mode: ChannelMode::Stereo,
            delay_ms: 0.0,
            phase_inverted: false,
            balance: 0.0,
        }
    }
}

/// Play a sine tone so the speaker can be found in the room (host → speaker)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestTone {
    pub frequency_hz: f32,
    pub duration_ms: u32,
}

/// How a speaker is doing, sent to the host about once a second
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SpeakerReport {
    /// Enough clock measurements to play on schedule
    pub synced: bool,
    /// Host clock minus speaker clock
    pub clock_offset_ms: f32,
    pub rtt_ms: f32,
    pub drift_ms_per_s: f32,
    /// Audio waiting in the jitter buffer
    pub buffer_ms: f32,
    /// Time from handing audio to the sound card until it is heard, as the
    /// sound card reports it; negative if unknown
    pub output_latency_ms: f32,
    pub packets_received: u64,
    pub packets_dropped: u64,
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

/// One track in the collaborative session queue
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueItem {
    pub id: String,
    pub title: String,
    pub file_name: String,
    pub duration_ms: u64,
    pub added_by: String,
    pub added_by_id: Uuid,
    /// Origin label: "host", "upload", "music_app", etc.
    #[serde(default)]
    pub source: String,
}

/// Full queue state broadcast by the host to all connected participants
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct QueueSnapshot {
    pub items: Vec<QueueItem>,
    pub current_id: Option<String>,
}

/// Add a streaming track (Spotify, Apple Music, YouTube Music, or link) from
/// a room guest to the host's collaborative queue. Playback runs only on the host.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueAddMusicMessage {
    pub title: String,
    pub artist: Option<String>,
    pub source: String,
    pub uri: String,
    pub duration_ms: u64,
}

/// Host's currently playing track metadata broadcast to every listener so
/// their PlayerBar, banner artwork, ambient glow, and wave ribbon stay in sync.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NowPlayingInfo {
    pub title: String,
    #[serde(default)]
    pub artist: Option<String>,
    /// "spotify" | "apple_music" | "youtube_music" | "file" | ""
    #[serde(default)]
    pub source: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// HTTPS artwork URL (preferred, ~60 B) or small data URL (<= 45 KiB).
    #[serde(default)]
    pub artwork_url: Option<String>,
}

/// Remote playback control sent from a listening guest to the host so guests
/// can play/pause, skip, or seek regardless of whether the host is playing a
/// file, Spotify, Apple Music, or embedded YouTube Music.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum RemoteControlCommand {
    PlayPause,
    Next,
    Prev,
    Seek { position_ms: u64 },
}

/// Remove a track from the collaborative queue
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueRemoveMessage {
    pub id: String,
}

/// Reorder a track inside the collaborative queue
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueMoveMessage {
    pub from_index: usize,
    pub to_index: usize,
}

/// Playback navigation action on the collaborative queue
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum QueueCommand {
    Next,
    Prev,
    Jump { id: String },
    Clear,
}

/// Begin uploading a local audio file from a participant to the host queue
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackUploadStart {
    pub upload_id: String,
    pub file_name: String,
    pub title: Option<String>,
    pub size_bytes: u64,
}

/// Raw bytes chunk belonging to an active track upload
#[derive(Debug, Clone, PartialEq)]
pub struct TrackUploadChunk {
    pub upload_id: String,
    pub data: Vec<u8>,
}

/// Finish an active track upload so the host validates and queues it
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackUploadEnd {
    pub upload_id: String,
}

/// Host reply when a client track upload fails validation or exceeds limits
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackUploadError {
    pub upload_id: String,
    pub reason: String,
}

/// Error codes
pub mod error_codes {
    pub const VERSION_MISMATCH: u8 = 0x01;
    pub const UNSUPPORTED_CODEC: u8 = 0x02;
    pub const STREAM_NOT_FOUND: u8 = 0x03;
    pub const INTERNAL_ERROR: u8 = 0x04;
    pub const INVALID_CODE: u8 = 0x05;
    /// The host removed this speaker from the session
    pub const REMOVED: u8 = 0x06;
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
    AudioOpus(OpusPacket),
    Play,
    Pause,
    Stop,
    Seek(SeekMessage),
    Volume(VolumeMessage),
    SpeakerSettings(SpeakerSettings),
    TestTone(TestTone),
    SpeakerReport(SpeakerReport),
    Heartbeat(HeartbeatMessage),
    Disconnect,
    QueueState(QueueSnapshot),
    QueueAddMusic(QueueAddMusicMessage),
    NowPlaying(NowPlayingInfo),
    RemoteControl(RemoteControlCommand),
    QueueRemove(QueueRemoveMessage),
    QueueMove(QueueMoveMessage),
    QueueAction(QueueCommand),
    TrackUploadStart(TrackUploadStart),
    TrackUploadChunk(TrackUploadChunk),
    TrackUploadEnd(TrackUploadEnd),
    TrackUploadError(TrackUploadError),
    KeyExchange([u8; 32]),
    EncryptedFrame(Vec<u8>),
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
            Message::AudioOpus(_) => MessageType::AudioOpus,
            Message::Play => MessageType::Play,
            Message::Pause => MessageType::Pause,
            Message::Stop => MessageType::Stop,
            Message::Seek(_) => MessageType::Seek,
            Message::Volume(_) => MessageType::Volume,
            Message::SpeakerSettings(_) => MessageType::SpeakerSettings,
            Message::TestTone(_) => MessageType::TestTone,
            Message::SpeakerReport(_) => MessageType::SpeakerReport,
            Message::Heartbeat(_) => MessageType::Heartbeat,
            Message::Disconnect => MessageType::Disconnect,
            Message::QueueState(_) => MessageType::QueueState,
            Message::QueueAddMusic(_) => MessageType::QueueAddMusic,
            Message::NowPlaying(_) => MessageType::NowPlaying,
            Message::RemoteControl(_) => MessageType::RemoteControl,
            Message::QueueRemove(_) => MessageType::QueueRemove,
            Message::QueueMove(_) => MessageType::QueueMove,
            Message::QueueAction(_) => MessageType::QueueAction,
            Message::TrackUploadStart(_) => MessageType::TrackUploadStart,
            Message::TrackUploadChunk(_) => MessageType::TrackUploadChunk,
            Message::TrackUploadEnd(_) => MessageType::TrackUploadEnd,
            Message::TrackUploadError(_) => MessageType::TrackUploadError,
            Message::KeyExchange(_) => MessageType::KeyExchange,
            Message::EncryptedFrame(_) => MessageType::EncryptedFrame,
            Message::Error(_) => MessageType::Error,
        }
    }
}
