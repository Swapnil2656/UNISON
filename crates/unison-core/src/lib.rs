//! Cross-platform Unison core library.
//!
//! Reuses the approved pure-Rust `protocol`, `sync`, `network`, `discovery`,
//! and `relay` crates and exposes a clean C-ABI facade (`include/unison_core.h`)
//! for native SwiftUI (iOS), Kotlin/Compose (Android), and desktop hosts.

pub mod dsp;
pub mod engine;
pub mod ffi;
pub mod traits;

pub use engine::{CoreSnapshot, DiscoveredRoom, UnisonCore};
pub use traits::DeviceCapabilities;
