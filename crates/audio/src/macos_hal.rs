//! Small helpers for reading and writing Core Audio (HAL) properties on macOS.

use std::ffi::{c_void, CStr};
use std::mem::size_of;
use std::ptr::null;

use anyhow::{bail, Context, Result};
use coreaudio_sys::*;

pub(crate) fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Size in bytes of a property's value, or `None` if it has no such property
pub(crate) fn property_size(object: AudioObjectID, address: &AudioObjectPropertyAddress) -> Option<u32> {
    let mut size = 0u32;
    // SAFETY: `address` and `size` are valid for the duration of the call.
    let status = unsafe { AudioObjectGetPropertyDataSize(object, address, 0, null(), &mut size) };
    (status == 0).then_some(size)
}

/// Read a property that holds a single `u32`-sized value, such as an object ID
pub(crate) fn u32_property(
    object: AudioObjectID,
    address: &AudioObjectPropertyAddress,
    qualifier: Option<&i32>,
) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let (qualifier_size, qualifier_ptr) = match qualifier {
        Some(q) => (size_of::<i32>() as u32, q as *const i32 as *const c_void),
        None => (0, null()),
    };
    // SAFETY: `value` has room for the 4 bytes this property holds, and the
    // qualifier, if any, points at a live i32 of the size passed.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            address,
            qualifier_size,
            qualifier_ptr,
            &mut size,
            &mut value as *mut u32 as *mut c_void,
        )
    };
    (status == 0).then_some(value)
}

pub(crate) fn all_devices() -> Result<Vec<AudioDeviceID>> {
    let address = address(kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal);
    let mut size = property_size(kAudioObjectSystemObject, &address).context("Could not list audio devices")?;

    let mut devices = vec![0 as AudioDeviceID; size as usize / size_of::<AudioDeviceID>()];
    // SAFETY: `devices` has room for `size` bytes, which is what is passed.
    let status = unsafe {
        AudioObjectGetPropertyData(
            kAudioObjectSystemObject,
            &address,
            0,
            null(),
            &mut size,
            devices.as_mut_ptr() as *mut c_void,
        )
    };
    if status != 0 {
        bail!("Could not list audio devices (error {status})");
    }
    devices.truncate(size as usize / size_of::<AudioDeviceID>());
    Ok(devices)
}

/// Read a property that holds a CFString
pub(crate) fn string_property(object: AudioObjectID, selector: u32) -> Option<String> {
    let address = address(selector, kAudioObjectPropertyScopeGlobal);
    let mut value: CFStringRef = null();
    let mut size = size_of::<CFStringRef>() as u32;
    // SAFETY: the property is a single CFStringRef, which `value` has room for.
    let status = unsafe {
        AudioObjectGetPropertyData(object, &address, 0, null(), &mut size, &mut value as *mut _ as *mut c_void)
    };
    if status != 0 || value.is_null() {
        return None;
    }

    // SAFETY: `value` is a valid CFString that we own (these properties hand
    // over a reference) and release below; the buffer is as large as
    // CoreFoundation says the UTF-8 form can be.
    unsafe {
        let capacity = CFStringGetMaximumSizeForEncoding(CFStringGetLength(value), kCFStringEncodingUTF8) + 1;
        let mut buffer = vec![0u8; capacity as usize];
        let ok = CFStringGetCString(value, buffer.as_mut_ptr() as *mut _, capacity, kCFStringEncodingUTF8);
        CFRelease(value as CFTypeRef);
        if ok == 0 {
            return None;
        }
        Some(CStr::from_bytes_until_nul(&buffer).ok()?.to_string_lossy().into_owned())
    }
}

pub(crate) fn device_name(device: AudioDeviceID) -> Option<String> {
    string_property(device, kAudioDevicePropertyDeviceNameCFString)
}

/// Number of streams a device has in the given scope (input or output)
pub(crate) fn stream_count(device: AudioDeviceID, scope: u32) -> usize {
    let address = address(kAudioDevicePropertyStreams, scope);
    property_size(device, &address).map_or(0, |size| size as usize / size_of::<AudioStreamID>())
}

/// True if the device can play sound (has at least one output stream)
pub(crate) fn has_output(device: AudioDeviceID) -> bool {
    stream_count(device, kAudioObjectPropertyScopeOutput) > 0
}
