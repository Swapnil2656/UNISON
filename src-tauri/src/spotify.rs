//! Free Spotify OAuth PKCE integration (no backend, no client secret).
//!
//! Lets users paste a free Spotify Developer Client ID once, sign in via the
//! standard loopback redirect (`http://127.0.0.1:43821/callback`), and search
//! Spotify directly for real playable `spotify:track:<id>` URIs. Playback runs
//! silently in the background via AppleScript so it works on **both Free and
//! Premium** Spotify accounts and keeps Unison in focus.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::music_apps::MusicTrackInfo;

pub const REDIRECT_PORT: u16 = 43821;
pub const REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";
const SCOPES: &str = "user-read-playback-state";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredAuth {
    client_id: String,
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_at_unix: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpotifyAuthStatus {
    pub connected: bool,
    pub client_id: String,
    pub redirect_uri: String,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn auth_path() -> PathBuf {
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(".config").join("unison").join("spotify.json")
}

fn load_auth() -> StoredAuth {
    let path = auth_path();
    let Ok(bytes) = std::fs::read(&path) else {
        return StoredAuth::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save_auth(auth: &StoredAuth) -> Result<(), String> {
    let path = auth_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create config directory: {e}"))?;
    }
    let data = serde_json::to_vec_pretty(auth)
        .map_err(|e| format!("Could not serialize Spotify auth: {e}"))?;
    std::fs::write(&path, data).map_err(|e| format!("Could not save Spotify auth: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn code_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn generate_verifier() -> String {
    // 3x UUID v4 hex = 96 URL-safe ASCII characters (RFC 7636 allows 43..=128)
    format!(
        "{}{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

fn status_from(auth: &StoredAuth) -> SpotifyAuthStatus {
    let connected = auth.access_token.is_some() || auth.refresh_token.is_some();
    SpotifyAuthStatus {
        connected,
        client_id: auth.client_id.clone(),
        redirect_uri: REDIRECT_URI.to_string(),
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_query_param(request_line: &str, key: &str) -> Option<String> {
    let path = request_line.split_whitespace().nth(1)?;
    let query = path.split_once('?')?.1;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn exchange_token_form(form_pairs: &[(&str, &str)]) -> Result<(String, Option<String>, u64), String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        "10",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/x-www-form-urlencoded",
    ]);
    for (k, v) in form_pairs {
        cmd.arg("--data-urlencode").arg(format!("{k}={v}"));
    }
    cmd.arg("https://accounts.spotify.com/api/token");

    let out = cmd
        .output()
        .map_err(|e| format!("Could not reach Spotify token server: {e}"))?;
    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "Unexpected response from Spotify token server.".to_string())?;
    if let Some(err) = val.get("error").and_then(|e| e.as_str()) {
        let desc = val
            .get("error_description")
            .and_then(|d| d.as_str())
            .unwrap_or(err);
        return Err(format!("Spotify auth error: {desc}"));
    }
    let access = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Spotify response did not include an access token.".to_string())?
        .to_string();
    let refresh = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let expires_in = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(3600);
    Ok((access, refresh, now_unix() + expires_in))
}

fn get_valid_access_token() -> Result<String, String> {
    let mut auth = load_auth();
    if auth.client_id.is_empty() {
        return Err("Spotify Client ID is not configured.".into());
    }
    if let Some(token) = &auth.access_token {
        if auth.expires_at_unix > now_unix() + 60 {
            return Ok(token.clone());
        }
    }
    let refresh = auth
        .refresh_token
        .clone()
        .ok_or_else(|| "Spotify session expired — reconnect Spotify.".to_string())?;
    let (access, new_refresh, expires_at) = exchange_token_form(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", &refresh),
        ("client_id", &auth.client_id),
    ])?;
    auth.access_token = Some(access.clone());
    if new_refresh.is_some() {
        auth.refresh_token = new_refresh;
    }
    auth.expires_at_unix = expires_at;
    let _ = save_auth(&auth);
    Ok(access)
}

fn open_browser_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        Err("Spotify browser sign-in is currently implemented on macOS first.".into())
    }
}

fn callback_html(ok: bool, message: &str) -> String {
    let accent = if ok { "#22e58b" } else { "#ff2d55" };
    let title = if ok { "Spotify Connected" } else { "Connection Failed" };
    let body = format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{title}</title></head>\
         <body style='margin:0;height:100vh;background:#000;color:#fff;display:flex;align-items:center;\
         justify-content:center;font-family:-apple-system,system-ui,sans-serif'>\
         <div style='border:1px solid {accent};padding:32px 36px;max-width:420px;text-align:center'>\
         <div style='font-family:monospace;font-size:11px;letter-spacing:.16em;color:{accent};text-transform:uppercase'>Unison</div>\
         <h1 style='margin:10px 0 8px;font-size:22px'>{title}</h1>\
         <p style='margin:0;color:rgba(255,255,255,.7);font-size:14px'>{message}</p>\
         </div></body></html>"
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Return current Spotify OAuth connection state.
#[tauri::command]
pub fn spotify_status() -> SpotifyAuthStatus {
    status_from(&load_auth())
}

/// Disconnect Spotify while keeping the saved Client ID for quick reconnect.
#[tauri::command]
pub fn spotify_disconnect() -> Result<SpotifyAuthStatus, String> {
    let mut auth = load_auth();
    auth.access_token = None;
    auth.refresh_token = None;
    auth.expires_at_unix = 0;
    save_auth(&auth)?;
    Ok(status_from(&auth))
}

/// Run the official Spotify OAuth PKCE browser sign-in flow and store tokens locally.
#[tauri::command]
pub async fn spotify_connect(client_id: String) -> Result<SpotifyAuthStatus, String> {
    let cid = client_id.trim().to_string();
    if cid.len() < 16 || !cid.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Enter a valid Spotify Client ID from developer.spotify.com/dashboard.".into());
    }

    let verifier = generate_verifier();
    let challenge = code_challenge_s256(&verifier);
    let expected_state = Uuid::new_v4().simple().to_string();

    let listener = TcpListener::bind(("127.0.0.1", REDIRECT_PORT))
        .await
        .map_err(|e| {
            format!("Could not bind local callback port {REDIRECT_PORT} ({e}). Close any other login attempt and retry.")
        })?;

    let auth_url = format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&state={}&code_challenge_method=S256&code_challenge={}",
        percent_encode(&cid),
        percent_encode(SCOPES),
        percent_encode(REDIRECT_URI),
        percent_encode(&expected_state),
        percent_encode(&challenge),
    );
    open_browser_url(&auth_url)?;

    let accepted = tokio::time::timeout(Duration::from_secs(120), listener.accept())
        .await
        .map_err(|_| "Timed out waiting for Spotify sign-in (2 min).".to_string())?
        .map_err(|e| format!("Callback listener error: {e}"))?;
    let (mut stream, _) = accepted;

    let mut buf = vec![0u8; 4096];
    let n = stream
        .read(&mut buf)
        .await
        .map_err(|e| format!("Failed reading Spotify callback: {e}"))?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");

    if let Some(err) = extract_query_param(first_line, "error") {
        let html = callback_html(false, "Authorization was cancelled. You can close this tab.");
        let _ = stream.write_all(html.as_bytes()).await;
        return Err(format!("Spotify authorization cancelled ({err})."));
    }

    let got_state = extract_query_param(first_line, "state").unwrap_or_default();
    if got_state != expected_state {
        let html = callback_html(false, "Security state mismatch. Please try connecting again.");
        let _ = stream.write_all(html.as_bytes()).await;
        return Err("Spotify callback state mismatch.".into());
    }

    let code = match extract_query_param(first_line, "code") {
        Some(c) if !c.is_empty() => c,
        _ => {
            let html = callback_html(false, "Missing authorization code.");
            let _ = stream.write_all(html.as_bytes()).await;
            return Err("Spotify callback did not contain a code.".into());
        }
    };

    let exchanged = tokio::task::spawn_blocking(move || {
        exchange_token_form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", &cid),
            ("code_verifier", &verifier),
        ])
        .map(|res| (cid, res))
    })
    .await
    .map_err(|e| format!("Token exchange task failed: {e}"))?;

    match exchanged {
        Ok((cid, (access, refresh, expires_at))) => {
            let auth = StoredAuth {
                client_id: cid,
                access_token: Some(access),
                refresh_token: refresh,
                expires_at_unix: expires_at,
            };
            save_auth(&auth)?;
            let html = callback_html(true, "You can close this tab and search Spotify directly inside Unison.");
            let _ = stream.write_all(html.as_bytes()).await;
            Ok(status_from(&auth))
        }
        Err(e) => {
            let html = callback_html(false, "Could not finish sign-in. Return to Unison to retry.");
            let _ = stream.write_all(html.as_bytes()).await;
            Err(e)
        }
    }
}

/// Synchronous Spotify track search shared by the Tauri command and the
/// automatic Apple Music non-library cross-platform fallback.
pub(crate) fn search_tracks_sync(query: &str, limit: u8) -> Result<Vec<MusicTrackInfo>, String> {
    let q = query.trim();
    if q.len() < 2 {
        return Ok(Vec::new());
    }
    let token = get_valid_access_token()?;
    let limit_str = limit.clamp(1, 20).to_string();
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "5",
            "-H",
            &format!("Authorization: Bearer {token}"),
            "-G",
            "--data-urlencode",
            &format!("q={q}"),
            "--data-urlencode",
            "type=track",
            "--data-urlencode",
            &format!("limit={limit_str}"),
            "https://api.spotify.com/v1/search",
        ])
        .output()
        .map_err(|e| format!("Spotify search failed: {e}"))?;

    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "Unexpected response from Spotify search API.".to_string())?;
    if let Some(err_msg) = val
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("Spotify search error: {err_msg}"));
    }

    let items = val
        .get("tracks")
        .and_then(|t| t.get("items"))
        .and_then(|i| i.as_array())
        .cloned()
        .unwrap_or_default();

    Ok(items
        .into_iter()
        .filter_map(|item| {
            let title = item.get("name")?.as_str()?.trim().to_string();
            let uri = item.get("uri")?.as_str()?.trim().to_string();
            if title.is_empty() || !uri.starts_with("spotify:track:") {
                return None;
            }
            let artist = item
                .get("artists")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|s| !s.is_empty());
            let duration_ms = item.get("duration_ms").and_then(|d| d.as_u64()).unwrap_or(0);
            Some(MusicTrackInfo {
                title,
                artist,
                source: "spotify".into(),
                uri,
                duration_ms,
            })
        })
        .collect())
}

/// Search Spotify Web API directly for real playable `spotify:track:<id>` URIs.
#[tauri::command]
pub async fn spotify_search_tracks(query: String) -> Result<Vec<MusicTrackInfo>, String> {
    let q = query.trim().to_string();
    if q.len() < 2 {
        return Ok(Vec::new());
    }
    tokio::task::spawn_blocking(move || search_tracks_sync(&q, 8))
        .await
        .map_err(|e| format!("Spotify search task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636_vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(code_challenge_s256(verifier), expected);
    }

    #[test]
    fn query_param_parser_decodes_code_and_state() {
        let line = "GET /callback?code=abc123&state=xyz%209 HTTP/1.1";
        assert_eq!(extract_query_param(line, "code").as_deref(), Some("abc123"));
        assert_eq!(extract_query_param(line, "state").as_deref(), Some("xyz 9"));
        assert!(extract_query_param(line, "error").is_none());
    }
}
