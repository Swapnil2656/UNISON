//! Cross-platform adapter traits defining the boundary between Unison's
//! shared Rust core and each OS shell (macOS, Windows, Linux, iOS, Android).

use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use syncspeaker_protocol::{NowPlayingInfo, RemoteControlCommand};

/// Capabilities advertised by a platform shell for adaptive UI & codec negotiation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub platform: String,
    pub can_host_system_audio: bool,
    pub can_host_files: bool,
    pub supports_opus: bool,
    pub supports_remote_control: bool,
    pub supports_lan_mdns: bool,
    pub supports_background_audio: bool,
    pub default_output_latency_ms: f32,
}

impl DeviceCapabilities {
    /// Detect baseline capabilities for the current compilation target.
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                platform: "macos".into(),
                can_host_system_audio: true,
                can_host_files: true,
                supports_opus: true,
                supports_remote_control: true,
                supports_lan_mdns: true,
                supports_background_audio: true,
                default_output_latency_ms: 12.0,
            }
        }
        #[cfg(target_os = "windows")]
        {
            Self {
                platform: "windows".into(),
                can_host_system_audio: true,
                can_host_files: true,
                supports_opus: false,
                supports_remote_control: true,
                supports_lan_mdns: true,
                supports_background_audio: true,
                default_output_latency_ms: 40.0,
            }
        }
        #[cfg(target_os = "linux")]
        {
            Self {
                platform: "linux".into(),
                can_host_system_audio: true,
                can_host_files: true,
                supports_opus: false,
                supports_remote_control: true,
                supports_lan_mdns: true,
                supports_background_audio: true,
                default_output_latency_ms: 30.0,
            }
        }
        #[cfg(target_os = "ios")]
        {
            Self {
                platform: "ios".into(),
                can_host_system_audio: false,
                can_host_files: true,
                supports_opus: false,
                supports_remote_control: true,
                supports_lan_mdns: true,
                supports_background_audio: true,
                default_output_latency_ms: 20.0,
            }
        }
        #[cfg(target_os = "android")]
        {
            Self {
                platform: "android".into(),
                can_host_system_audio: true,
                can_host_files: true,
                supports_opus: false,
                supports_remote_control: true,
                supports_lan_mdns: true,
                supports_background_audio: true,
                default_output_latency_ms: 45.0,
            }
        }
    }
}

/// Event emitted when the OS switches active audio output hardware (e.g., AirPods).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteEvent {
    pub route_name: String,
    pub is_bluetooth: bool,
    pub estimated_latency_ms: f32,
}

/// Host audio capture provider implemented per OS.
pub trait AudioCaptureProvider: Send + Sync {
    fn list_sources(&self) -> Vec<String>;
    fn silences_local_output(&self) -> bool;
}

/// Speaker audio output provider implemented per OS.
pub trait AudioOutputProvider: Send + Sync {
    fn list_outputs(&self) -> Vec<String>;
    fn reported_latency_ms(&self) -> f32;
}

/// OS media metadata & transport control adapter.
pub trait MediaMetadataProvider: Send + Sync {
    fn current_now_playing(&self, has_live_signal: bool) -> Option<NowPlayingInfo>;
    fn send_command(&self, cmd: RemoteControlCommand) -> Result<()>;
}

/// Cross-platform app storage and secret store (Keychain / Keystore / Credential Manager).
pub trait AppStorageProvider: Send + Sync {
    fn data_dir(&self) -> PathBuf;
    fn get_secret(&self, key: &str) -> Option<String>;
    fn set_secret(&self, key: &str, value: &str) -> Result<()>;
}

/// Background audio session lifecycle (critical on iOS & Android).
pub trait BackgroundLifecycle: Send + Sync {
    fn begin_audio_session(&self) -> Result<()>;
    fn end_audio_session(&self);
    fn update_os_now_playing(&self, info: Option<&NowPlayingInfo>);
}
