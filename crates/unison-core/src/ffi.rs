//! C-ABI FFI surface consumed by Swift (`UnisonCore.xcframework` on iOS)
//! and Kotlin/JNI (Android).

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::slice;

use syncspeaker_protocol::{QueueAddMusicMessage, QueueCommand, RemoteControlCommand};

use crate::dsp::EqSettings;
use crate::{DeviceCapabilities, UnisonCore};

fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

fn string_to_c(s: String) -> *mut c_char {
    CString::new(s).unwrap_or_else(|_| CString::new("{}").unwrap()).into_raw()
}

#[no_mangle]
pub extern "C" fn unison_core_new() -> *mut UnisonCore {
    match UnisonCore::new() {
        Ok(core) => Box::into_raw(Box::new(core)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `core` must be a valid pointer returned by `unison_core_new`, freed once.
#[no_mangle]
pub unsafe extern "C" fn unison_core_free(core: *mut UnisonCore) {
    if !core.is_null() {
        drop(Box::from_raw(core));
    }
}

/// # Safety
/// `s` must be a pointer returned by a `unison_core_*_json` function.
#[no_mangle]
pub unsafe extern "C" fn unison_core_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[no_mangle]
pub extern "C" fn unison_core_capabilities_json() -> *mut c_char {
    let json = serde_json::to_string(&DeviceCapabilities::current()).unwrap_or_else(|_| "{}".into());
    string_to_c(json)
}

/// # Safety
/// `core` and C-string pointers must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_connect_lan(
    core: *mut UnisonCore,
    join_input: *const c_char,
    device_name: *const c_char,
) {
    if let Some(c) = core.as_ref() {
        c.connect_lan_managed(cstr_to_string(join_input), cstr_to_string(device_name));
    }
}

/// # Safety
/// `core` and C-string pointers must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_connect_relay(
    core: *mut UnisonCore,
    relay_url: *const c_char,
    code: *const c_char,
    device_name: *const c_char,
) {
    if let Some(c) = core.as_ref() {
        c.connect_relay_managed(
            cstr_to_string(relay_url),
            cstr_to_string(code),
            cstr_to_string(device_name),
        );
    }
}

/// # Safety
/// `core` and C-string pointers must be valid. Returns room code JSON `{"code":"..."}` or `{"error":"..."}`.
#[no_mangle]
pub unsafe extern "C" fn unison_core_start_file_host(
    core: *mut UnisonCore,
    path: *const c_char,
    device_name: *const c_char,
    code: *const c_char,
    relay_url: *const c_char,
) -> *mut c_char {
    let Some(c) = core.as_ref() else {
        return string_to_c(r#"{"error":"core is null"}"#.into());
    };
    let opt_code = {
        let s = cstr_to_string(code);
        (!s.trim().is_empty()).then_some(s)
    };
    let opt_relay = {
        let s = cstr_to_string(relay_url);
        (!s.trim().is_empty()).then_some(s)
    };
    match c.start_file_host(
        cstr_to_string(path),
        cstr_to_string(device_name),
        opt_code,
        opt_relay,
    ) {
        Ok(room_code) => string_to_c(serde_json::json!({ "code": room_code }).to_string()),
        Err(e) => string_to_c(serde_json::json!({ "error": format!("{e:#}") }).to_string()),
    }
}

/// # Safety
/// `core` and C-string pointers must be valid. Returns room code JSON `{"code":"..."}` or `{"error":"..."}`.
#[no_mangle]
pub unsafe extern "C" fn unison_core_start_live_host(
    core: *mut UnisonCore,
    device_name: *const c_char,
    code: *const c_char,
    relay_url: *const c_char,
    default_title: *const c_char,
    default_source: *const c_char,
) -> *mut c_char {
    let Some(c) = core.as_ref() else {
        return string_to_c(r#"{"error":"core is null"}"#.into());
    };
    let opt_code = {
        let s = cstr_to_string(code);
        (!s.trim().is_empty()).then_some(s)
    };
    let opt_relay = {
        let s = cstr_to_string(relay_url);
        (!s.trim().is_empty()).then_some(s)
    };
    match c.start_live_host(
        cstr_to_string(device_name),
        opt_code,
        opt_relay,
        cstr_to_string(default_title),
        cstr_to_string(default_source),
    ) {
        Ok(room_code) => string_to_c(serde_json::json!({ "code": room_code }).to_string()),
        Err(e) => string_to_c(serde_json::json!({ "error": format!("{e:#}") }).to_string()),
    }
}

/// Push interleaved stereo 48 kHz `f32` PCM frames from ReplayKit / Android AudioPlaybackCapture.
///
/// # Safety
/// `samples` must point to at least `float_count` floats.
#[no_mangle]
pub unsafe extern "C" fn unison_core_push_host_audio(
    core: *mut UnisonCore,
    samples: *const f32,
    float_count: usize,
) -> bool {
    let (Some(c), false) = (core.as_ref(), samples.is_null()) else {
        return false;
    };
    let slice = slice::from_raw_parts(samples, float_count);
    c.push_host_audio(slice)
}

/// # Safety
/// `core` and `json` must be valid serialized `NowPlayingInfo`.
#[no_mangle]
pub unsafe extern "C" fn unison_core_set_host_now_playing(
    core: *mut UnisonCore,
    json: *const c_char,
) {
    if let Some(c) = core.as_ref() {
        if let Ok(info) = serde_json::from_str::<syncspeaker_protocol::NowPlayingInfo>(&cstr_to_string(json)) {
            c.set_host_now_playing(info);
        }
    }
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_disconnect(core: *mut UnisonCore) {
    if let Some(c) = core.as_ref() {
        c.disconnect();
    }
}

/// Pull interleaved stereo `f32` samples (length = `frame_count * 2`) into `out`.
///
/// # Safety
/// `out` must point to a writable buffer of at least `float_count` floats.
#[no_mangle]
pub unsafe extern "C" fn unison_core_pull_audio(
    core: *mut UnisonCore,
    out: *mut f32,
    float_count: usize,
) -> usize {
    let (Some(c), false) = (core.as_ref(), out.is_null()) else {
        return 0;
    };
    let slice = slice::from_raw_parts_mut(out, float_count);
    c.pull_audio(slice)
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_snapshot_json(core: *mut UnisonCore) -> *mut c_char {
    let Some(c) = core.as_ref() else {
        return string_to_c("{}".into());
    };
    let json = serde_json::to_string(&c.snapshot()).unwrap_or_else(|_| "{}".into());
    string_to_c(json)
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_discover_lan_json(
    core: *mut UnisonCore,
    timeout_ms: u64,
) -> *mut c_char {
    let Some(c) = core.as_ref() else {
        return string_to_c("[]".into());
    };
    let json = serde_json::to_string(&c.discover_lan(timeout_ms)).unwrap_or_else(|_| "[]".into());
    string_to_c(json)
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_set_volume(core: *mut UnisonCore, volume: f32) {
    if let Some(c) = core.as_ref() {
        c.set_volume(volume);
    }
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_set_muted(core: *mut UnisonCore, muted: bool) {
    if let Some(c) = core.as_ref() {
        c.set_muted(muted);
    }
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_set_trim_ms(core: *mut UnisonCore, trim_ms: i64) {
    if let Some(c) = core.as_ref() {
        c.set_trim_ms(trim_ms);
    }
}

/// # Safety
/// `core` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_set_output_latency_ms(core: *mut UnisonCore, ms: f32) {
    if let Some(c) = core.as_ref() {
        c.set_output_latency_ms(ms);
    }
}

/// # Safety
/// `core` and `eq_json` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_set_eq_json(core: *mut UnisonCore, eq_json: *const c_char) {
    if let Some(c) = core.as_ref() {
        if let Ok(settings) = serde_json::from_str::<EqSettings>(&cstr_to_string(eq_json)) {
            c.set_eq(settings);
        }
    }
}

/// # Safety
/// `core` and `action` must be valid ("play_pause" | "next" | "prev" | "seek").
#[no_mangle]
pub unsafe extern "C" fn unison_core_remote_control(
    core: *mut UnisonCore,
    action: *const c_char,
    position_ms: u64,
) -> bool {
    let Some(c) = core.as_ref() else {
        return false;
    };
    let cmd = match cstr_to_string(action).as_str() {
        "play_pause" => RemoteControlCommand::PlayPause,
        "next" => RemoteControlCommand::Next,
        "prev" => RemoteControlCommand::Prev,
        "seek" => RemoteControlCommand::Seek { position_ms },
        _ => return false,
    };
    c.send_remote_control(cmd)
}

/// # Safety
/// `core` and `json` must be valid serialized `QueueAddMusicMessage`.
#[no_mangle]
pub unsafe extern "C" fn unison_core_queue_add_music(
    core: *mut UnisonCore,
    json: *const c_char,
) -> bool {
    let Some(c) = core.as_ref() else {
        return false;
    };
    let Ok(msg) = serde_json::from_str::<QueueAddMusicMessage>(&cstr_to_string(json)) else {
        return false;
    };
    c.send_queue_add_music(msg)
}

/// # Safety
/// `core` and `action` must be valid ("next" | "prev" | "clear" | "jump").
#[no_mangle]
pub unsafe extern "C" fn unison_core_queue_action(
    core: *mut UnisonCore,
    action: *const c_char,
    id: *const c_char,
) -> bool {
    let Some(c) = core.as_ref() else {
        return false;
    };
    let cmd = match cstr_to_string(action).as_str() {
        "next" => QueueCommand::Next,
        "prev" => QueueCommand::Prev,
        "clear" => QueueCommand::Clear,
        "jump" => QueueCommand::Jump { id: cstr_to_string(id) },
        _ => return false,
    };
    c.send_queue_command(cmd)
}

/// # Safety
/// `core` and `id` must be valid.
#[no_mangle]
pub unsafe extern "C" fn unison_core_queue_remove(core: *mut UnisonCore, id: *const c_char) -> bool {
    let Some(c) = core.as_ref() else {
        return false;
    };
    c.send_queue_remove(cstr_to_string(id))
}

/// Pop the next pending remote host control or collaborative queue event as JSON (or empty string).
///
/// # Safety
/// `core` must be valid. Free returned string with `unison_core_string_free`.
#[no_mangle]
pub unsafe extern "C" fn unison_core_pop_host_event_json(core: *mut UnisonCore) -> *mut c_char {
    let Some(c) = core.as_ref() else {
        return string_to_c(String::new());
    };
    match c.pop_host_event() {
        Some(ev) => string_to_c(serde_json::to_string(&ev).unwrap_or_default()),
        None => string_to_c(String::new()),
    }
}
