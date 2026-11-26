//! SyncSpeaker Audio Engine
//!
//! Handles WAV decoding, PCM chunking, audio output via cpal,
//! live capture, jitter buffering, and playback scheduling.

pub mod decoder;
pub mod player;
pub mod buffer;
pub mod chunker;
pub mod capture;
pub mod scheduler;
pub mod mixer;
pub mod file_stream;
pub mod system_output;
pub mod system_tap;
pub mod pulse;
#[cfg(target_os = "macos")]
mod macos_hal;

pub use decoder::*;
pub use player::*;
pub use buffer::*;
pub use chunker::*;
pub use capture::*;
pub use scheduler::*;
pub use mixer::*;
pub use file_stream::*;
pub use system_output::*;
pub use system_tap::*;
