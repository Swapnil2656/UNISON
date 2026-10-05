//! SyncSpeaker mDNS/Bonjour Discovery
//!
//! Advertises and discovers SyncSpeaker services on the local network.

use anyhow::Result;
use tracing::{info, warn};
use serde::{Deserialize, Serialize};

/// Service type for mDNS advertisement
pub const SERVICE_TYPE: &str = "_syncspeaker._tcp.local.";

/// Discovered host information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredHost {
    pub name: String,
    pub address: String,
    pub port: u16,
    pub protocol_version: u8,
}

/// Placeholder for mDNS service advertiser (Phase 7)
pub struct ServiceAdvertiser {
    name: String,
    port: u16,
}

impl ServiceAdvertiser {
    pub fn new(name: String, port: u16) -> Self {
        Self { name, port }
    }

    /// Start advertising the service
    pub fn start(&self) -> Result<()> {
        info!(
            "mDNS: Advertising '{}' on port {} as {}",
            self.name, self.port, SERVICE_TYPE
        );
        // TODO: Implement with mdns-sd in Phase 7
        Ok(())
    }

    /// Stop advertising
    pub fn stop(&self) {
        info!("mDNS: Stopped advertising '{}'", self.name);
    }
}

/// Placeholder for mDNS service browser (Phase 7)
pub struct ServiceBrowser;

impl ServiceBrowser {
    pub fn new() -> Self {
        Self
    }

    /// Start browsing for SyncSpeaker services
    pub fn start(&self) -> Result<()> {
        info!("mDNS: Browsing for {} services", SERVICE_TYPE);
        // TODO: Implement with mdns-sd in Phase 7
        Ok(())
    }
}

impl Default for ServiceBrowser {
    fn default() -> Self {
        Self::new()
    }
}
