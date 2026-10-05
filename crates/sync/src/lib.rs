//! SyncSpeaker Clock Synchronization Engine
//!
//! Implements NTP-style four-timestamp exchange with outlier rejection,
//! exponential moving average smoothing, and drift detection.

pub mod clock;

pub use clock::*;
