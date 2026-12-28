//! Integration with local music apps (Spotify & Apple Music on macOS).
//!
//! Streaming services protect audio with DRM, so third-party apps cannot rip
//! track files directly into the queue. What works cleanly and legally is:
//! - Reading what is currently playing (title, artist, album, position, state)
//! - Controlling playback (play/pause, next, previous)
//! - Streaming the music app's audio output across SyncSpeaker via system
//!   sound capture (or per-app capture on macOS 14.2+).

use serde::{Deserialize, Serialize};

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
}

/// Query running local music apps (Spotify, Apple Music) for playback state.
#[tauri::command]
pub fn get_music_apps_state() -> Vec<MusicAppState> {
    #[cfg(target_os = "macos")]
    {
        macos::query_all()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// Control a local music app: action is "play_pause", "next", or "prev".
#[tauri::command]
pub fn control_music_app(app_name: String, action: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::control(&app_name, &action)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app_name, action);
        Err("Local music app control is currently implemented on macOS first.".into())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::process::Command;

    use super::MusicAppState;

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

    fn is_running(app_name: &str) -> bool {
        let script = format!(
            "tell application \"System Events\" to (name of processes) contains \"{}\"",
            app_name
        );
        run_osascript(&script).as_deref() == Some("true")
    }

    fn query_app(app_name: &str, duration_scale: f64) -> MusicAppState {
        if !is_running(app_name) {
            return MusicAppState {
                app_name: app_name.into(),
                running: false,
                playing: false,
                title: None,
                artist: None,
                album: None,
                duration_ms: None,
                position_ms: None,
            };
        }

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
try
    set tName to name of current track
    set tArtist to artist of current track
    set tAlbum to album of current track
    set tDur to duration of current track
    set tPos to player position
end try
return pState & (ASCII character 31) & tName & (ASCII character 31) & tArtist & (ASCII character 31) & tAlbum & (ASCII character 31) & (tDur as string) & (ASCII character 31) & (tPos as string)
end tell"#
        );

        let Some(raw) = run_osascript(&script) else {
            return MusicAppState {
                app_name: app_name.into(),
                running: true,
                playing: false,
                title: None,
                artist: None,
                album: None,
                duration_ms: None,
                position_ms: None,
            };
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
        let duration_ms = parts
            .get(4)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|d| (d * duration_scale).max(0.0) as u64);
        let position_ms = parts
            .get(5)
            .and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
            .map(|p| (p * 1000.0).max(0.0) as u64);

        MusicAppState {
            app_name: app_name.into(),
            running: true,
            playing,
            title: opt(1),
            artist: opt(2),
            album: opt(3),
            duration_ms,
            position_ms,
        }
    }

    pub fn query_all() -> Vec<MusicAppState> {
        vec![
            // Spotify returns duration in milliseconds; Apple Music returns seconds.
            query_app("Spotify", 1.0),
            query_app("Music", 1000.0),
        ]
    }

    pub fn control(app_name: &str, action: &str) -> Result<(), String> {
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
}
