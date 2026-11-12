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
pub mod system_output;

pub use decoder::*;
pub use player::*;
pub use buffer::*;
pub use chunker::*;
pub use capture::*;
pub use scheduler::*;
pub use system_output::*;
