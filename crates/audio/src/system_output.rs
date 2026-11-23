//! The system's sound output device
//!
//! To share everything a computer plays, its sound output has to point at a
//! loopback device (BlackHole) instead of the speakers. This module lets the
//! app make that switch, and undo it, so the user does not have to go to the
//! system's sound settings.

use anyhow::Result;

/// Make `device_name` the system's default sound output: where every other
/// app's sound goes from now on.
pub fn set_system_output_device(device_name: &str) -> Result<()> {
    imp::set_default_output(device_name)
}

/// Whether this platform lets the app change the system's sound output
pub fn can_set_system_output_device() -> bool {
    cfg!(target_os = "macos")
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::null;

    use anyhow::{bail, Context, Result};
    use coreaudio_sys::*;

    use crate::macos_hal::{address, all_devices, device_name, has_output};

    pub fn set_default_output(device_name_wanted: &str) -> Result<()> {
        let device = all_devices()?
            .into_iter()
            .find(|d| has_output(*d) && device_name(*d).as_deref() == Some(device_name_wanted))
            .with_context(|| format!("There is no sound output device called '{device_name_wanted}'"))?;

        let address = address(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal);
        // SAFETY: the property is a single AudioDeviceID, which is what is passed.
        let status = unsafe {
            AudioObjectSetPropertyData(
                kAudioObjectSystemObject,
                &address,
                0,
                null(),
                size_of::<AudioDeviceID>() as u32,
                &device as *const _ as *const c_void,
            )
        };
        if status != 0 {
            bail!("macOS refused to switch the sound output to '{device_name_wanted}' (error {status})");
        }
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use anyhow::{bail, Result};

    pub fn set_default_output(_device_name: &str) -> Result<()> {
        bail!("Changing the system's sound output is only supported on macOS for now")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn other_systems_say_so_instead_of_pretending() {
        assert!(!can_set_system_output_device());
        let error = set_system_output_device("Speakers").unwrap_err();
        assert!(format!("{error:#}").contains("only supported on macOS"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn unknown_device_is_refused_without_changing_anything() {
        let before = crate::default_output_device_name();
        let error = set_system_output_device("No Such Device 12345").unwrap_err();
        assert!(format!("{error:#}").contains("No Such Device 12345"));
        assert_eq!(crate::default_output_device_name(), before);
    }

    /// Changes this machine's sound output for a moment, then puts it back.
    /// `cargo test -p syncspeaker-audio -- --ignored system_output`
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "briefly changes this machine's sound output device"]
    fn system_output_can_be_switched_and_switched_back() {
        let Some(original) = crate::default_output_device_name() else {
            eprintln!("skipped: no default output device");
            return;
        };
        let Some(other) = crate::list_output_devices()
            .into_iter()
            .find(|d| d.to_lowercase().contains("blackhole") && *d != original)
        else {
            eprintln!("skipped: no loopback output device to switch to");
            return;
        };

        // Put the original back even if an assertion below fails.
        struct Restore(String);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = set_system_output_device(&self.0);
            }
        }
        let restore = Restore(original.clone());

        set_system_output_device(&other).expect("switches");
        assert_eq!(crate::default_output_device_name().as_deref(), Some(other.as_str()));

        drop(restore);
        assert_eq!(crate::default_output_device_name().as_deref(), Some(original.as_str()));
    }
}
