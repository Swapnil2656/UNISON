//! Optional free YouTube Data API v3 search integration for YouTube Music.
//!
//! Stores the user's API key locally (`~/.config/unison/youtube.json`, `0600`)
//! and searches music videos (`videoCategoryId=10`) returning direct
//! `https://music.youtube.com/watch?v=<videoId>` links.

use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::music_apps::MusicTrackInfo;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredYoutube {
    api_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeAuthStatus {
    pub configured: bool,
    pub key_preview: String,
}

fn config_path() -> PathBuf {
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(".config").join("unison").join("youtube.json")
}

fn load_config() -> StoredYoutube {
    let Ok(bytes) = std::fs::read(config_path()) else {
        return StoredYoutube::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save_config(cfg: &StoredYoutube) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create config directory: {e}"))?;
    }
    let data = serde_json::to_vec_pretty(cfg)
        .map_err(|e| format!("Could not serialize YouTube config: {e}"))?;
    std::fs::write(&path, data).map_err(|e| format!("Could not save YouTube API key: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn status_from(cfg: &StoredYoutube) -> YoutubeAuthStatus {
    let key = cfg.api_key.trim();
    if key.is_empty() {
        return YoutubeAuthStatus {
            configured: false,
            key_preview: String::new(),
        };
    }
    let preview = if key.len() > 8 {
        format!("{}…{}", &key[..4], &key[key.len() - 4..])
    } else {
        "••••".into()
    };
    YoutubeAuthStatus {
        configured: true,
        key_preview: preview,
    }
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[tauri::command]
pub fn youtube_status() -> YoutubeAuthStatus {
    status_from(&load_config())
}

#[tauri::command]
pub fn youtube_save_key(api_key: String) -> Result<YoutubeAuthStatus, String> {
    let key = api_key.trim().to_string();
    if key.len() < 16
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Enter a valid YouTube Data API v3 key from Google Cloud Console.".into());
    }
    let cfg = StoredYoutube { api_key: key };
    save_config(&cfg)?;
    Ok(status_from(&cfg))
}

#[tauri::command]
pub fn youtube_clear_key() -> Result<YoutubeAuthStatus, String> {
    let cfg = StoredYoutube::default();
    save_config(&cfg)?;
    Ok(status_from(&cfg))
}

fn parse_iso8601_duration_ms(input: &str) -> u64 {
    let s = input.trim();
    let Some(rest) = s.strip_prefix("PT") else {
        return 0;
    };
    let mut num = 0u64;
    let mut total_secs = 0u64;
    for ch in rest.chars() {
        if let Some(d) = ch.to_digit(10) {
            num = num.saturating_mul(10).saturating_add(d as u64);
        } else {
            match ch {
                'H' => total_secs = total_secs.saturating_add(num.saturating_mul(3600)),
                'M' => total_secs = total_secs.saturating_add(num.saturating_mul(60)),
                'S' => total_secs = total_secs.saturating_add(num),
                _ => {}
            }
            num = 0;
        }
    }
    total_secs.saturating_mul(1000)
}

fn fetch_video_durations(key: &str, ids: &[String]) -> std::collections::HashMap<String, u64> {
    let mut map = std::collections::HashMap::new();
    if ids.is_empty() {
        return map;
    }
    let joined = ids.join(",");
    let Ok(out) = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "4",
            "-G",
            "--data-urlencode",
            "part=contentDetails",
            "--data-urlencode",
            &format!("id={joined}"),
            "--data-urlencode",
            &format!("key={key}"),
            "https://www.googleapis.com/youtube/v3/videos",
        ])
        .output()
    else {
        return map;
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return map;
    };
    if let Some(items) = val.get("items").and_then(|v| v.as_array()) {
        for item in items {
            let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let dur = item
                .get("contentDetails")
                .and_then(|c| c.get("duration"))
                .and_then(|d| d.as_str())
                .map(parse_iso8601_duration_ms)
                .unwrap_or(0);
            if dur > 0 {
                map.insert(id.to_string(), dur);
            }
        }
    }
    map
}

/// Synchronous embeddable YouTube music search shared by the Tauri command and
/// the automatic Apple Music non-library cross-platform fallback.
pub(crate) fn search_tracks_sync(query: &str, max_results: u8) -> Result<Vec<MusicTrackInfo>, String> {
    let q = query.trim();
    if q.len() < 2 {
        return Ok(Vec::new());
    }
    let cfg = load_config();
    let key = cfg.api_key.trim();
    if key.is_empty() {
        return Err("YouTube Data API v3 key is not configured.".into());
    }
    let max_str = max_results.clamp(1, 15).to_string();
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "5",
            "-G",
            "--data-urlencode",
            "part=snippet",
            "--data-urlencode",
            "type=video",
            "--data-urlencode",
            "videoEmbeddable=true",
            "--data-urlencode",
            "videoCategoryId=10",
            "--data-urlencode",
            &format!("maxResults={max_str}"),
            "--data-urlencode",
            &format!("q={q}"),
            "--data-urlencode",
            &format!("key={key}"),
            "https://www.googleapis.com/youtube/v3/search",
        ])
        .output()
        .map_err(|e| format!("YouTube search failed: {e}"))?;

    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "Unexpected response from YouTube API.".to_string())?;
    if let Some(err_msg) = val
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("YouTube API error: {err_msg}"));
    }

    let items = val
        .get("items")
        .and_then(|i| i.as_array())
        .cloned()
        .unwrap_or_default();

    let mut raw: Vec<(String, String, Option<String>)> = Vec::new();
    for item in items {
        let Some(video_id) = item
            .get("id")
            .and_then(|id| id.get("videoId"))
            .and_then(|v| v.as_str())
            .map(str::trim)
        else {
            continue;
        };
        if video_id.is_empty()
            || !video_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        let Some(snippet) = item.get("snippet") else {
            continue;
        };
        let Some(title) = snippet
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| decode_html_entities(s.trim()))
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let artist = snippet
            .get("channelTitle")
            .and_then(|c| c.as_str())
            .map(|s| decode_html_entities(s.trim()))
            .filter(|s| !s.is_empty());
        raw.push((video_id.to_string(), title, artist));
    }

    let ids: Vec<String> = raw.iter().map(|(id, _, _)| id.clone()).collect();
    let durations = fetch_video_durations(key, &ids);

    Ok(raw
        .into_iter()
        .map(|(video_id, title, artist)| {
            let duration_ms = durations.get(&video_id).copied().unwrap_or(0);
            MusicTrackInfo {
                title,
                artist,
                source: "youtube_music".into(),
                uri: format!("https://music.youtube.com/watch?v={video_id}"),
                duration_ms,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn youtube_search_tracks(query: String) -> Result<Vec<MusicTrackInfo>, String> {
    let q = query.trim().to_string();
    if q.len() < 2 {
        return Ok(Vec::new());
    }
    tokio::task::spawn_blocking(move || search_tracks_sync(&q, 8))
        .await
        .map_err(|e| format!("YouTube search task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_html_entities_in_youtube_titles() {
        assert_eq!(decode_html_entities("Rock &amp; Roll &#39;99"), "Rock & Roll '99");
        assert_eq!(decode_html_entities("&quot;Live&quot;"), "\"Live\"");
    }

    #[test]
    fn parses_iso8601_youtube_durations() {
        assert_eq!(parse_iso8601_duration_ms("PT3M29S"), 209_000);
        assert_eq!(parse_iso8601_duration_ms("PT1H2M3S"), 3_723_000);
        assert_eq!(parse_iso8601_duration_ms("PT45S"), 45_000);
        assert_eq!(parse_iso8601_duration_ms("invalid"), 0);
    }
}
