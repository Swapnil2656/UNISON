//! Output device metadata, including Bluetooth detection across platforms.
//!
//! On macOS, transport type is read directly from Core Audio
//! (`kAudioDevicePropertyTransportType`). On other operating systems, a name
//! heuristic is used until native platform probes are added.

use serde::Serialize;

/// How an output device is connected to this computer
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceTransport {
    BuiltIn,
    Bluetooth,
    Usb,
    AirPlay,
    Hdmi,
    Virtual,
    Other,
}

/// Output device name with transport classification for UI switching
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutputDeviceDetails {
    pub name: String,
    pub transport: DeviceTransport,
    pub is_bluetooth: bool,
    pub is_default: bool,
    /// Typical added wireless buffering hint (e.g. ~150 ms for Bluetooth A2DP)
    pub suggested_delay_ms: Option<f32>,
}

/// List all output devices with transport classification (Bluetooth, Built-in, etc.)
pub fn list_output_device_details() -> Vec<OutputDeviceDetails> {
    let default_name = crate::default_output_device_name();
    crate::list_output_devices()
        .into_iter()
        .map(|name| {
            let transport = detect_transport(&name);
            let is_bluetooth = transport == DeviceTransport::Bluetooth;
            let is_default = default_name.as_deref() == Some(name.as_str());
            let suggested_delay_ms = if is_bluetooth {
                Some(150.0)
            } else if transport == DeviceTransport::AirPlay {
                Some(200.0)
            } else {
                None
            };
            OutputDeviceDetails {
                name,
                transport,
                is_bluetooth,
                is_default,
                suggested_delay_ms,
            }
        })
        .collect()
}

pub fn detect_transport(name: &str) -> DeviceTransport {
    #[cfg(target_os = "macos")]
    {
        if let Some(t) = macos::transport_for_device(name) {
            return t;
        }
    }
    heuristic_transport(name)
}

/// Cross-platform fallback name heuristic for Bluetooth / virtual / built-in devices
pub fn heuristic_transport(name: &str) -> DeviceTransport {
    let lower = name.to_lowercase();
    if lower.contains("blackhole")
        || lower.contains("soundflower")
        || lower.contains("loopback")
        || lower.contains("vb-cable")
        || lower.contains("cable ")
        || lower.contains("virtual")
        || lower.contains("unison")
        || lower.contains("syncspeaker")
    {
        DeviceTransport::Virtual
    } else if lower.contains("airplay") || lower.contains("apple tv") || lower.contains("homepod") {
        DeviceTransport::AirPlay
    } else if lower.contains("bluetooth")
        || lower.contains("airpods")
        || lower.contains("beats")
        || lower.contains("bose")
        || lower.contains("jbl")
        || lower.contains("sony wh-")
        || lower.contains("sony wf-")
        || lower.contains("soundcore")
        || lower.contains("marshall")
        || lower.contains("buds")
        || lower.contains("bt ")
    {
        DeviceTransport::Bluetooth
    } else if lower.contains("hdmi") || lower.contains("displayport") {
        DeviceTransport::Hdmi
    } else if lower.contains("usb") {
        DeviceTransport::Usb
    } else if lower.contains("built-in") || lower.contains("macbook") || lower.contains("internal") {
        DeviceTransport::BuiltIn
    } else {
        DeviceTransport::Other
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use coreaudio_sys::*;

    use super::DeviceTransport;
    use crate::macos_hal::{address, all_devices, device_name, has_output, u32_property};

    const BT_CLASSIC: u32 = u32::from_be_bytes(*b"blue");
    const BT_LE: u32 = u32::from_be_bytes(*b"blea");
    const BUILT_IN: u32 = u32::from_be_bytes(*b"bltn");
    const USB: u32 = u32::from_be_bytes(*b"usb ");
    const AIRPLAY: u32 = u32::from_be_bytes(*b"airp");
    const HDMI: u32 = u32::from_be_bytes(*b"hdmi");
    const DISPLAY_PORT: u32 = u32::from_be_bytes(*b"dprt");
    const VIRTUAL: u32 = u32::from_be_bytes(*b"virt");
    const AGGREGATE: u32 = u32::from_be_bytes(*b"grup");

    pub fn transport_for_device(wanted_name: &str) -> Option<DeviceTransport> {
        let device = all_devices()
            .ok()?
            .into_iter()
            .find(|d| has_output(*d) && device_name(*d).as_deref() == Some(wanted_name))?;
        let addr = address(kAudioDevicePropertyTransportType, kAudioObjectPropertyScopeGlobal);
        let code = u32_property(device, &addr, None)?;
        Some(match code {
            BT_CLASSIC | BT_LE => DeviceTransport::Bluetooth,
            BUILT_IN => DeviceTransport::BuiltIn,
            USB => DeviceTransport::Usb,
            AIRPLAY => DeviceTransport::AirPlay,
            HDMI | DISPLAY_PORT => DeviceTransport::Hdmi,
            VIRTUAL | AGGREGATE => DeviceTransport::Virtual,
            _ => super::heuristic_transport(wanted_name),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heuristic_classifies_common_devices() {
        assert_eq!(heuristic_transport("AirPods Pro"), DeviceTransport::Bluetooth);
        assert_eq!(heuristic_transport("JBL Charge 5"), DeviceTransport::Bluetooth);
        assert_eq!(heuristic_transport("BlackHole 2ch"), DeviceTransport::Virtual);
        assert_eq!(heuristic_transport("MacBook Pro Speakers"), DeviceTransport::BuiltIn);
        assert_eq!(heuristic_transport("LG HDMI Display"), DeviceTransport::Hdmi);
        assert_eq!(heuristic_transport("Scarlett USB"), DeviceTransport::Usb);
        assert_eq!(heuristic_transport("Living Room HomePod"), DeviceTransport::AirPlay);
    }
}
