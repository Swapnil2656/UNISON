//! SyncSpeaker session discovery
//!
//! A host advertises its session on the local network over mDNS/Bonjour,
//! tagged with a short numeric session code. A client that is given the same
//! code browses for it and gets back the host's address and port, so nobody
//! has to type an IP address.

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use mdns_sd::{IfKind, ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

/// Service type for mDNS advertisement
pub const SERVICE_TYPE: &str = "_syncspeaker._tcp.local.";

/// TXT record key carrying the session code
const TXT_CODE: &str = "code";
/// TXT record key carrying the host's display name
const TXT_NAME: &str = "name";
/// TXT record key carrying the wire protocol version
const TXT_VERSION: &str = "ver";

/// Generated codes are five digits and always a valid, unprivileged TCP port,
/// so the same code can be requested as the public port of an internet relay.
const CODE_MIN: u32 = 10_000;
const CODE_MAX: u32 = 65_535;

/// Generate a random five-digit session code.
pub fn generate_code() -> String {
    let bytes = *uuid::Uuid::new_v4().as_bytes();
    let random = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    (CODE_MIN + random % (CODE_MAX - CODE_MIN + 1)).to_string()
}

/// Clean up a code typed by a person: spaces and dashes are ignored.
/// Returns `None` unless what is left is 4 to 8 digits.
pub fn normalize_code(input: &str) -> Option<String> {
    let code: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    let valid = (4..=8).contains(&code.len()) && code.chars().all(|c| c.is_ascii_digit());
    valid.then_some(code)
}

/// The code as a TCP port, if it can be used as one on a public relay.
pub fn code_as_port(code: &str) -> Option<u16> {
    code.parse::<u16>().ok().filter(|port| *port >= 1024)
}

/// What a person typed into the "join" box
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinTarget {
    /// Just the session code: find the host automatically
    Code(String),
    /// `CODE@HOST` or `CODE@HOST:PORT`: skip discovery and connect directly
    Direct {
        code: String,
        host: String,
        port: Option<u16>,
    },
}

impl JoinTarget {
    pub fn code(&self) -> &str {
        match self {
            Self::Code(code) | Self::Direct { code, .. } => code,
        }
    }
}

/// Interpret what was typed into the "join" box.
pub fn parse_join_input(input: &str) -> Result<JoinTarget, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter the session code shown on the host computer.".into());
    }

    let Some((code_part, address)) = input.split_once('@') else {
        return normalize_code(input).map(JoinTarget::Code).ok_or_else(|| {
            "A session code is 4 to 8 digits, as shown on the host computer. \
             To connect by address instead, type CODE@IP (for example 48213@192.168.1.20)."
                .to_string()
        });
    };

    let code = normalize_code(code_part)
        .ok_or_else(|| "The part before @ must be the session code (4 to 8 digits).".to_string())?;
    let address = address.trim();

    // "host:port", but not a bare IPv6 address (which has several colons).
    let (host, port) = match address.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => {
            let port = port
                .parse::<u16>()
                .map_err(|_| format!("'{port}' is not a valid port number."))?;
            (host, Some(port))
        }
        _ => (address, None),
    };
    if host.is_empty() {
        return Err("Type the host's address after the @ (for example 48213@192.168.1.20).".into());
    }

    Ok(JoinTarget::Direct {
        code,
        host: host.to_string(),
        port,
    })
}

/// A host found on the local network
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredHost {
    /// Display name of the host computer
    pub name: String,
    /// IPv4 addresses to try, most likely to work first
    pub addresses: Vec<Ipv4Addr>,
    pub port: u16,
    pub code: String,
    pub protocol_version: Option<u8>,
}

/// Start an mDNS daemon that only uses IPv4.
///
/// The host listens on IPv4, so IPv6 answers would be of no use. Leaving
/// IPv6 on also makes the daemon try every IPv6-only interface the system
/// has (such as `nan0`/`awdl0` on a Mac), which fails and logs an error
/// each time it sends.
fn new_daemon() -> Result<ServiceDaemon> {
    let daemon = ServiceDaemon::new().context("Failed to start mDNS")?;
    daemon
        .disable_interface(IfKind::IPv6)
        .context("Failed to configure mDNS")?;
    Ok(daemon)
}

/// Stop a daemon and wait for it to confirm, so it does not log an error
/// about having nobody to report to.
fn shut_down(daemon: &ServiceDaemon) {
    if let Ok(done) = daemon.shutdown() {
        let _ = done.recv_timeout(Duration::from_millis(500));
    }
}

/// Advertises a hosted session on the local network until dropped.
pub struct ServiceAdvertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl ServiceAdvertiser {
    /// Start advertising a session with the given code on `port`.
    pub fn start(code: &str, device_name: &str, port: u16, protocol_version: u8) -> Result<Self> {
        let daemon = new_daemon()?;

        let instance_name = format!("SyncSpeaker-{code}");
        let host_name = format!("syncspeaker-{code}.local.");
        let version = protocol_version.to_string();
        let properties = [
            (TXT_CODE, code),
            (TXT_NAME, device_name),
            (TXT_VERSION, version.as_str()),
        ];

        // No addresses given: the daemon fills in (and keeps up to date) the
        // addresses of every network interface on this machine.
        let service = ServiceInfo::new(
            SERVICE_TYPE,
            &instance_name,
            &host_name,
            "",
            port,
            &properties[..],
        )
        .context("Invalid mDNS service description")?
        .enable_addr_auto();

        let fullname = service.get_fullname().to_string();
        daemon
            .register(service)
            .context("Failed to advertise the session on the local network")?;

        info!("mDNS: advertising session {} on port {}", code, port);
        Ok(Self { daemon, fullname })
    }
}

impl Drop for ServiceAdvertiser {
    fn drop(&mut self) {
        // Send a goodbye so other devices forget the session straight away.
        if let Ok(done) = self.daemon.unregister(&self.fullname) {
            let _ = done.recv_timeout(Duration::from_millis(500));
        }
        shut_down(&self.daemon);
        info!("mDNS: stopped advertising {}", self.fullname);
    }
}

/// Look for a host advertising `code` on the local network.
///
/// Blocks for up to `timeout`. Returns `Ok(None)` if no such host answered.
pub fn find_host(code: &str, timeout: Duration) -> Result<Option<DiscoveredHost>> {
    let daemon = new_daemon()?;
    let events = daemon
        .browse(SERVICE_TYPE)
        .context("Failed to browse the local network")?;

    let deadline = Instant::now() + timeout;
    let mut found = None;

    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match events.recv_timeout(remaining) {
            Ok(ServiceEvent::ServiceResolved(service)) => {
                let service_code = service.get_property_val_str(TXT_CODE).unwrap_or_default();
                debug!(
                    "mDNS: saw {} (code {})",
                    service.get_fullname(),
                    service_code
                );
                if service_code != code {
                    continue;
                }

                let addresses = rank_addresses(service.get_addresses().iter().copied());
                if addresses.is_empty() {
                    warn!("mDNS: host for code {} has no IPv4 address yet", code);
                    continue;
                }

                found = Some(DiscoveredHost {
                    name: service
                        .get_property_val_str(TXT_NAME)
                        .unwrap_or("SyncSpeaker host")
                        .to_string(),
                    addresses,
                    port: service.get_port(),
                    code: code.to_string(),
                    protocol_version: service
                        .get_property_val_str(TXT_VERSION)
                        .and_then(|v| v.parse().ok()),
                });
                break;
            }
            Ok(_) => {}
            Err(_) => break, // timed out, or the daemon went away
        }
    }

    let _ = daemon.stop_browse(SERVICE_TYPE);
    shut_down(&daemon);
    Ok(found)
}

/// Largest number of addresses `lan_scan_targets` returns per network
const SCAN_LIMIT_PER_NETWORK: u32 = 254;

/// Addresses on this computer's local networks where a host could be.
///
/// This is the fallback for networks where mDNS does not get through
/// (multicast filtered by the router, or blocked by a firewall on this
/// computer): the caller tries a plain TCP connection to each address.
/// Only private networks are listed, and at most the 254 addresses around
/// this computer's own address on each. This computer's own address is
/// included, so a session hosted by another copy of the app on the same
/// machine is found too.
pub fn lan_scan_targets() -> Vec<Ipv4Addr> {
    let mut targets = Vec::new();

    for interface in if_addrs::get_if_addrs().unwrap_or_default() {
        if let if_addrs::IfAddr::V4(v4) = interface.addr {
            targets.extend(scan_range(v4.ip, v4.netmask));
        }
    }

    targets.sort();
    targets.dedup();
    targets
}

/// The host addresses of the private network `ip`/`netmask`, or of the /24
/// around `ip` if the network is larger than that. Empty for anything that
/// is not an ordinary private LAN address.
fn scan_range(ip: Ipv4Addr, netmask: Ipv4Addr) -> Vec<Ipv4Addr> {
    if !ip.is_private() {
        return Vec::new();
    }

    // Never look further than the /24 this computer is in.
    let mask = u32::from(netmask) | 0xFFFF_FF00;
    let network = u32::from(ip) & mask;
    let broadcast = network | !mask;
    if broadcast - network < 2 {
        return Vec::new(); // point-to-point link: no other hosts
    }

    (network + 1..broadcast)
        .take(SCAN_LIMIT_PER_NETWORK as usize)
        .map(Ipv4Addr::from)
        .collect()
}

/// Every SyncSpeaker session that answers on the local network within
/// `timeout`, calling `found` for each as soon as it answers.
pub fn browse_sessions(timeout: Duration, mut found: impl FnMut(&DiscoveredHost)) -> Result<Vec<DiscoveredHost>> {
    let daemon = new_daemon()?;
    let events = daemon
        .browse(SERVICE_TYPE)
        .context("Failed to browse the local network")?;

    let deadline = Instant::now() + timeout;
    let mut sessions: Vec<DiscoveredHost> = Vec::new();
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match events.recv_timeout(remaining) {
            Ok(ServiceEvent::ServiceResolved(service)) => {
                let Some(code) = service.get_property_val_str(TXT_CODE).and_then(normalize_code) else {
                    continue;
                };
                let addresses = rank_addresses(service.get_addresses().iter().copied());
                if addresses.is_empty() || sessions.iter().any(|s| s.code == code) {
                    continue;
                }
                let host = DiscoveredHost {
                    name: service
                        .get_property_val_str(TXT_NAME)
                        .unwrap_or("SyncSpeaker host")
                        .to_string(),
                    addresses,
                    port: service.get_port(),
                    code,
                    protocol_version: service.get_property_val_str(TXT_VERSION).and_then(|v| v.parse().ok()),
                };
                found(&host);
                sessions.push(host);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }

    let _ = daemon.stop_browse(SERVICE_TYPE);
    shut_down(&daemon);
    Ok(sessions)
}

/// Keep IPv4 addresses only (the host listens on IPv4) and put the ones most
/// likely to be reachable first: ordinary private LAN addresses, then
/// anything else, then self-assigned link-local addresses.
fn rank_addresses(addresses: impl Iterator<Item = IpAddr>) -> Vec<Ipv4Addr> {
    let mut v4: Vec<Ipv4Addr> = addresses
        .filter_map(|addr| match addr {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4),
            _ => None,
        })
        .collect();
    v4.sort_by_key(|addr| {
        let rank = if addr.is_private() {
            0
        } else if addr.is_link_local() {
            2
        } else {
            1
        };
        (rank, *addr)
    });
    v4.dedup();
    v4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_are_five_digit_ports() {
        for _ in 0..1000 {
            let code = generate_code();
            assert_eq!(code.len(), 5, "{code}");
            assert_eq!(normalize_code(&code).as_deref(), Some(code.as_str()));
            assert!(code_as_port(&code).is_some(), "{code}");
        }
    }

    #[test]
    fn normalize_accepts_spaces_and_dashes() {
        assert_eq!(normalize_code(" 48 213 ").as_deref(), Some("48213"));
        assert_eq!(normalize_code("482-13").as_deref(), Some("48213"));
        assert_eq!(normalize_code("0042").as_deref(), Some("0042"));
    }

    #[test]
    fn normalize_rejects_bad_codes() {
        assert_eq!(normalize_code(""), None);
        assert_eq!(normalize_code("123"), None);
        assert_eq!(normalize_code("123456789"), None);
        assert_eq!(normalize_code("12a45"), None);
        assert_eq!(normalize_code("192.168.1.5"), None);
    }

    #[test]
    fn only_port_sized_codes_work_on_a_relay() {
        assert_eq!(code_as_port("48213"), Some(48213));
        assert_eq!(code_as_port("0042"), None); // privileged port
        assert_eq!(code_as_port("99999"), None); // not a port
    }

    #[test]
    fn join_input_code_only() {
        assert_eq!(parse_join_input(" 48213 "), Ok(JoinTarget::Code("48213".into())));
        assert_eq!(parse_join_input("48 213"), Ok(JoinTarget::Code("48213".into())));
    }

    #[test]
    fn join_input_code_at_address() {
        assert_eq!(
            parse_join_input("48213@192.168.1.20"),
            Ok(JoinTarget::Direct { code: "48213".into(), host: "192.168.1.20".into(), port: None })
        );
        assert_eq!(
            parse_join_input("48213 @ studio-mac.local:5000"),
            Ok(JoinTarget::Direct { code: "48213".into(), host: "studio-mac.local".into(), port: Some(5000) })
        );
        assert_eq!(
            parse_join_input("48213@fe80::1").unwrap(),
            JoinTarget::Direct { code: "48213".into(), host: "fe80::1".into(), port: None }
        );
    }

    #[test]
    fn join_input_rejects_what_cannot_work() {
        assert!(parse_join_input("").is_err());
        assert!(parse_join_input("   ").is_err());
        assert!(parse_join_input("192.168.1.20").is_err()); // an address without a code
        assert!(parse_join_input("hello").is_err());
        assert!(parse_join_input("48213@").is_err());
        assert!(parse_join_input("@192.168.1.20").is_err());
        assert!(parse_join_input("48213@192.168.1.20:notaport").is_err());
        assert!(parse_join_input("48213@192.168.1.20:99999").is_err());
    }

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn scan_covers_every_host_address_of_a_home_network() {
        let range = scan_range(ip("192.168.31.157"), ip("255.255.255.0"));
        assert_eq!(range.len(), 254);
        assert_eq!(range.first(), Some(&ip("192.168.31.1")));
        assert_eq!(range.last(), Some(&ip("192.168.31.254")));
        assert!(range.contains(&ip("192.168.31.100")));
        assert!(range.contains(&ip("192.168.31.157"))); // itself: another copy of the app may host
        assert!(!range.contains(&ip("192.168.31.0"))); // network address
        assert!(!range.contains(&ip("192.168.31.255"))); // broadcast address
    }

    #[test]
    fn scan_of_a_large_network_stays_within_the_nearest_254_addresses() {
        // A /16 has 65534 hosts; only the /24 around this computer is tried.
        let range = scan_range(ip("10.20.30.40"), ip("255.255.0.0"));
        assert_eq!(range.len(), 254);
        assert!(range.iter().all(|a| a.octets()[..3] == [10, 20, 30]));
    }

    #[test]
    fn scan_of_a_small_network_stays_inside_it() {
        // A /28 at 192.168.1.16 has hosts .17 to .30.
        let range = scan_range(ip("192.168.1.20"), ip("255.255.255.240"));
        assert_eq!(range.len(), 14);
        assert_eq!(range.first(), Some(&ip("192.168.1.17")));
        assert_eq!(range.last(), Some(&ip("192.168.1.30")));
    }

    #[test]
    fn scan_ignores_networks_that_are_not_a_private_lan() {
        assert!(scan_range(ip("127.0.0.1"), ip("255.0.0.0")).is_empty()); // loopback
        assert!(scan_range(ip("169.254.10.5"), ip("255.255.0.0")).is_empty()); // self-assigned
        assert!(scan_range(ip("8.8.8.8"), ip("255.255.255.0")).is_empty()); // public
        assert!(scan_range(ip("100.64.0.7"), ip("255.192.0.0")).is_empty()); // carrier/VPN range
        assert!(scan_range(ip("192.168.1.1"), ip("255.255.255.254")).is_empty()); // point-to-point
    }

    #[test]
    fn scan_targets_on_this_machine_are_private_and_unique() {
        let targets = lan_scan_targets();
        assert!(targets.iter().all(|t| t.is_private()));
        let mut unique = targets.clone();
        unique.dedup();
        assert_eq!(unique.len(), targets.len());
    }

    #[test]
    fn addresses_are_ranked_lan_first() {
        let ranked = rank_addresses(
            [
                "169.254.10.1",
                "fe80::1",
                "100.64.0.7",
                "192.168.1.20",
                "127.0.0.1",
                "10.0.0.4",
            ]
            .iter()
            .map(|a| a.parse::<IpAddr>().unwrap()),
        );
        let ranked: Vec<String> = ranked.iter().map(|a| a.to_string()).collect();
        assert_eq!(
            ranked,
            ["10.0.0.4", "192.168.1.20", "100.64.0.7", "169.254.10.1"]
        );
    }
}
