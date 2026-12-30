//! Saved playlists (local `~/.config/unison/playlists.json`) and Community
//! playlist sharing/discovery via the Unison relay server (`/api/playlists`).

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use syncspeaker_protocol::QueueSnapshot;
use uuid::Uuid;

use crate::commands::{device_name, DEFAULT_WSS_RELAY_URL};
use crate::queue;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlaylistTrack {
    pub title: String,
    #[serde(default)]
    pub artist: Option<String>,
    pub source: String,
    pub uri: String,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedPlaylist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub author: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub created_at_unix: u64,
    pub tracks: Vec<PlaylistTrack>,
    #[serde(default)]
    pub published_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommunityPlaylistDto {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub author: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub likes: u64,
    #[serde(default)]
    pub liked_by_me: bool,
    pub created_at_unix: u64,
    pub tracks: Vec<PlaylistTrack>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LikeToggleResponse {
    pub likes: u64,
    pub liked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommunityFeedResponse {
    pub playlists: Vec<CommunityPlaylistDto>,
    pub online: bool,
    pub endpoint: String,
    pub note: Option<String>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn playlists_path() -> PathBuf {
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(".config").join("unison").join("playlists.json")
}

/// Persistent anonymous per-device ID used so Community likes toggle cleanly
/// (1 like per device) without requiring user accounts.
fn voter_id() -> String {
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = base.join(".config").join("unison").join("voter_id");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 16 {
            return trimmed.to_string();
        }
    }
    let id = format!("u-{}", Uuid::new_v4().simple());
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&path, &id).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
    id
}

fn load_saved() -> Vec<SavedPlaylist> {
    let Ok(bytes) = std::fs::read(playlists_path()) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn persist_saved(items: &[SavedPlaylist]) -> Result<(), String> {
    let path = playlists_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create config directory: {e}"))?;
    }
    let data = serde_json::to_vec_pretty(items)
        .map_err(|e| format!("Could not serialize playlists: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data).map_err(|e| format!("Could not write playlists: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Could not save playlists: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub(crate) fn ws_to_http_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    let base = if trimmed.is_empty() {
        DEFAULT_WSS_RELAY_URL
    } else {
        trimmed
    };
    if let Some(rest) = base.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = base.strip_prefix("ws://") {
        format!("http://{rest}")
    } else {
        base.to_string()
    }
}

pub(crate) fn split_display_title(display: &str) -> (String, Option<String>) {
    if let Some((t, a)) = display.split_once(" — ") {
        let title = t.trim().to_string();
        let artist = a.trim().to_string();
        return (title, (!artist.is_empty()).then_some(artist));
    }
    (display.trim().to_string(), None)
}

fn clean_tags(tags: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in tags {
        let t: String = raw
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_control())
            .take(24)
            .collect();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
        if out.len() >= 6 {
            break;
        }
    }
    out
}

fn is_playable_uri(uri: &str) -> bool {
    let u = uri.trim();
    !u.is_empty()
        && u.len() <= 1024
        && (u.starts_with("spotify:") || u.starts_with("music:") || u.starts_with("https://"))
}

// ─────────────────────────────────────────────────────────────────────────
// Local Saved Playlists Commands
// ─────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn list_saved_playlists() -> Vec<SavedPlaylist> {
    let mut items = load_saved();
    items.sort_by(|a, b| b.created_at_unix.cmp(&a.created_at_unix));
    items
}

#[tauri::command]
pub fn save_queue_as_playlist(
    name: String,
    description: Option<String>,
    author: Option<String>,
    tags: Option<Vec<String>>,
) -> Result<SavedPlaylist, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Enter a playlist name.".into());
    }
    let snapshot = queue::get_queue();
    let tracks: Vec<PlaylistTrack> = snapshot
        .items
        .into_iter()
        .filter(|i| is_playable_uri(&i.file_name))
        .map(|i| {
            let (title, artist) = split_display_title(&i.title);
            PlaylistTrack {
                title,
                artist,
                source: i.source,
                uri: i.file_name,
                duration_ms: i.duration_ms,
            }
        })
        .collect();

    if tracks.is_empty() {
        return Err("Your queue has no Spotify, Apple Music, or YouTube Music tracks to save yet.".into());
    }

    let playlist = SavedPlaylist {
        id: Uuid::new_v4().to_string(),
        name: clean_name.chars().take(80).collect(),
        description: description
            .unwrap_or_default()
            .trim()
            .chars()
            .take(240)
            .collect(),
        author: author
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty())
            .unwrap_or_else(device_name),
        tags: clean_tags(tags.unwrap_or_default()),
        created_at_unix: now_unix(),
        tracks,
        published_id: None,
        delete_token: None,
    };

    let mut items = load_saved();
    items.insert(0, playlist.clone());
    persist_saved(&items)?;
    Ok(playlist)
}

#[tauri::command]
pub fn save_community_playlist_locally(playlist: CommunityPlaylistDto) -> Result<SavedPlaylist, String> {
    let mut items = load_saved();
    if let Some(existing) = items
        .iter()
        .find(|p| p.published_id.as_deref() == Some(playlist.id.as_str()))
    {
        return Ok(existing.clone());
    }
    let saved = SavedPlaylist {
        id: Uuid::new_v4().to_string(),
        name: playlist.name.trim().chars().take(80).collect(),
        description: playlist.description.trim().chars().take(240).collect(),
        author: playlist.author.trim().chars().take(48).collect(),
        tags: clean_tags(playlist.tags),
        created_at_unix: now_unix(),
        tracks: playlist
            .tracks
            .into_iter()
            .filter(|t| is_playable_uri(&t.uri))
            .collect(),
        published_id: Some(playlist.id),
        delete_token: None,
    };
    if saved.tracks.is_empty() {
        return Err("This playlist has no playable tracks.".into());
    }
    items.insert(0, saved.clone());
    persist_saved(&items)?;
    Ok(saved)
}

#[tauri::command]
pub fn delete_saved_playlist(id: String) -> Result<(), String> {
    let mut items = load_saved();
    items.retain(|p| p.id != id);
    persist_saved(&items)
}

#[tauri::command]
pub async fn load_tracks_to_queue(
    tracks: Vec<PlaylistTrack>,
    replace: bool,
    auto_play: bool,
) -> Result<QueueSnapshot, String> {
    let playable: Vec<PlaylistTrack> = tracks
        .into_iter()
        .filter(|t| !t.title.trim().is_empty() && is_playable_uri(&t.uri))
        .collect();
    if playable.is_empty() {
        return Err("This playlist has no playable tracks.".into());
    }

    if replace {
        queue::queue_action(syncspeaker_protocol::QueueCommand::Clear).await?;
    }

    let mut snap = queue::get_queue();
    let first_added_index = if replace { 0 } else { snap.items.len() };
    for tr in playable {
        snap = queue::queue_add_music_track(
            tr.title,
            tr.artist,
            tr.source,
            tr.uri,
            tr.duration_ms,
        )
        .await?;
    }

    if auto_play {
        if let Some(first) = snap.items.get(first_added_index) {
            let _ = queue::queue_action(syncspeaker_protocol::QueueCommand::Jump {
                id: first.id.clone(),
            })
            .await;
            snap = queue::get_queue();
        }
    }
    Ok(snap)
}

#[tauri::command]
pub async fn load_saved_playlist_to_queue(
    id: String,
    replace: bool,
    auto_play: bool,
) -> Result<QueueSnapshot, String> {
    let tracks = load_saved()
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "Saved playlist not found.".to_string())?
        .tracks;
    load_tracks_to_queue(tracks, replace, auto_play).await
}

// ─────────────────────────────────────────────────────────────────────────
// Community Relay Client Commands
// ─────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn community_list_playlists(
    relay_url: Option<String>,
    query: Option<String>,
    tag: Option<String>,
    sort: Option<String>,
) -> CommunityFeedResponse {
    let base = ws_to_http_base(relay_url.as_deref().unwrap_or(""));
    let endpoint = format!("{base}/api/playlists");
    let q = query.unwrap_or_default();
    let t = tag.unwrap_or_default();
    let s = sort.unwrap_or_else(|| "new".into());
    let vid = voter_id();

    tokio::task::spawn_blocking(move || {
        let out = Command::new("curl")
            .args([
                "-sS",
                "--max-time",
                "12",
                "-w",
                "\n%{http_code}",
                "-G",
                "--data-urlencode",
                &format!("q={q}"),
                "--data-urlencode",
                &format!("tag={t}"),
                "--data-urlencode",
                &format!("sort={s}"),
                "--data-urlencode",
                &format!("voter_id={vid}"),
                &endpoint,
            ])
            .output();

        let Ok(out) = out else {
            return CommunityFeedResponse {
                playlists: Vec::new(),
                online: false,
                endpoint,
                note: Some("Could not reach the Unison community server right now.".into()),
            };
        };

        let raw = String::from_utf8_lossy(&out.stdout);
        let (body, code) = raw
            .rsplit_once('\n')
            .map(|(b, c)| (b.trim(), c.trim()))
            .unwrap_or(("", ""));

        if code == "404" {
            return CommunityFeedResponse {
                playlists: Vec::new(),
                online: false,
                endpoint,
                note: Some("Community API isn't live on this relay server yet — redeploy your relay to enable global discovery. Your saved playlists still work locally!".into()),
            };
        }
        if code != "200" {
            return CommunityFeedResponse {
                playlists: Vec::new(),
                online: false,
                endpoint,
                note: Some("Community server is waking up or unreachable. Try Refresh in a few seconds.".into()),
            };
        }

        let playlists = serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v.get("playlists").cloned())
            .and_then(|p| serde_json::from_value::<Vec<CommunityPlaylistDto>>(p).ok())
            .unwrap_or_default();

        CommunityFeedResponse {
            playlists,
            online: true,
            endpoint,
            note: None,
        }
    })
    .await
    .unwrap_or_else(|_| CommunityFeedResponse {
        playlists: Vec::new(),
        online: false,
        endpoint: String::new(),
        note: Some("Community request failed.".into()),
    })
}

#[tauri::command]
pub async fn community_publish_playlist(
    playlist_id: String,
    relay_url: Option<String>,
) -> Result<SavedPlaylist, String> {
    let base = ws_to_http_base(relay_url.as_deref().unwrap_or(""));
    let endpoint = format!("{base}/api/playlists");

    let mut items = load_saved();
    let target = items
        .iter()
        .find(|p| p.id == playlist_id)
        .cloned()
        .ok_or_else(|| "Saved playlist not found.".to_string())?;

    let payload = serde_json::json!({
        "name": target.name,
        "description": target.description,
        "author": target.author,
        "tags": target.tags,
        "tracks": target.tracks,
    })
    .to_string();

    let (published_id, delete_token) = tokio::task::spawn_blocking(move || {
        let out = Command::new("curl")
            .args([
                "-sS",
                "--max-time",
                "15",
                "-w",
                "\n%{http_code}",
                "-X",
                "POST",
                "-H",
                "Content-Type: application/json",
                "-d",
                &payload,
                &endpoint,
            ])
            .output()
            .map_err(|e| format!("Could not reach community server: {e}"))?;

        let raw = String::from_utf8_lossy(&out.stdout);
        let (body, code) = raw
            .rsplit_once('\n')
            .map(|(b, c)| (b.trim(), c.trim()))
            .unwrap_or(("", ""));

        if code == "404" {
            return Err("Community API isn't deployed on your relay server yet. Your playlist is saved safely on this Mac — redeploy the relay and click Share again.".into());
        }
        if code != "201" && code != "200" {
            let err_msg = serde_json::from_str::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| "Community server could not accept this playlist right now.".into());
            return Err(err_msg);
        }

        let val: serde_json::Value = serde_json::from_str(body)
            .map_err(|_| "Unexpected response from community server.".to_string())?;
        let pub_id = val
            .get("playlist")
            .and_then(|p| p.get("id"))
            .and_then(|id| id.as_str())
            .ok_or_else(|| "Server did not return a playlist ID.".to_string())?
            .to_string();
        let token = val
            .get("delete_token")
            .and_then(|t| t.as_str())
            .map(str::to_string);
        Ok((pub_id, token))
    })
    .await
    .map_err(|e| format!("Upload task failed: {e}"))??;

    let updated = if let Some(entry) = items.iter_mut().find(|p| p.id == playlist_id) {
        entry.published_id = Some(published_id);
        entry.delete_token = delete_token;
        entry.clone()
    } else {
        return Err("Saved playlist was removed during upload.".into());
    };
    persist_saved(&items)?;
    Ok(updated)
}

#[tauri::command]
pub async fn community_like_playlist(
    id: String,
    relay_url: Option<String>,
) -> Result<LikeToggleResponse, String> {
    let base = ws_to_http_base(relay_url.as_deref().unwrap_or(""));
    let endpoint = format!("{base}/api/playlists/{id}/like");
    let vid = voter_id();
    let payload = serde_json::json!({ "voter_id": vid }).to_string();
    tokio::task::spawn_blocking(move || {
        let out = Command::new("curl")
            .args([
                "-sS",
                "--max-time",
                "10",
                "-X",
                "POST",
                "-H",
                "Content-Type: application/json",
                "-d",
                &payload,
                &endpoint,
            ])
            .output()
            .map_err(|e| format!("Could not like playlist: {e}"))?;
        let val: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|_| "Could not reach community server.".to_string())?;
        let likes = val
            .get("likes")
            .and_then(|l| l.as_u64())
            .ok_or_else(|| "Playlist not found.".to_string())?;
        let liked = val.get("liked").and_then(|b| b.as_bool()).unwrap_or(true);
        Ok(LikeToggleResponse { likes, liked })
    })
    .await
    .map_err(|e| format!("Like task failed: {e}"))?
}

#[tauri::command]
pub async fn community_unpublish_playlist(
    playlist_id: String,
    relay_url: Option<String>,
) -> Result<SavedPlaylist, String> {
    let base = ws_to_http_base(relay_url.as_deref().unwrap_or(""));
    let mut items = load_saved();
    let (pub_id, token) = {
        let entry = items
            .iter()
            .find(|p| p.id == playlist_id)
            .ok_or_else(|| "Saved playlist not found.".to_string())?;
        (
            entry.published_id.clone(),
            entry.delete_token.clone().unwrap_or_default(),
        )
    };

    if let Some(pid) = pub_id {
        if !token.is_empty() {
            let endpoint = format!("{base}/api/playlists/{pid}");
            let _ = tokio::task::spawn_blocking(move || {
                Command::new("curl")
                    .args([
                        "-sS",
                        "--max-time",
                        "10",
                        "-X",
                        "DELETE",
                        "-H",
                        &format!("X-Delete-Token: {token}"),
                        &endpoint,
                    ])
                    .output()
            })
            .await;
        }
    }

    let updated = if let Some(entry) = items.iter_mut().find(|p| p.id == playlist_id) {
        entry.published_id = None;
        entry.delete_token = None;
        entry.clone()
    } else {
        return Err("Saved playlist not found.".into());
    };
    persist_saved(&items)?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_ws_relay_url_to_http_base() {
        assert_eq!(
            ws_to_http_base("wss://syncspeaker-relay.onrender.com/"),
            "https://syncspeaker-relay.onrender.com"
        );
        assert_eq!(ws_to_http_base("ws://127.0.0.1:8080"), "http://127.0.0.1:8080");
        assert_eq!(ws_to_http_base(""), "https://syncspeaker-relay.onrender.com");
    }

    #[test]
    fn splits_display_title_and_artist() {
        assert_eq!(
            split_display_title("Cradles — Sub Urban"),
            ("Cradles".into(), Some("Sub Urban".into()))
        );
        assert_eq!(split_display_title("Instrumental"), ("Instrumental".into(), None));
    }

    #[test]
    fn cleans_and_deduplicates_tags() {
        assert_eq!(
            clean_tags(vec!["Party".into(), "party".into(), "  Chill  ".into(), "".into()]),
            vec!["party", "chill"]
        );
    }
}
