//! Capturing everything this computer plays: no microphone, no extra driver
//!
//! On macOS 14.2 and later a Core Audio *process tap* hands an app the mix
//! of what other apps are playing. SyncSpeaker taps every process except
//! itself, and asks for the tapped sound to be muted while it is being read:
//! the speakers then play only SyncSpeaker's delayed copy, in step with the
//! other computers, and its own playback never feeds back into the capture.
//! The tap belongs to the process, so if the app quits or crashes macOS
//! removes it and the computer's sound returns to normal by itself.
//!
//! The tap is wrapped in a private aggregate device that only this process
//! can see, and that device is opened like any other input by
//! [`AudioCapture`](crate::AudioCapture).
//!
//! The first time, macOS asks whether the app may record system audio
//! (Privacy & Security › Screen & System Audio Recording). Until that is
//! allowed the tap delivers silence.

use anyhow::Result;

/// Name of the private input device that carries the tapped sound
pub const SYSTEM_SOUND_DEVICE_NAME: &str = "SyncSpeaker System Audio";

/// Whether this computer can capture its own sound without a loopback driver
pub fn native_system_capture_supported() -> bool {
    imp::supported()
}

/// A running capture of everything this computer plays, except this app.
///
/// Open [`SystemAudioTap::device_name`] with
/// [`AudioCapture`](crate::AudioCapture) to read it. Dropping this stops the
/// tap and gives the computer its normal sound back.
pub struct SystemAudioTap {
    inner: imp::Tap,
}

impl SystemAudioTap {
    /// Start tapping. This app must already have started playing (so that
    /// macOS knows it and can leave it out of the tap).
    pub fn start() -> Result<Self> {
        Ok(Self { inner: imp::Tap::start(imp::Source::EverythingButThisApp)? })
    }

    /// Tap only this app's own playback (tests: needs no permission)
    #[cfg(all(test, target_os = "macos"))]
    fn start_on_this_app_only() -> Result<Self> {
        Ok(Self { inner: imp::Tap::start(imp::Source::OnlyThisApp)? })
    }

    /// Name of the input device to capture from
    pub fn device_name(&self) -> &str {
        SYSTEM_SOUND_DEVICE_NAME
    }

    /// Number of input streams the capture device has. Always 1 (the tap):
    /// checked when it is created, so no microphone can be mixed in.
    pub fn input_streams(&self) -> usize {
        self.inner.input_streams()
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;

    use anyhow::{bail, Context, Result};
    use coreaudio_sys as ca;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::AllocAnyThread;
    use objc2_core_audio::{CATapDescription, CATapMuteBehavior};
    use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
    use tracing::{info, warn};

    use super::SYSTEM_SOUND_DEVICE_NAME;
    use crate::macos_hal::{address, stream_count, string_property, u32_property};

    type CreateProcessTap = unsafe extern "C" fn(*const AnyObject, *mut u32) -> i32;
    type DestroyProcessTap = unsafe extern "C" fn(u32) -> i32;

    /// The tap functions, looked up at run time: they only exist on macOS
    /// 14.2 and later, and linking to them directly would stop the app from
    /// starting at all on older versions.
    fn tap_functions() -> Option<(CreateProcessTap, DestroyProcessTap)> {
        // SAFETY: dlsym only reads the symbol tables of loaded images. The
        // signatures match AudioHardwareTapping.h.
        unsafe {
            let create = libc::dlsym(libc::RTLD_DEFAULT, c"AudioHardwareCreateProcessTap".as_ptr());
            let destroy = libc::dlsym(libc::RTLD_DEFAULT, c"AudioHardwareDestroyProcessTap".as_ptr());
            if create.is_null() || destroy.is_null() {
                return None;
            }
            Some((
                std::mem::transmute::<*mut c_void, CreateProcessTap>(create),
                std::mem::transmute::<*mut c_void, DestroyProcessTap>(destroy),
            ))
        }
    }

    pub fn supported() -> bool {
        tap_functions().is_some() && AnyClass::get(c"CATapDescription").is_some()
    }

    /// This process's audio object, which the tap must leave out
    fn own_process_object() -> Option<u32> {
        let pid = std::process::id() as i32;
        let address = address(
            ca::kAudioHardwarePropertyTranslatePIDToProcessObject,
            ca::kAudioObjectPropertyScopeGlobal,
        );
        u32_property(ca::kAudioObjectSystemObject, &address, Some(&pid)).filter(|id| *id != 0)
    }

    /// Which sound the tap takes
    pub enum Source {
        /// Every app's sound except this one's: what the app shares
        EverythingButThisApp,
        /// Only this app's own playback (tests)
        #[cfg(test)]
        OnlyThisApp,
    }

    pub struct Tap {
        tap_id: u32,
        aggregate_id: u32,
        destroy_tap: DestroyProcessTap,
    }

    impl Tap {
        pub fn start(source: Source) -> Result<Self> {
            let (create_tap, destroy_tap) = tap_functions()
                .context("Capturing this computer's sound needs macOS 14.2 or later")?;

            // Leave this app's own playback out, or it would be captured and
            // played again, over and over.
            let me = own_process_object().context(
                "macOS does not know this app as a sound source yet; start playback before capture",
            )?;
            let me = NSArray::from_retained_slice(&[NSNumber::new_u32(me)]);

            // SAFETY: plain Objective-C calls on a freshly created object.
            let description = unsafe {
                let description = match source {
                    Source::EverythingButThisApp => {
                        CATapDescription::initStereoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &me)
                    }
                    #[cfg(test)]
                    Source::OnlyThisApp => {
                        CATapDescription::initStereoMixdownOfProcesses(CATapDescription::alloc(), &me)
                    }
                };
                description.setName(&NSString::from_str(SYSTEM_SOUND_DEVICE_NAME));
                description.setPrivate(true);
                // Silence the original while SyncSpeaker reads it: the
                // speakers then play only the copy that is in step with the
                // other computers.
                description.setMuteBehavior(CATapMuteBehavior::MutedWhenTapped);
                description
            };

            let mut tap_id = 0u32;
            // SAFETY: `description` is a valid CATapDescription; `tap_id`
            // receives the new tap's ID.
            let status = unsafe { create_tap(Retained::as_ptr(&description).cast(), &mut tap_id) };
            if status != 0 || tap_id == 0 {
                bail!("macOS refused to start capturing this computer's sound (error {status})");
            }

            // From here on, a failure must also remove the tap.
            let mut tap = Tap { tap_id, aggregate_id: 0, destroy_tap };

            // SAFETY: reading a property of a valid object.
            let tap_uid = unsafe { description.UUID().UUIDString() };
            let clock = clock_device_uid();
            let aggregate = aggregate_description(&tap_uid, clock.as_deref());
            let mut aggregate_id = 0u32;
            // SAFETY: an NSDictionary is a CFDictionary (toll-free bridged);
            // `aggregate_id` receives the new device's ID.
            let status = unsafe {
                ca::AudioHardwareCreateAggregateDevice(
                    Retained::as_ptr(&aggregate) as ca::CFDictionaryRef,
                    &mut aggregate_id,
                )
            };
            if status != 0 || aggregate_id == 0 {
                bail!("Could not set up capture of this computer's sound (error {status})");
            }
            tap.aggregate_id = aggregate_id;

            // The device must carry the tap and nothing else. Any other input
            // stream would be a real input, such as a microphone.
            let streams = tap.input_streams();
            if streams != 1 {
                bail!("The capture device has {streams} inputs instead of only the computer's sound");
            }

            info!("Capturing this computer's sound (tap {tap_id}, device {aggregate_id})");
            Ok(tap)
        }

        pub fn input_streams(&self) -> usize {
            stream_count(self.aggregate_id, ca::kAudioObjectPropertyScopeInput)
        }
    }

    impl Drop for Tap {
        fn drop(&mut self) {
            // SAFETY: both IDs were created by this process and are destroyed once.
            unsafe {
                if self.aggregate_id != 0 {
                    let status = ca::AudioHardwareDestroyAggregateDevice(self.aggregate_id);
                    if status != 0 {
                        warn!("Could not remove the capture device (error {status})");
                    }
                }
                let status = (self.destroy_tap)(self.tap_id);
                if status != 0 {
                    warn!("Could not stop capturing this computer's sound (error {status})");
                }
            }
            info!("Stopped capturing this computer's sound");
        }
    }

    /// The device that sets the pace of the capture: the current speakers,
    /// but only if they have no inputs. A headset used as the speakers would
    /// otherwise bring its microphone into the capture.
    fn clock_device_uid() -> Option<String> {
        let address = address(ca::kAudioHardwarePropertyDefaultOutputDevice, ca::kAudioObjectPropertyScopeGlobal);
        let output = u32_property(ca::kAudioObjectSystemObject, &address, None).filter(|id| *id != 0)?;
        if stream_count(output, ca::kAudioObjectPropertyScopeInput) > 0 {
            return None;
        }
        string_property(output, ca::kAudioDevicePropertyDeviceUID)
    }

    /// A private aggregate device made of the tap, clocked by `clock_uid`.
    fn aggregate_description(
        tap_uid: &NSString,
        clock_uid: Option<&str>,
    ) -> Retained<NSDictionary<NSString, AnyObject>> {
        let key = |k: &str| NSString::from_str(k);

        let tap_keys = [key("uid"), key("drift")];
        let drift = NSNumber::new_bool(true);
        let tap_values: [&AnyObject; 2] = [tap_uid, &drift];
        let tap = NSDictionary::from_slices(&[&*tap_keys[0], &*tap_keys[1]], &tap_values);
        let taps = NSArray::from_retained_slice(&[tap]);

        let uid = NSString::from_str(&format!("com.syncspeaker.system-audio.{tap_uid}"));
        let name = NSString::from_str(SYSTEM_SOUND_DEVICE_NAME);
        let yes = NSNumber::new_bool(true);
        let no = NSNumber::new_bool(false);

        let mut keys = vec![
            key("uid"),
            key("name"),
            key("private"),
            key("stacked"),
            key("tapautostart"),
            key("taps"),
        ];
        let mut values: Vec<&AnyObject> = vec![&uid, &name, &yes, &no, &yes, &taps];

        let clock_name;
        let subdevices;
        if let Some(clock) = clock_uid {
            clock_name = NSString::from_str(clock);
            let subdevice = NSDictionary::from_slices(&[&*key("uid")], &[&*clock_name]);
            subdevices = NSArray::from_retained_slice(&[subdevice]);
            keys.push(key("master"));
            values.push(&clock_name);
            keys.push(key("subdevices"));
            values.push(&subdevices);
        }

        let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
        NSDictionary::from_slices(&keys, &values)
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use anyhow::{bail, Result};

    pub fn supported() -> bool {
        false
    }

    pub enum Source {
        EverythingButThisApp,
    }

    pub struct Tap;

    impl Tap {
        pub fn start(_source: Source) -> Result<Self> {
            bail!("Capturing this computer's sound without a loopback device is only supported on macOS for now")
        }

        pub fn input_streams(&self) -> usize {
            0
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::{list_input_devices, AudioCapture, AudioConfig, AudioPlayer, CaptureStats};
    use std::time::Duration;

    /// Proves the tapped sound really reaches the capture, without needing
    /// the system-audio permission: the tap takes only this test's own tone,
    /// and mutes it while doing so, so nothing is heard.
    #[test]
    #[ignore = "uses this Mac's sound output for two seconds"]
    fn a_tapped_tone_arrives_in_the_capture() {
        let mut player = AudioPlayer::new(AudioConfig::default());
        player.start().expect("plays");
        {
            // 1.5 s of a quiet 440 Hz tone, 48 kHz stereo
            let ring = player.buffer();
            let mut ring = ring.lock().unwrap();
            for i in 0..72_000 {
                let s = 0.05 * (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin();
                ring.push_back(s);
                ring.push_back(s);
            }
        }

        let tap = SystemAudioTap::start_on_this_app_only().expect("tap starts");
        assert_eq!(tap.input_streams(), 1);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut capture = AudioCapture::new(tap.device_name().to_string(), 500_000_000, tx);
        capture.start().expect("capture starts");
        let stats = capture.stats();

        std::thread::sleep(Duration::from_millis(1200));
        let mut packets = Vec::new();
        while let Ok(p) = rx.try_recv() {
            packets.push(p);
        }
        let peak = packets
            .iter()
            .flat_map(|p| p.samples.iter())
            .fold(0.0f32, |m, s| m.max(s.abs()));
        println!("captured {} packets, peak {peak:.4}", packets.len());
        assert!(!packets.is_empty());
        assert!(peak > 0.02 && peak < 0.08, "tone of amplitude 0.05 came out as peak {peak}");
        assert!(stats.last_signal_ns().is_some());
    }

    #[test]
    fn this_mac_supports_capturing_its_own_sound() {
        // Every Mac this is developed and tested on runs macOS 14.2 or later.
        assert!(native_system_capture_supported());
    }

    /// Taps this Mac's sound for about two seconds. While it runs, other
    /// apps' sound is muted (that is the point); a quiet test tone is played
    /// to see whether it reaches the capture.
    /// `cargo test -p syncspeaker-audio -- --ignored system_tap --nocapture`
    #[test]
    #[ignore = "captures this Mac's sound for two seconds; may ask for permission"]
    fn system_sound_is_captured_through_a_tap_and_cleaned_up() {
        // The app always starts playback before capture; macOS only knows a
        // process as a sound source once it has done that.
        let mut player = AudioPlayer::new(AudioConfig::default());
        player.start().expect("plays silence");

        let tap = SystemAudioTap::start().expect("tap starts");
        assert_eq!(tap.input_streams(), 1, "the capture device must carry only the tap");
        assert!(
            list_input_devices().iter().any(|d| d == tap.device_name()),
            "the capture device is visible to this app: {:?}",
            list_input_devices()
        );

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut capture = AudioCapture::new(tap.device_name().to_string(), 500_000_000, tx);
        capture.start().expect("capture starts");
        let stats: std::sync::Arc<CaptureStats> = capture.stats();

        // A quiet tone from another process, which the tap should pick up.
        let tone = std::env::temp_dir().join(format!("syncspeaker-tone-{}.aiff", std::process::id()));
        let made = std::process::Command::new("say")
            .args(["-o"])
            .arg(&tone)
            .arg("test")
            .status()
            .is_ok_and(|s| s.success());
        let mut afplay = made.then(|| {
            std::process::Command::new("afplay")
                .args(["-v", "0.05"])
                .arg(&tone)
                .spawn()
                .ok()
        }).flatten();

        std::thread::sleep(Duration::from_millis(2000));
        if let Some(child) = afplay.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_file(&tone);

        let mut packets = 0;
        while rx.try_recv().is_ok() {
            packets += 1;
        }
        println!(
            "captured {packets} packets, peak level {:.4}, sound heard: {}",
            stats.level(),
            stats.last_signal_ns().is_some()
        );
        assert!(packets > 50, "only {packets} packets in two seconds");

        drop(capture);
        drop(tap);
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            !list_input_devices().iter().any(|d| d == SYSTEM_SOUND_DEVICE_NAME),
            "the capture device is gone once the tap stops"
        );
    }
}
