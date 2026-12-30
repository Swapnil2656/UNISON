//! Integration with local music apps (Spotify & Apple Music on macOS).
//!
//! Streaming services protect audio with DRM, so third-party apps cannot rip
//! track files directly into the queue. What works cleanly and legally is:
//! - Reading what is currently playing (title, artist, album, position, state)
//! - Controlling playback (play/pause, next, previous)
//! - Streaming the music app's audio output across Unison via system
//!   sound capture (or per-app capture on macOS 14.2+).

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use syncspeaker_protocol::NowPlayingInfo;
use tauri::{AppHandle, Emitter};

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static LATEST_APP_NOW_PLAYING: OnceLock<Mutex<Option<NowPlayingInfo>>> = OnceLock::new();
static LATEST_YT_NOW_PLAYING: OnceLock<Mutex<Option<NowPlayingInfo>>> = OnceLock::new();
static LATEST_EXT_NOW_PLAYING: OnceLock<Mutex<Option<NowPlayingInfo>>> = OnceLock::new();
static EXT_LAST_PROBE: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();
static EXT_PROBE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

fn app_np_slot() -> &'static Mutex<Option<NowPlayingInfo>> {
    LATEST_APP_NOW_PLAYING.get_or_init(|| Mutex::new(None))
}

fn yt_np_slot() -> &'static Mutex<Option<NowPlayingInfo>> {
    LATEST_YT_NOW_PLAYING.get_or_init(|| Mutex::new(None))
}

fn ext_np_slot() -> &'static Mutex<Option<NowPlayingInfo>> {
    LATEST_EXT_NOW_PLAYING.get_or_init(|| Mutex::new(None))
}

fn ext_last_probe_slot() -> &'static Mutex<Option<std::time::Instant>> {
    EXT_LAST_PROBE.get_or_init(|| Mutex::new(None))
}

/// Called by the embedded YouTube player so listeners receive title, thumbnail,
/// progress, and play/pause state in real time.
#[tauri::command]
pub fn report_yt_now_playing(info: Option<NowPlayingInfo>) {
    *yt_np_slot().lock().unwrap_or_else(|e| e.into_inner()) =
        info.filter(|n| !n.title.trim().is_empty());
}

fn spawn_external_probe_if_due() {
    #[cfg(target_os = "macos")]
    {
        let now = std::time::Instant::now();
        {
            let mut last = ext_last_probe_slot().lock().unwrap_or_else(|e| e.into_inner());
            if last.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(2500)) {
                return;
            }
            if EXT_PROBE_IN_FLIGHT
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_err()
            {
                return;
            }
            *last = Some(now);
        }
        tokio::task::spawn_blocking(|| {
            struct Guard;
            impl Drop for Guard {
                fn drop(&mut self) {
                    EXT_PROBE_IN_FLIGHT.store(false, Ordering::Release);
                }
            }
            let _g = Guard;
            let detected = macos::query_external_media();
            *ext_np_slot().lock().unwrap_or_else(|e| e.into_inner()) = detected;
        });
    }
}

/// Latest host-side streaming track metadata.
///
/// Priority when audio is flowing:
/// 1. Embedded YouTube player (playing)
/// 2. Spotify / Apple Music (playing)
/// 3. External players/browsers (VLC, QuickTime, YouTube/SoundCloud/etc. tabs)
/// 4. Universal `"Live System Audio"` fallback (Zen, Firefox, Discord, games, etc.)
///
/// When silent, falls back to the last paused Spotify/Apple Music/YT track so
/// paused transport controls remain available.
pub(crate) fn current_streaming_now_playing_with_signal(
    has_signal: bool,
    host_name: &str,
) -> Option<NowPlayingInfo> {
    if let Some(yt) = yt_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if yt.playing {
            return Some(yt);
        }
    }
    if let Some(app) = app_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if app.playing {
            return Some(app);
        }
    }
    if has_signal {
        spawn_external_probe_if_due();
        if let Some(ext) = ext_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(ext);
        }
        return Some(NowPlayingInfo {
            title: "Live System Audio".into(),
            artist: (!host_name.trim().is_empty()).then(|| host_name.trim().to_string()),
            source: "system_audio".into(),
            playing: true,
            position_ms: 0,
            duration_ms: 0,
            artwork_url: None,
        });
    }
    // Silent: clear cached external media and fall back to paused app/YT metadata.
    *ext_np_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
    if let Some(app) = app_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(app);
    }
    yt_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn set_app_handle(app: AppHandle) {
    let _ = APP_HANDLE.set(app);
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct YtPlayEvent {
    pub video_id: String,
    pub title: String,
    pub fallback_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlayResolved {
    /// Actual platform playing this track: "spotify", "apple_music", "youtube_embed", or "link".
    pub source: String,
    pub uri: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct YtControlEvent {
    pub action: String,
    pub position_ms: Option<u64>,
}

pub(crate) fn emit_yt_stop() {
    if let Some(app) = APP_HANDLE.get() {
        let _ = app.emit("yt_stop", ());
    }
}

pub(crate) fn emit_yt_control(action: &str, position_ms: Option<u64>) {
    if let Some(app) = APP_HANDLE.get() {
        let _ = app.emit(
            "yt_control",
            YtControlEvent {
                action: action.to_string(),
                position_ms,
            },
        );
    }
}

/// Which local app is currently playing on the host (for guest remote control).
/// Returns `"youtube_embed"`, `"Spotify"`, `"Music"`, `"VLC"`, or `"QuickTime Player"`.
pub(crate) fn active_remote_target() -> Option<String> {
    if let Some(yt) = yt_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if yt.playing {
            return Some("youtube_embed".into());
        }
    }
    if let Some(app) = app_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if app.playing {
            if app.source == "spotify" {
                return Some("Spotify".into());
            }
            if app.source == "apple_music" {
                return Some("Music".into());
            }
        }
    }
    if let Some(ext) = ext_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if ext.source == "vlc" {
            return Some("VLC".into());
        }
        if ext.source == "quicktime" {
            return Some("QuickTime Player".into());
        }
        // Avoid accidentally resuming a paused Spotify/Music when browser/external audio is live.
        return None;
    }
    if let Some(app) = app_np_slot().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if app.source == "spotify" {
            return Some("Spotify".into());
        }
        if app.source == "apple_music" {
            return Some("Music".into());
        }
    }
    if yt_np_slot().lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Some("youtube_embed".into());
    }
    None
}

#[cfg(target_os = "macos")]
pub(crate) fn control_sync(app_name: &str, action: &str) -> Result<(), String> {
    macos::control(app_name, action)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn control_sync(_app_name: &str, _action: &str) -> Result<(), String> {
    Err("Local music app control is currently implemented on macOS first.".into())
}

#[cfg(target_os = "macos")]
pub(crate) fn seek_sync(app_name: &str, position_ms: u64) -> Result<(), String> {
    macos::seek(app_name, position_ms)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn seek_sync(_app_name: &str, _position_ms: u64) -> Result<(), String> {
    Err("Local music app seeking is currently implemented on macOS first.".into())
}

fn emit_yt_play(video_id: &str, title: &str, fallback_url: &str) -> bool {
    if let Some(app) = APP_HANDLE.get() {
        app.emit(
            "yt_play",
            YtPlayEvent {
                video_id: video_id.to_string(),
                title: title.to_string(),
                fallback_url: fallback_url.to_string(),
            },
        )
        .is_ok()
    } else {
        false
    }
}

pub(crate) fn extract_youtube_video_id(url: &str) -> Option<String> {
    let s = url.trim();
    let valid_id = |id: &str| {
        id.len() == 11
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if let Some(rest) = s
        .strip_prefix("https://youtu.be/")
        .or_else(|| s.strip_prefix("http://youtu.be/"))
    {
        let id = rest.split(['?', '#', '/']).next().unwrap_or("");
        return valid_id(id).then(|| id.to_string());
    }
    if s.contains("youtube.com/") {
        if let Some((_, after_embed)) = s.split_once("/embed/") {
            let id = after_embed.split(['?', '#', '/']).next().unwrap_or("");
            if valid_id(id) {
                return Some(id.to_string());
            }
        }
        if let Some((_, query)) = s.split_once('?') {
            for pair in query.split('&') {
                if let Some(id) = pair.strip_prefix("v=") {
                    let clean = id.split('#').next().unwrap_or(id);
                    if valid_id(clean) {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Open a track URL in the background without stealing focus from Unison.
#[tauri::command]
pub fn open_music_url_bg(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("Only https:// links can be opened.".into());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-g", trimmed])
            .spawn()
            .map_err(|e| format!("Could not open link: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Background link open is currently implemented on macOS first.".into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MusicAppState {
    /// "Spotify", "Music", etc.
    pub app_name: String,
    pub running: bool,
    pub playing: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub position_ms: Option<u64>,
    pub artwork_url: Option<String>,
    /// Playable reference for queuing: `spotify:track:...` or `music:track:<persistent_id>`.
    pub track_uri: Option<String>,
    /// Compact HTTPS artwork URL (preferred for broadcasting to room listeners).
    #[serde(default)]
    pub remote_artwork_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MusicTrackInfo {
    pub title: String,
    pub artist: Option<String>,
    /// "spotify" | "apple_music" | "youtube_music" | "link"
    pub source: String,
    pub uri: String,
    pub duration_ms: u64,
}

/// Query running local music apps (Spotify, Apple Music) for playback state.
/// Runs off the main UI thread so `osascript` never stalls animations or clicks.
#[tauri::command]
pub async fn get_music_apps_state() -> Vec<MusicAppState> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(macos::query_all)
            .await
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// Control a local music app: action is "play_pause", "next", or "prev".
#[tauri::command]
pub async fn control_music_app(app_name: String, action: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || macos::control(&app_name, &action))
            .await
            .map_err(|e| format!("Failed to control music app: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app_name, action);
        Err("Local music app control is currently implemented on macOS first.".into())
    }
}

/// Seek a local music app (Spotify or Apple Music) to `position_ms`.
#[tauri::command]
pub async fn seek_music_app(app_name: String, position_ms: u64) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || macos::seek(&app_name, position_ms))
            .await
            .map_err(|e| format!("Failed to seek music app: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app_name, position_ms);
        Err("Local music app seeking is currently implemented on macOS first.".into())
    }
}

/// Read current macOS system output volume (0..=100) and mute state.
#[tauri::command]
pub async fn get_system_volume() -> Option<(u8, bool)> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(macos::get_volume)
            .await
            .ok()
            .flatten()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Set macOS system output volume (0..=100).
#[tauri::command]
pub async fn set_system_volume(volume: u8) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || macos::set_volume(volume))
            .await
            .map_err(|e| format!("Failed to set system volume: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = volume;
        Err("System volume control is currently implemented on macOS first.".into())
    }
}

/// Set macOS system output mute state.
#[tauri::command]
pub async fn set_system_muted(muted: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || macos::set_muted(muted))
            .await
            .map_err(|e| format!("Failed to toggle system mute: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = muted;
        Err("System mute control is currently implemented on macOS first.".into())
    }
}

/// Play a queued Spotify, Apple Music, or streaming link track directly in its app.
#[tauri::command]
pub async fn play_music_track(source: String, uri: String, title: Option<String>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || {
            macos::play_track(&source, &uri, title.as_deref().unwrap_or("")).map(|_| ())
        })
        .await
        .map_err(|e| format!("Failed to play music track: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (source, uri, title);
        Err("Music app playback is currently implemented on macOS first.".into())
    }
}

/// Search the user's local Apple Music library (no API key required).
#[tauri::command]
pub async fn search_apple_music_library(query: String) -> Vec<MusicTrackInfo> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || macos::search_apple_music(&query))
            .await
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = query;
        Vec::new()
    }
}

/// Parse and resolve metadata for a pasted Spotify, Apple Music, or YouTube Music URL.
#[tauri::command]
pub async fn resolve_music_link(url: String) -> Result<MusicTrackInfo, String> {
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || macos::resolve_link(&url))
            .await
            .map_err(|e| format!("Failed to resolve link: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        Err("Link resolution is currently implemented on macOS first.".into())
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn play_track_sync(source: &str, uri: &str, title: &str) -> Result<PlayResolved, String> {
    macos::play_track(source, uri, title)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn play_track_sync(_source: &str, _uri: &str, _title: &str) -> Result<PlayResolved, String> {
    Err("Music app playback is currently implemented on macOS first.".into())
}

#[cfg(target_os = "macos")]
pub(crate) fn pause_app_if_running(app_name: &str) {
    macos::pause_if_running(app_name);
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn pause_app_if_running(_app_name: &str) {}

/// Lightweight playback snapshot: `(playing, uri, title, duration_ms, position_ms)`.
pub(crate) type PlaybackBrief = (bool, Option<String>, Option<String>, u64, u64);

#[cfg(target_os = "macos")]
pub(crate) fn query_playback_brief(app_name: &str) -> Option<PlaybackBrief> {
    macos::query_playback_brief(app_name)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn query_playback_brief(_app_name: &str) -> Option<PlaybackBrief> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::process::Command;
    use std::sync::{Mutex, OnceLock};

    use super::MusicAppState;

    fn artwork_cache() -> &'static Mutex<HashMap<String, (String, String)>> {
        static CACHE: OnceLock<Mutex<HashMap<String, (String, String)>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn apple_music_art_url_cache() -> &'static Mutex<HashMap<String, String>> {
        static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn lookup_apple_music_artwork_url(query: &str) -> Option<String> {
        let q = query.trim();
        if q.len() < 2 {
            return None;
        }
        if let Ok(cache) = apple_music_art_url_cache().lock() {
            if let Some(hit) = cache.get(q) {
                return (!hit.is_empty()).then(|| hit.clone());
            }
        }
        let out = Command::new("curl")
            .args([
                "-fsSL",
                "--max-time",
                "3",
                "-G",
                "--data-urlencode",
                &format!("term={q}"),
                "--data-urlencode",
                "entity=song",
                "--data-urlencode",
                "limit=1",
                "https://itunes.apple.com/search",
            ])
            .output()
            .ok()?;
        let found = if out.status.success() {
            serde_json::from_slice::<serde_json::Value>(&out.stdout)
                .ok()
                .and_then(|j| {
                    j.get("results")?
                        .as_array()?
                        .first()?
                        .get("artworkUrl100")?
                        .as_str()
                        .map(|u| u.replace("100x100bb", "300x300bb"))
                })
                .filter(|u| u.starts_with("https://"))
        } else {
            None
        };
        if let Ok(mut cache) = apple_music_art_url_cache().lock() {
            if cache.len() > 64 {
                cache.clear();
            }
            cache.insert(q.to_string(), found.clone().unwrap_or_default());
        }
        found
    }

    fn apple_music_url_cache() -> &'static Mutex<HashMap<String, String>> {
        static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn lookup_apple_music_url(query: &str) -> Option<String> {
        let q = query.trim();
        if q.len() < 2 {
            return None;
        }
        if let Ok(cache) = apple_music_url_cache().lock() {
            if let Some(hit) = cache.get(q) {
                return (!hit.is_empty()).then(|| hit.clone());
            }
        }
        let out = Command::new("curl")
            .args([
                "-fsSL",
                "--max-time",
                "3",
                "-G",
                "--data-urlencode",
                &format!("term={q}"),
                "--data-urlencode",
                "entity=song",
                "--data-urlencode",
                "limit=1",
                "https://itunes.apple.com/search",
            ])
            .output()
            .ok()?;
        let found = if out.status.success() {
            serde_json::from_slice::<serde_json::Value>(&out.stdout)
                .ok()
                .and_then(|j| j.get("results")?.as_array()?.first()?.get("trackViewUrl")?.as_str().map(str::to_string))
                .filter(|u| u.starts_with("https://music.apple.com/"))
        } else {
            None
        };
        if let Ok(mut cache) = apple_music_url_cache().lock() {
            if cache.len() > 64 {
                cache.clear();
            }
            cache.insert(q.to_string(), found.clone().unwrap_or_default());
        }
        found
    }

    fn base64_encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
            out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3F) as usize] as char } else { '=' });
            out.push(if chunk.len() > 2 { TABLE[(triple & 0x3F) as usize] as char } else { '=' });
        }
        out
    }

    fn bytes_to_data_url(bytes: &[u8]) -> Option<String> {
        if bytes.is_empty() || bytes.len() > 2_000_000 {
            return None;
        }
        let mime = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            "image/webp"
        } else {
            "image/jpeg"
        };
        Some(format!("data:{mime};base64,{}", base64_encode(bytes)))
    }

    fn fetch_spotify_artwork(url: &str) -> Option<String> {
        if !url.starts_with("https://") {
            return None;
        }
        if let Ok(cache) = artwork_cache().lock() {
            if let Some((cached_key, data_url)) = cache.get("Spotify") {
                if cached_key == url {
                    return Some(data_url.clone());
                }
            }
        }
        let out = Command::new("curl")
            .args(["-fsSL", "--max-time", "4", "--max-filesize", "2000000", url])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let data_url = bytes_to_data_url(&out.stdout)?;
        if let Ok(mut cache) = artwork_cache().lock() {
            cache.insert("Spotify".into(), (url.to_string(), data_url.clone()));
        }
        Some(data_url)
    }

    fn fetch_apple_music_artwork(track_key: &str) -> Option<String> {
        if track_key.is_empty() {
            return None;
        }
        if let Ok(cache) = artwork_cache().lock() {
            if let Some((cached_key, data_url)) = cache.get("Music") {
                if cached_key == track_key {
                    return Some(data_url.clone());
                }
            }
        }
        let tmp = std::env::temp_dir().join("unison-music-art.bin");
        let tmp_str = tmp.to_string_lossy().replace('"', "");
        let script = format!(
            r#"tell application "Music"
    if (count of artworks of current track) is 0 then return "none"
    set artData to raw data of artwork 1 of current track
end tell
set outPath to POSIX file "{tmp_str}"
set fp to open for access outPath with write permission
set eof of fp to 0
write artData to fp
close access fp
return "ok""#
        );
        let res = run_osascript(&script);
        let bytes = if res.as_deref() == Some("ok") {
            std::fs::read(&tmp).ok()
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp);
        let data_url = bytes_to_data_url(&bytes?)?;
        if let Ok(mut cache) = artwork_cache().lock() {
            cache.insert("Music".into(), (track_key.to_string(), data_url.clone()));
        }
        Some(data_url)
    }

    fn run_osascript(script: &str) -> Option<String> {
        let out = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    fn running_apps() -> (bool, bool) {
        let script = r#"tell application "System Events"
set pNames to name of every process
return ((pNames contains "Spotify") as string) & "," & ((pNames contains "Music") as string)
end tell"#;
        let Some(raw) = run_osascript(script) else {
            return (false, false);
        };
        let mut parts = raw.split(',');
        let spotify = parts.next().map(str::trim) == Some("true");
        let music = parts.next().map(str::trim) == Some("true");
        (spotify, music)
    }

    fn stopped_state(app_name: &str, running: bool) -> MusicAppState {
        MusicAppState {
            app_name: app_name.into(),
            running,
            playing: false,
            title: None,
            artist: None,
            album: None,
            duration_ms: None,
            position_ms: None,
            artwork_url: None,
            track_uri: None,
            remote_artwork_url: None,
        }
    }

    fn escape_applescript(s: &str) -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .flat_map(|c| match c {
                '\\' => vec!['\\', '\\'],
                '"' => vec!['\\', '"'],
                other => vec![other],
            })
            .collect()
    }

    fn normalize_spotify_uri(input: &str) -> Option<String> {
        let s = input.trim();
        if s.starts_with("spotify:") {
            return Some(s.to_string());
        }
        // https://open.spotify.com/track/<id>?si=...
        if let Some(rest) = s
            .strip_prefix("https://open.spotify.com/")
            .or_else(|| s.strip_prefix("http://open.spotify.com/"))
        {
            let clean = rest.split(['?', '#']).next().unwrap_or(rest);
            let mut parts = clean.split('/').filter(|p| !p.is_empty());
            // Skip optional intl-xx prefix
            let mut kind = parts.next()?;
            if kind.starts_with("intl-") {
                kind = parts.next()?;
            }
            let id = parts.next()?;
            if matches!(kind, "track" | "album" | "playlist" | "episode")
                && id.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Some(format!("spotify:{kind}:{id}"));
            }
        }
        None
    }

    fn frontmost_bundle_id() -> Option<String> {
        run_osascript(
            r#"tell application "System Events" to get bundle identifier of first application process whose frontmost is true"#,
        )
        .filter(|s| !s.is_empty() && s != "missing value")
    }

    fn restore_focus_if_stolen(prev_bundle_id: Option<String>) {
        let Some(target) = prev_bundle_id else {
            return;
        };
        let safe_target = escape_applescript(&target);
        // Spotify's desktop app can lazily raise its window 100–350 ms after
        // receiving `play track`, so check briefly without fighting user clicks.
        std::thread::spawn(move || {
            for delay_ms in [90u64, 180, 220] {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                let cur = frontmost_bundle_id();
                if matches!(cur.as_deref(), Some("com.spotify.client") | Some("com.apple.Music"))
                    && cur.as_deref() != Some(target.as_str())
                {
                    let _ = run_osascript(&format!(r#"tell application id "{safe_target}" to activate"#));
                }
            }
        });
    }

    pub fn pause_if_running(app_name: &str) {
        let target = match app_name {
            "Spotify" => "Spotify",
            "Music" | "Apple Music" => "Music",
            _ => return,
        };
        let (sp, mu) = running_apps();
        let is_running = (target == "Spotify" && sp) || (target == "Music" && mu);
        if !is_running {
            return;
        }
        let script = format!(
            r#"tell application "{target}"
    if (player state as string) is "playing" then pause
end tell"#
        );
        let _ = run_osascript(&script);
    }

    fn pause_other_apps(target_source: &str) {
        let (sp, mu) = running_apps();
        if target_source != "spotify" && sp {
            let _ = run_osascript(
                r#"tell application "Spotify"
    if (player state as string) is "playing" then pause
end tell"#,
            );
        }
        if target_source != "apple_music" && mu {
            let _ = run_osascript(
                r#"tell application "Music"
    if (player state as string) is "playing" then pause
end tell"#,
            );
        }
    }

    fn try_play_apple_music_library_by_title(title_hint: &str) -> bool {
        let clean = title_hint
            .split(" — ")
            .next()
            .unwrap_or(title_hint)
            .split(" - ")
            .next()
            .unwrap_or(title_hint)
            .trim();
        if clean.len() < 2 {
            return false;
        }
        let (_, mu) = running_apps();
        if !mu {
            return false;
        }
        let safe_q = escape_applescript(clean);
        let script = format!(
            r#"tell application "Music"
    set hits to search library playlist 1 for "{safe_q}"
    if (count of hits) > 0 then
        play item 1 of hits
        return "ok"
    end if
    return "miss"
end tell"#
        );
        run_osascript(&script).as_deref() == Some("ok")
    }

    fn play_spotify_uri(uri: &str, prev_front: Option<String>) -> Result<super::PlayResolved, String> {
        let safe_uri = escape_applescript(uri);
        let script = format!(
            r#"tell application "Spotify"
    play track "{safe_uri}"
end tell"#
        );
        run_osascript(&script)
            .map(|_| ())
            .ok_or_else(|| "Could not play that track in Spotify. Open Spotify and check Automation permission.".to_string())?;
        restore_focus_if_stolen(prev_front);
        Ok(super::PlayResolved {
            source: "spotify".into(),
            uri: uri.to_string(),
        })
    }

    /// Free cross-platform fallback for non-library Apple Music songs:
    /// 1. Connected Spotify (plays silently & auto-advances via AppleScript)
    /// 2. Embedded YouTube player (plays inside Unison & auto-advances on ENDED)
    fn try_cross_platform_fallback(
        title_hint: &str,
        prev_front: Option<String>,
    ) -> Option<super::PlayResolved> {
        let search_q = title_hint.replace(" — ", " ").trim().to_string();
        if search_q.len() < 2 {
            return None;
        }

        // 1. Try connected Spotify first
        if let Ok(hits) = crate::spotify::search_tracks_sync(&search_q, 4) {
            if let Some(best) = hits
                .iter()
                .find(|h| crate::queue::titles_match(title_hint, Some(&h.title)))
                .or_else(|| hits.first())
            {
                let (sp, mu) = running_apps();
                if mu {
                    let _ = run_osascript(
                        r#"tell application "Music"
    if (player state as string) is "playing" then pause
end tell"#,
                    );
                }
                super::emit_yt_stop();
                let _ = sp;
                if let Ok(resolved) = play_spotify_uri(&best.uri, prev_front.clone()) {
                    tracing::info!(
                        "Apple Music track '{}' matched on Spotify ({})",
                        title_hint,
                        best.uri
                    );
                    return Some(resolved);
                }
            }
        }

        // 2. Try embeddable YouTube player next
        if let Ok(hits) = crate::youtube::search_tracks_sync(&search_q, 4) {
            if let Some(best) = hits
                .iter()
                .find(|h| crate::queue::titles_match(title_hint, Some(&h.title)))
                .or_else(|| hits.first())
            {
                if let Some(video_id) = super::extract_youtube_video_id(&best.uri) {
                    pause_other_apps("youtube_music");
                    if super::emit_yt_play(&video_id, title_hint, &best.uri) {
                        tracing::info!(
                            "Apple Music track '{}' matched on YouTube embed ({})",
                            title_hint,
                            video_id
                        );
                        return Some(super::PlayResolved {
                            source: "youtube_embed".into(),
                            uri: best.uri.clone(),
                        });
                    }
                }
            }
        }

        None
    }

    pub fn play_track(source: &str, uri: &str, title_hint: &str) -> Result<super::PlayResolved, String> {
        let uri = uri.trim();
        if uri.is_empty() {
            return Err("This queued track has no playable link or URI.".into());
        }

        let prev_front = frontmost_bundle_id();

        // Determine canonical target platform so we pause the OTHER apps cleanly
        // and guarantee zero overlapping playback across Spotify / Apple Music / YT Music.
        let canonical = if uri.starts_with("spotify:") || source == "spotify" {
            "spotify"
        } else if uri.starts_with("music:") || uri.starts_with("https://music.apple.com/") || source == "apple_music" {
            "apple_music"
        } else {
            source
        };
        pause_other_apps(canonical);

        // Stop any embedded YouTube playback when switching to Spotify or Apple Music.
        if canonical == "spotify" || canonical == "apple_music" {
            super::emit_yt_stop();
        }

        if let Some(persistent_id) = uri.strip_prefix("music:track:") {
            let safe_id = escape_applescript(persistent_id);
            let script = format!(
                r#"tell application "Music"
    play (first track of library playlist 1 whose persistent ID is "{safe_id}")
end tell"#
            );
            let played_lib = run_osascript(&script).is_some()
                || try_play_apple_music_library_by_title(title_hint);
            if played_lib {
                restore_focus_if_stolen(prev_front);
                return Ok(super::PlayResolved {
                    source: "apple_music".into(),
                    uri: uri.to_string(),
                });
            }
            if let Some(resolved) = try_cross_platform_fallback(title_hint, prev_front) {
                return Ok(resolved);
            }
            return Err("Could not play that track in Apple Music. Make sure it is in your library, or connect Spotify / YouTube for automatic fallback.".into());
        }

        if uri.starts_with("spotify:track:")
            || uri.starts_with("spotify:album:")
            || uri.starts_with("spotify:playlist:")
            || uri.starts_with("spotify:episode:")
        {
            return play_spotify_uri(uri, prev_front);
        }

        if uri.starts_with("https://music.apple.com/") {
            // 1. If the user has this song in their local Apple Music Library, play silently via AppleScript.
            if try_play_apple_music_library_by_title(title_hint) {
                restore_focus_if_stolen(prev_front);
                return Ok(super::PlayResolved {
                    source: "apple_music".into(),
                    uri: uri.to_string(),
                });
            }
            // 2. Free cross-platform fallback: match on connected Spotify or embedded YouTube
            //    so the track plays silently inside Unison with exact auto-advance.
            if let Some(resolved) = try_cross_platform_fallback(title_hint, prev_front.clone()) {
                return Ok(resolved);
            }
            // 3. Last resort: open the native `music://` deep link in the background.
            let native_url = uri.replacen("https://", "music://", 1);
            Command::new("open")
                .args(["-g", &native_url])
                .spawn()
                .map_err(|e| format!("Could not open Apple Music link: {e}"))?;
            restore_focus_if_stolen(prev_front);
            return Ok(super::PlayResolved {
                source: "apple_music".into(),
                uri: uri.to_string(),
            });
        }

        // Play YouTube / YouTube Music directly inside Unison's embedded player!
        if let Some(video_id) = super::extract_youtube_video_id(uri) {
            let label = if title_hint.trim().is_empty() {
                "YouTube Music Track"
            } else {
                title_hint
            };
            if super::emit_yt_play(&video_id, label, uri) {
                return Ok(super::PlayResolved {
                    source: "youtube_embed".into(),
                    uri: uri.to_string(),
                });
            }
        }

        if uri.starts_with("spotify:search:") || uri.starts_with("https://") {
            let _ = source;
            // `-g` opens in the background so macOS keeps Unison focused in front.
            Command::new("open")
                .args(["-g", uri])
                .spawn()
                .map_err(|e| format!("Could not open track link: {e}"))?;
            restore_focus_if_stolen(prev_front);
            return Ok(super::PlayResolved {
                source: "link".into(),
                uri: uri.to_string(),
            });
        }

        Err("Unsupported track URI or link scheme.".into())
    }

    pub fn search_apple_music(query: &str) -> Vec<super::MusicTrackInfo> {
        let q = query.trim();
        if q.len() < 2 {
            return Vec::new();
        }
        let mut results: Vec<super::MusicTrackInfo> = Vec::new();

        // 1. Check the user's local Apple Music library ONLY if Music.app is already running
        //    (avoids launching Music unexpectedly while typing).
        let (_, music_running) = running_apps();
        if music_running {
            let safe_q = escape_applescript(q);
            let script = format!(
                r#"tell application "Music"
    set hits to search library playlist 1 for "{safe_q}"
    set out to ""
    set n to count of hits
    if n > 5 then set n to 5
    repeat with i from 1 to n
        set t to item i of hits
        set tId to ""
        set tName to ""
        set tArtist to ""
        set tDur to 0
        try
            set tId to persistent ID of t
            set tName to name of t
            set tArtist to artist of t
            set tDur to duration of t
        end try
        set out to out & tId & (ASCII character 31) & tName & (ASCII character 31) & tArtist & (ASCII character 31) & (tDur as string) & (ASCII character 30)
    end repeat
    return out
end tell"#
            );
            if let Some(raw) = run_osascript(&script) {
                for row in raw.split('\u{1e}') {
                    let parts: Vec<&str> = row.split('\u{1f}').collect();
                    let Some(pid) = parts.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let Some(title) = parts.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let artist = parts
                        .get(2)
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    let duration_ms = parts
                        .get(3)
                        .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
                        .map(|d| (d * 1000.0).max(0.0) as u64)
                        .unwrap_or(0);
                    results.push(super::MusicTrackInfo {
                        title: title.to_string(),
                        artist,
                        source: "apple_music".into(),
                        uri: format!("music:track:{pid}"),
                        duration_ms,
                    });
                }
            }
        }

        // 2. Global live song suggestions via Apple's public iTunes Search API (zero API keys).
        if let Ok(out) = Command::new("curl")
            .args([
                "-fsSL",
                "--max-time",
                "4",
                "-G",
                "--data-urlencode",
                &format!("term={q}"),
                "--data-urlencode",
                "entity=song",
                "--data-urlencode",
                "limit=8",
                "https://itunes.apple.com/search",
            ])
            .output()
        {
            if out.status.success() {
                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    if let Some(items) = json.get("results").and_then(|v| v.as_array()) {
                        for item in items {
                            let Some(title) = item.get("trackName").and_then(|v| v.as_str()).map(str::trim) else {
                                continue;
                            };
                            if title.is_empty() {
                                continue;
                            }
                            let artist = item
                                .get("artistName")
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string);
                            let uri = item
                                .get("trackViewUrl")
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| s.starts_with("https://"))
                                .unwrap_or("")
                                .to_string();
                            let duration_ms = item
                                .get("trackTimeMillis")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            let dup = results.iter().any(|r| {
                                r.title.eq_ignore_ascii_case(title)
                                    && r.artist.as_deref().unwrap_or("").eq_ignore_ascii_case(
                                        artist.as_deref().unwrap_or(""),
                                    )
                            });
                            if !dup && !uri.is_empty() {
                                results.push(super::MusicTrackInfo {
                                    title: title.to_string(),
                                    artist,
                                    source: "apple_music".into(),
                                    uri,
                                    duration_ms,
                                });
                            }
                        }
                    }
                }
            }
        }

        results.truncate(10);
        results
    }

    fn fetch_oembed_title(endpoint: &str, url: &str) -> Option<(String, Option<String>)> {
        let out = Command::new("curl")
            .args(["-fsSL", "--max-time", "4", "-G", "--data-urlencode", &format!("url={url}"), endpoint])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        let title = val.get("title")?.as_str()?.trim().to_string();
        if title.is_empty() {
            return None;
        }
        let author = val
            .get("author_name")
            .and_then(|a| a.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Some((title, author))
    }

    pub fn resolve_link(input: &str) -> Result<super::MusicTrackInfo, String> {
        let raw = input.trim();
        if raw.is_empty() {
            return Err("Paste a Spotify, Apple Music, or YouTube Music link.".into());
        }

        if let Some(spotify_uri) = normalize_spotify_uri(raw) {
            let web_url = if raw.starts_with("http") {
                raw.to_string()
            } else {
                let mut parts = spotify_uri.split(':');
                let _ = parts.next();
                let kind = parts.next().unwrap_or("track");
                let id = parts.next().unwrap_or("");
                format!("https://open.spotify.com/{kind}/{id}")
            };
            let (title, artist) = fetch_oembed_title("https://open.spotify.com/oembed", &web_url)
                .unwrap_or_else(|| ("Spotify Track".into(), None));
            return Ok(super::MusicTrackInfo {
                title,
                artist,
                source: "spotify".into(),
                uri: spotify_uri,
                duration_ms: 0,
            });
        }

        if raw.starts_with("https://music.youtube.com/")
            || raw.starts_with("https://www.youtube.com/")
            || raw.starts_with("https://youtube.com/")
            || raw.starts_with("https://youtu.be/")
        {
            let (title, artist) = fetch_oembed_title("https://www.youtube.com/oembed", raw)
                .unwrap_or_else(|| ("YouTube Music Track".into(), None));
            return Ok(super::MusicTrackInfo {
                title,
                artist,
                source: "youtube_music".into(),
                uri: raw.to_string(),
                duration_ms: 0,
            });
        }

        if raw.starts_with("https://music.apple.com/") {
            let slug = raw
                .split(['?', '#'])
                .next()
                .unwrap_or(raw)
                .split('/')
                .filter(|p| !p.is_empty())
                .rev()
                .nth(1)
                .map(|s| s.replace('-', " "))
                .filter(|s| !s.is_empty() && !s.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or_else(|| "Apple Music Track".into());
            return Ok(super::MusicTrackInfo {
                title: slug,
                artist: None,
                source: "apple_music".into(),
                uri: raw.to_string(),
                duration_ms: 0,
            });
        }

        if raw.starts_with("https://") {
            return Ok(super::MusicTrackInfo {
                title: raw.to_string(),
                artist: None,
                source: "link".into(),
                uri: raw.to_string(),
                duration_ms: 0,
            });
        }

        Err("Paste a valid https:// link from Spotify, Apple Music, or YouTube Music.".into())
    }

    fn query_app(app_name: &str, duration_scale: f64, running: bool) -> MusicAppState {
        if !running {
            return stopped_state(app_name, false);
        }

        // Build app-specific URI lookup: AppleScript compiles the whole script
        // against the target app dictionary, so referencing `spotify url` on
        // Music or `persistent ID` on Spotify fails compilation completely.
        // For Apple Music, only emit `music:track:` when the track actually
        // exists in `library playlist 1` (streaming tracks not added to Library
        // are not playable via persistent ID).
        let uri_script = if app_name == "Spotify" {
            r#"try
    set tUri to spotify url of current track
end try"#
        } else {
            r#"try
    set tPid to persistent ID of current track
    set libHit to first track of library playlist 1 whose persistent ID is tPid
    set tUri to "music:track:" & (persistent ID of libHit)
end try"#
        };

        // Use ASCII unit separator (0x1F) so titles containing commas/pipes parse cleanly.
        let script = format!(
            r#"tell application "{app_name}"
set pState to (player state as string)
if pState is "stopped" then
    return pState
end if
set tName to ""
set tArtist to ""
set tAlbum to ""
set tDur to 0
set tPos to 0
set tArt to ""
set tUri to ""
try
    set tName to name of current track
    set tArtist to artist of current track
    set tAlbum to album of current track
    set tDur to duration of current track
    set tPos to player position
end try
try
    set tArt to artwork url of current track
end try
{uri_script}
return pState & (ASCII character 31) & tName & (ASCII character 31) & tArtist & (ASCII character 31) & tAlbum & (ASCII character 31) & (tDur as string) & (ASCII character 31) & (tPos as string) & (ASCII character 31) & tArt & (ASCII character 31) & tUri
end tell"#
        );

        let Some(raw) = run_osascript(&script) else {
            return stopped_state(app_name, true);
        };

        let parts: Vec<&str> = raw.split('\u{1f}').collect();
        let playing = parts.first().copied() == Some("playing");
        let opt = |i: usize| {
            parts
                .get(i)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let title = opt(1);
        let artist = opt(2);
        let album = opt(3);
        let duration_ms = parts
            .get(4)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|d| (d * duration_scale).max(0.0) as u64);
        let position_ms = parts
            .get(5)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|p| (p * 1000.0).max(0.0) as u64);
        let raw_art_url = opt(6);
        let mut track_uri = opt(7);

        // If an Apple Music streaming track is NOT in `library playlist 1`,
        // look up its public `https://music.apple.com/...` URL so queueing it
        // produces a real playable link (cached per track title+artist).
        if app_name == "Music" && track_uri.is_none() {
            if let Some(t) = title.as_deref() {
                let query = format!("{} {}", t, artist.as_deref().unwrap_or("")).trim().to_string();
                if let Some(found) = lookup_apple_music_url(&query) {
                    track_uri = Some(found);
                }
            }
        }

        let remote_artwork_url = if app_name == "Spotify" {
            raw_art_url.clone().filter(|u| u.starts_with("https://"))
        } else if let Some(t) = title.as_deref() {
            let query = format!("{} {}", t, artist.as_deref().unwrap_or("")).trim().to_string();
            lookup_apple_music_artwork_url(&query)
        } else {
            None
        };

        let artwork_url = if app_name == "Spotify" {
            raw_art_url.as_deref().and_then(fetch_spotify_artwork)
        } else if title.is_some() {
            let key = format!(
                "{}|{}|{}",
                title.as_deref().unwrap_or(""),
                artist.as_deref().unwrap_or(""),
                album.as_deref().unwrap_or("")
            );
            fetch_apple_music_artwork(&key)
        } else {
            None
        };

        MusicAppState {
            app_name: app_name.into(),
            running: true,
            playing,
            title,
            artist,
            album,
            duration_ms,
            position_ms,
            artwork_url,
            track_uri,
            remote_artwork_url,
        }
    }

    fn strip_leading_notif_count(s: &str) -> &str {
        let t = s.trim();
        if let Some(rest) = t.strip_prefix('(') {
            if let Some((digits, after)) = rest.split_once(')') {
                if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                    return after.trim();
                }
            }
        }
        t
    }

    pub(super) fn parse_browser_media(
        browser_source: &str,
        url: &str,
        raw_title: &str,
    ) -> Option<super::NowPlayingInfo> {
        let u = url.trim();
        let t = strip_leading_notif_count(raw_title);
        if u.is_empty() || t.is_empty() {
            return None;
        }
        let lower = u.to_ascii_lowercase();
        let (source, cleaned, artwork_url) = if lower.contains("music.youtube.com/watch") {
            let clean = t
                .strip_suffix(" - YouTube Music")
                .or_else(|| t.strip_suffix(" | YouTube Music"))
                .unwrap_or(t)
                .trim();
            let art = super::extract_youtube_video_id(u)
                .map(|id| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
            ("youtube_music", clean, art)
        } else if lower.contains("youtube.com/watch")
            || lower.contains("youtube.com/shorts/")
            || lower.contains("youtube.com/live/")
        {
            let clean = t
                .strip_suffix(" - YouTube")
                .or_else(|| t.strip_suffix(" | YouTube"))
                .unwrap_or(t)
                .trim();
            let art = super::extract_youtube_video_id(u)
                .map(|id| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
            ("youtube", clean, art)
        } else if lower.contains("soundcloud.com/") {
            let clean = t
                .strip_suffix(" | SoundCloud")
                .or_else(|| t.strip_suffix(" - SoundCloud"))
                .unwrap_or(t)
                .trim();
            ("soundcloud", clean, None)
        } else if lower.contains("open.spotify.com/") {
            let clean = t
                .strip_suffix(" | Spotify")
                .or_else(|| t.strip_suffix(" - Spotify"))
                .unwrap_or(t)
                .trim();
            ("spotify", clean, None)
        } else if lower.contains("music.apple.com/") {
            let clean = t
                .strip_suffix(" - Apple Music")
                .or_else(|| t.strip_suffix(" on Apple Music"))
                .unwrap_or(t)
                .trim();
            ("apple_music", clean, None)
        } else {
            return None;
        };

        if cleaned.is_empty()
            || cleaned.eq_ignore_ascii_case("YouTube")
            || cleaned.eq_ignore_ascii_case("YouTube Music")
            || cleaned.eq_ignore_ascii_case("Spotify")
            || cleaned.eq_ignore_ascii_case("Apple Music")
        {
            return None;
        }

        // Split "Artist - Title" or "Title - song and lyrics by Artist" if present.
        let (title, artist) = if let Some((left, right)) = cleaned.split_once(" - song and lyrics by ") {
            (left.trim().to_string(), Some(right.trim().to_string()))
        } else if let Some((left, right)) = cleaned.split_once(" - ") {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() && l.len() <= 80 && r.len() <= 80 {
                (r.to_string(), Some(l.to_string()))
            } else {
                (cleaned.to_string(), Some(browser_source.to_string()))
            }
        } else {
            (cleaned.to_string(), None)
        };

        Some(super::NowPlayingInfo {
            title,
            artist,
            source: source.into(),
            playing: true,
            position_ms: 0,
            duration_ms: 0,
            artwork_url,
        })
    }

    fn running_process_names() -> Vec<String> {
        let script = r#"tell application "System Events" to get name of every process"#;
        let Some(raw) = run_osascript(script) else {
            return Vec::new();
        };
        raw.split(',').map(|s| s.trim().to_string()).collect()
    }

    fn query_vlc() -> Option<super::NowPlayingInfo> {
        let script = r#"tell application "VLC"
if not playing then return ""
set tName to ""
set tDur to 0
set tPos to 0
try
    set tName to name of current item
    set tDur to duration of current item
    set tPos to current time
end try
return tName & (ASCII character 31) & (tDur as string) & (ASCII character 31) & (tPos as string)
end tell"#;
        let raw = run_osascript(script)?;
        if raw.is_empty() {
            return None;
        }
        let parts: Vec<&str> = raw.split('\u{1f}').collect();
        let title = parts.first()?.trim();
        if title.is_empty() {
            return None;
        }
        let dur_ms = parts
            .get(1)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|d| if d > 10_000.0 { d as u64 } else { (d * 1000.0) as u64 })
            .unwrap_or(0);
        let pos_ms = parts
            .get(2)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|p| (p * 1000.0).max(0.0) as u64)
            .unwrap_or(0);
        Some(super::NowPlayingInfo {
            title: title.to_string(),
            artist: None,
            source: "vlc".into(),
            playing: true,
            position_ms: pos_ms,
            duration_ms: dur_ms,
            artwork_url: None,
        })
    }

    fn query_quicktime() -> Option<super::NowPlayingInfo> {
        let script = r#"tell application "QuickTime Player"
if (count of documents) is 0 then return ""
if not (playing of document 1) then return ""
set tName to name of document 1
set tDur to 0
set tPos to 0
try
    set tDur to duration of document 1
    set tPos to current time of document 1
end try
return tName & (ASCII character 31) & (tDur as string) & (ASCII character 31) & (tPos as string)
end tell"#;
        let raw = run_osascript(script)?;
        if raw.is_empty() {
            return None;
        }
        let parts: Vec<&str> = raw.split('\u{1f}').collect();
        let title = parts.first()?.trim();
        if title.is_empty() {
            return None;
        }
        let dur_ms = parts
            .get(1)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|d| (d * 1000.0).max(0.0) as u64)
            .unwrap_or(0);
        let pos_ms = parts
            .get(2)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|p| (p * 1000.0).max(0.0) as u64)
            .unwrap_or(0);
        Some(super::NowPlayingInfo {
            title: title.to_string(),
            artist: None,
            source: "quicktime".into(),
            playing: true,
            position_ms: pos_ms,
            duration_ms: dur_ms,
            artwork_url: None,
        })
    }

    fn query_chromium_browser(app_name: &str, label: &str) -> Option<super::NowPlayingInfo> {
        // Check active tab first, then scan open tabs for a known media site.
        let script = format!(
            r#"tell application "{app_name}"
if (count of windows) is 0 then return ""
try
    set aUrl to URL of active tab of front window
    set aTitle to title of active tab of front window
    if aUrl contains "youtube.com/watch" or aUrl contains "music.youtube.com/watch" or aUrl contains "youtube.com/shorts/" or aUrl contains "youtube.com/live/" or aUrl contains "soundcloud.com/" or aUrl contains "open.spotify.com/" or aUrl contains "music.apple.com/" then
        return aUrl & (ASCII character 31) & aTitle
    end if
end try
repeat with w in windows
    repeat with tb in tabs of w
        try
            set u to URL of tb
            if u contains "youtube.com/watch" or u contains "music.youtube.com/watch" or u contains "youtube.com/shorts/" or u contains "youtube.com/live/" or u contains "soundcloud.com/" or u contains "open.spotify.com/" or u contains "music.apple.com/" then
                return u & (ASCII character 31) & (title of tb)
            end if
        end try
    end repeat
end repeat
return ""
end tell"#
        );
        let raw = run_osascript(&script)?;
        let (url, title) = raw.split_once('\u{1f}')?;
        parse_browser_media(label, url, title)
    }

    fn query_safari() -> Option<super::NowPlayingInfo> {
        let script = r#"tell application "Safari"
if (count of windows) is 0 then return ""
try
    set aUrl to URL of current tab of front window
    set aTitle to name of current tab of front window
    if aUrl contains "youtube.com/watch" or aUrl contains "music.youtube.com/watch" or aUrl contains "youtube.com/shorts/" or aUrl contains "youtube.com/live/" or aUrl contains "soundcloud.com/" or aUrl contains "open.spotify.com/" or aUrl contains "music.apple.com/" then
        return aUrl & (ASCII character 31) & aTitle
    end if
end try
repeat with w in windows
    repeat with tb in tabs of w
        try
            set u to URL of tb
            if u contains "youtube.com/watch" or u contains "music.youtube.com/watch" or u contains "youtube.com/shorts/" or u contains "youtube.com/live/" or u contains "soundcloud.com/" or u contains "open.spotify.com/" or u contains "music.apple.com/" then
                return u & (ASCII character 31) & (name of tb)
            end if
        end try
    end repeat
end repeat
return ""
end tell"#;
        let raw = run_osascript(script)?;
        let (url, title) = raw.split_once('\u{1f}')?;
        parse_browser_media("Safari", url, title)
    }

    /// Best-effort detection of non-Spotify / non-Apple-Music media when system
    /// audio is actively flowing on the host. Only queries apps already running.
    pub fn query_external_media() -> Option<super::NowPlayingInfo> {
        let procs = running_process_names();
        let has = |n: &str| procs.iter().any(|p| p.eq_ignore_ascii_case(n));

        if has("VLC") {
            if let Some(np) = query_vlc() {
                return Some(np);
            }
        }
        if has("QuickTime Player") {
            if let Some(np) = query_quicktime() {
                return Some(np);
            }
        }
        for (app_name, label) in [
            ("Google Chrome", "Chrome"),
            ("Brave Browser", "Brave"),
            ("Microsoft Edge", "Edge"),
            ("Arc", "Arc"),
        ] {
            if has(app_name) {
                if let Some(np) = query_chromium_browser(app_name, label) {
                    return Some(np);
                }
            }
        }
        if has("Safari") {
            if let Some(np) = query_safari() {
                return Some(np);
            }
        }
        None
    }

    pub fn query_all() -> Vec<MusicAppState> {
        let (spotify_running, music_running) = running_apps();
        let apps = vec![
            // Spotify returns duration in milliseconds; Apple Music returns seconds.
            query_app("Spotify", 1.0, spotify_running),
            query_app("Music", 1000.0, music_running),
        ];
        // Cache compact metadata for instant host -> listener NowPlaying broadcast.
        let picked = apps
            .iter()
            .find(|a| a.playing && a.title.is_some())
            .or_else(|| apps.iter().find(|a| a.running && a.title.is_some()));
        let np = picked.and_then(|a| {
            let title = a.title.clone()?;
            let art = a
                .remote_artwork_url
                .clone()
                .or_else(|| a.artwork_url.clone().filter(|u| u.len() <= 45_000));
            Some(super::NowPlayingInfo {
                title,
                artist: a.artist.clone(),
                source: if a.app_name == "Spotify" {
                    "spotify".into()
                } else {
                    "apple_music".into()
                },
                playing: a.playing,
                position_ms: a.position_ms.unwrap_or(0),
                duration_ms: a.duration_ms.unwrap_or(0),
                artwork_url: art,
            })
        });
        *super::app_np_slot().lock().unwrap_or_else(|e| e.into_inner()) = np;
        apps
    }

    /// Lightweight playback snapshot (no artwork download) for queue auto-advance.
    /// Returns `(playing, uri, title, duration_ms, position_ms)`.
    pub fn query_playback_brief(app_name: &str) -> Option<super::PlaybackBrief> {
        let (spotify_running, music_running) = running_apps();
        let (target, scale) = match app_name {
            "Spotify" if spotify_running => ("Spotify", 1.0),
            "Music" if music_running => ("Music", 1000.0),
            _ => return None,
        };
        let uri_script = if target == "Spotify" {
            r#"try
    set tUri to spotify url of current track
end try"#
        } else {
            r#"try
    set tUri to "music:track:" & (persistent ID of current track)
end try"#
        };
        let script = format!(
            r#"tell application "{target}"
set pState to (player state as string)
if pState is "stopped" then return "stopped"
set tName to ""
set tDur to 0
set tPos to 0
set tUri to ""
try
    set tName to name of current track
    set tDur to duration of current track
    set tPos to player position
end try
{uri_script}
return pState & (ASCII character 31) & tUri & (ASCII character 31) & tName & (ASCII character 31) & (tDur as string) & (ASCII character 31) & (tPos as string)
end tell"#
        );
        let raw = run_osascript(&script)?;
        if raw == "stopped" {
            return Some((false, None, None, 0, 0));
        }
        let parts: Vec<&str> = raw.split('\u{1f}').collect();
        let playing = parts.first().copied() == Some("playing");
        let uri = parts
            .get(1)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let title = parts
            .get(2)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let dur_ms = parts
            .get(3)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|d| (d * scale).max(0.0) as u64)
            .unwrap_or(0);
        let pos_ms = parts
            .get(4)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|p| (p * 1000.0).max(0.0) as u64)
            .unwrap_or(0);
        Some((playing, uri, title, dur_ms, pos_ms))
    }

    pub fn control(app_name: &str, action: &str) -> Result<(), String> {
        if app_name == "VLC" {
            let cmd = match action {
                "play_pause" => "play",
                "next" => "next",
                "prev" => "previous",
                other => return Err(format!("Unsupported action: {other}")),
            };
            let script = format!(r#"tell application "VLC" to {cmd}"#);
            return run_osascript(&script)
                .map(|_| ())
                .ok_or_else(|| format!("Could not send '{action}' to VLC. Check Automation permission."));
        }
        if app_name == "QuickTime Player" {
            let script = match action {
                "play_pause" => r#"tell application "QuickTime Player"
if (count of documents) > 0 then
    if playing of document 1 then
        pause document 1
    else
        play document 1
    end if
end if
end tell"#,
                other => return Err(format!("Unsupported action for QuickTime Player: {other}")),
            };
            return run_osascript(script)
                .map(|_| ())
                .ok_or_else(|| format!("Could not send '{action}' to QuickTime Player. Check Automation permission."));
        }
        let app = match app_name {
            "Spotify" => "Spotify",
            "Music" | "Apple Music" => "Music",
            other => return Err(format!("Unsupported music app: {other}")),
        };
        let cmd = match action {
            "play_pause" => "playpause",
            "next" => "next track",
            "prev" => "previous track",
            other => return Err(format!("Unsupported action: {other}")),
        };
        let script = format!(r#"tell application "{app}" to {cmd}"#);
        run_osascript(&script)
            .map(|_| ())
            .ok_or_else(|| format!("Could not send '{action}' to {app}. Check Automation permission in System Settings."))
    }

    pub fn seek(app_name: &str, position_ms: u64) -> Result<(), String> {
        let secs = (position_ms as f64 / 1000.0).max(0.0);
        if app_name == "VLC" {
            let script = format!(r#"tell application "VLC" to set current time to {secs:.3}"#);
            return run_osascript(&script)
                .map(|_| ())
                .ok_or_else(|| "Could not seek VLC.".into());
        }
        if app_name == "QuickTime Player" {
            let script = format!(
                r#"tell application "QuickTime Player" to if (count of documents) > 0 then set current time of document 1 to {secs:.3}"#
            );
            return run_osascript(&script)
                .map(|_| ())
                .ok_or_else(|| "Could not seek QuickTime Player.".into());
        }
        let app = match app_name {
            "Spotify" => "Spotify",
            "Music" | "Apple Music" => "Music",
            other => return Err(format!("Unsupported music app: {other}")),
        };
        let script = format!(r#"tell application "{app}" to set player position to {secs:.3}"#);
        run_osascript(&script)
            .map(|_| ())
            .ok_or_else(|| format!("Could not seek {app}. Check Automation permission in System Settings."))
    }

    pub fn get_volume() -> Option<(u8, bool)> {
        let raw = run_osascript(
            "set vs to get volume settings\nreturn ((output volume of vs) as string) & \",\" & ((output muted of vs) as string)",
        )?;
        let mut parts = raw.split(',');
        let vol = parts.next()?.trim().parse::<u8>().ok()?.min(100);
        let muted = parts.next().map(str::trim) == Some("true");
        Some((vol, muted))
    }

    pub fn set_volume(volume: u8) -> Result<(), String> {
        let v = volume.min(100);
        let script = format!("set volume output volume {v}");
        run_osascript(&script)
            .map(|_| ())
            .ok_or_else(|| "Could not set system volume.".into())
    }

    pub fn set_muted(muted: bool) -> Result<(), String> {
        let script = format!("set volume output muted {}", if muted { "true" } else { "false" });
        run_osascript(&script)
            .map(|_| ())
            .ok_or_else(|| "Could not toggle system mute.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::extract_youtube_video_id;

    #[test]
    fn extracts_youtube_ids_from_music_and_share_urls() {
        assert_eq!(
            extract_youtube_video_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?list=PL123&v=fJ9rUzIMcZQ#t=10"),
            Some("fJ9rUzIMcZQ".into())
        );
        assert_eq!(
            extract_youtube_video_id("https://youtu.be/3JZ_D3ELwOQ?si=abc"),
            Some("3JZ_D3ELwOQ".into())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/embed/kJQP7kiw5Fk?autoplay=1"),
            Some("kJQP7kiw5Fk".into())
        );
        assert_eq!(extract_youtube_video_id("https://open.spotify.com/track/123"), None);
        assert_eq!(extract_youtube_video_id("https://music.youtube.com/watch?v=short"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn parses_browser_media_tabs_and_thumbnails() {
        let yt = super::macos::parse_browser_media(
            "Chrome",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "(2) Rick Astley - Never Gonna Give You Up - YouTube",
        )
        .unwrap();
        assert_eq!(yt.source, "youtube");
        assert_eq!(yt.title, "Never Gonna Give You Up");
        assert_eq!(yt.artist.as_deref(), Some("Rick Astley"));
        assert_eq!(
            yt.artwork_url.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
        );

        let ytm = super::macos::parse_browser_media(
            "Brave",
            "https://music.youtube.com/watch?v=fJ9rUzIMcZQ&list=RD1",
            "Bohemian Rhapsody - YouTube Music",
        )
        .unwrap();
        assert_eq!(ytm.source, "youtube_music");
        assert_eq!(ytm.title, "Bohemian Rhapsody");
        assert_eq!(
            ytm.artwork_url.as_deref(),
            Some("https://i.ytimg.com/vi/fJ9rUzIMcZQ/hqdefault.jpg")
        );

        assert!(super::macos::parse_browser_media(
            "Safari",
            "https://example.com/docs",
            "Some Website"
        )
        .is_none());
    }
}
