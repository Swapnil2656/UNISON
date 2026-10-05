//! SyncSpeaker Networking
//!
//! TCP server for hosting audio streams and TCP client for receiving them.
//! All messages are framed using the protocol codec.

pub mod server;
pub mod client;

pub use server::*;
pub use client::*;

/// Default port for the SyncSpeaker service
pub const DEFAULT_PORT: u16 = 4953; // "SS" in ASCII added together, roughly
