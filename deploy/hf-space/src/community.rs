//! Community playlist HTTP API hosted alongside the WebSocket relay.
//!
//! Storage backend:
//! - When `DATABASE_URL` is set (recommended: free Neon Postgres, 512 MB ≈ 100k+
//!   playlists), all community playlists persist in Postgres over pure-Rust TLS
//!   (`rustls`) with automatic schema creation and automatic reconnect.
//! - When `DATABASE_URL` is unset (local dev/tests), falls back to a local JSON
//!   file (`COMMUNITY_STORE_PATH`, default `./community_playlists.json`).
//!
//! Endpoints:
//! - `GET    /api/playlists?q=&tag=&sort=new|top`
//! - `POST   /api/playlists`
//! - `POST   /api/playlists/<id>/like`
//! - `DELETE /api/playlists/<id>` (requires matching `X-Delete-Token` header)

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::RwLock;
use tracing::{info, warn};
use uuid::Uuid;

const MAX_LOCAL_PLAYLISTS: usize = 250;
const MAX_LIST_RESULTS: i64 = 100;
const MAX_TRACKS_PER_PLAYLIST: usize = 100;
const MAX_HTTP_BODY: usize = 64 * 1024;
const MAX_TAGS: usize = 6;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS community_playlists (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    author          TEXT NOT NULL DEFAULT 'Listener',
    tags            JSONB NOT NULL DEFAULT '[]'::jsonb,
    tracks          JSONB NOT NULL,
    likes           BIGINT NOT NULL DEFAULT 0,
    created_at_unix BIGINT NOT NULL,
    delete_token    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS community_playlist_likes (
    playlist_id     TEXT NOT NULL REFERENCES community_playlists(id) ON DELETE CASCADE,
    voter_id        TEXT NOT NULL,
    PRIMARY KEY (playlist_id, voter_id)
);
CREATE INDEX IF NOT EXISTS idx_community_playlists_created
    ON community_playlists (created_at_unix DESC);
CREATE INDEX IF NOT EXISTS idx_community_playlists_likes
    ON community_playlists (likes DESC, created_at_unix DESC);
"#;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommunityTrack {
    pub title: String,
    #[serde(default)]
    pub artist: Option<String>,
    pub source: String,
    pub uri: String,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommunityPlaylist {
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
    pub tracks: Vec<CommunityTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredEntry {
    playlist: CommunityPlaylist,
    #[serde(default)]
    delete_token: String,
    #[serde(default)]
    liked_by: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct PublishRequest {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    tags: Vec<String>,
    tracks: Vec<CommunityTrack>,
}

#[derive(Clone)]
enum Backend {
    Postgres {
        database_url: String,
        client: Arc<RwLock<Option<tokio_postgres::Client>>>,
    },
    File {
        inner: Arc<Mutex<Vec<StoredEntry>>>,
        path: PathBuf,
    },
}

#[derive(Clone)]
pub struct CommunityStore {
    backend: Backend,
}

impl Default for CommunityStore {
    fn default() -> Self {
        if let Ok(raw_url) = std::env::var("DATABASE_URL") {
            let trimmed = raw_url.trim();
            if !trimmed.is_empty() {
                return Self::with_postgres(trimmed.to_string());
            }
        }
        Self::new(
            std::env::var_os("COMMUNITY_STORE_PATH")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("community_playlists.json")),
        )
    }
}

/// Strip `channel_binding=...` from Neon URLs because `tokio-postgres` performs
/// TLS directly via `rustls` and rejects unsupported libpq parameters.
fn sanitize_database_url(raw: &str) -> String {
    let Some((base, query)) = raw.split_once('?') else {
        return raw.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|p| {
            let key = p.split('=').next().unwrap_or(p).trim().to_ascii_lowercase();
            !p.is_empty() && key != "channel_binding"
        })
        .collect();
    if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

async fn connect_postgres(database_url: &str) -> Result<tokio_postgres::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let root_store =
        rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls_config = rustls::ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();
    let tls = tokio_postgres_rustls::MakeRustlsConnect::new(tls_config);

    let clean_url = sanitize_database_url(database_url);
    let (client, connection) = tokio_postgres::connect(&clean_url, tls)
        .await
        .map_err(|e| format!("Postgres connect failed: {e}"))?;

    tokio::spawn(async move {
        if let Err(e) = connection.await {
            warn!("Postgres connection closed: {e}");
        }
    });

    client
        .batch_execute(SCHEMA_SQL)
        .await
        .map_err(|e| format!("Postgres schema init failed: {e}"))?;

    info!("Community playlist store connected to Postgres");
    Ok(client)
}

impl CommunityStore {
    pub fn new(path: PathBuf) -> Self {
        let initial = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<StoredEntry>>(&bytes).ok())
            .unwrap_or_default();
        Self {
            backend: Backend::File {
                inner: Arc::new(Mutex::new(initial)),
                path,
            },
        }
    }

    pub fn with_postgres(database_url: String) -> Self {
        let store = Self {
            backend: Backend::Postgres {
                database_url,
                client: Arc::new(RwLock::new(None)),
            },
        };
        // Eagerly initialize table schema in the background on relay startup.
        let eager = store.clone();
        tokio::spawn(async move {
            if let Err(e) = eager.ensure_pg_client().await {
                warn!("Initial Postgres connection attempt failed (will retry on request): {e}");
            }
        });
        store
    }

    pub fn storage_kind(&self) -> &'static str {
        match &self.backend {
            Backend::Postgres { .. } => "postgres",
            Backend::File { .. } => "file",
        }
    }

    async fn ensure_pg_client(&self) -> Result<(), String> {
        let Backend::Postgres { database_url, client } = &self.backend else {
            return Ok(());
        };
        {
            let guard = client.read().await;
            if guard.as_ref().is_some_and(|c| !c.is_closed()) {
                return Ok(());
            }
        }
        let mut guard = client.write().await;
        if guard.as_ref().is_some_and(|c| !c.is_closed()) {
            return Ok(());
        }
        let new_client = connect_postgres(database_url).await?;
        *guard = Some(new_client);
        Ok(())
    }

    fn persist_file(path: &PathBuf, entries: &[StoredEntry]) {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_vec(entries) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }

    async fn list(
        &self,
        query: &str,
        tag: &str,
        sort: &str,
        voter_id: &str,
    ) -> Result<Vec<CommunityPlaylist>, String> {
        let q = query.trim().to_ascii_lowercase();
        let t = tag.trim().to_ascii_lowercase();
        let voter = clean_voter_id(voter_id);

        match &self.backend {
            Backend::Postgres { client, .. } => {
                self.ensure_pg_client().await?;
                let guard = client.read().await;
                let pg = guard.as_ref().ok_or("Database unavailable.")?;

                let order_sql = if sort == "top" {
                    "ORDER BY p.likes DESC, p.created_at_unix DESC"
                } else {
                    "ORDER BY p.created_at_unix DESC"
                };
                let like_pattern = format!("%{q}%");
                let sql = format!(
                    "SELECT p.id, p.name, p.description, p.author, p.tags, p.tracks, p.likes, p.created_at_unix,
                            ($5 <> '' AND EXISTS (
                                SELECT 1 FROM community_playlist_likes l
                                WHERE l.playlist_id = p.id AND l.voter_id = $5
                            )) AS liked_by_me
                     FROM community_playlists p
                     WHERE ($1 = '' OR EXISTS (
                            SELECT 1 FROM jsonb_array_elements_text(p.tags) tg
                            WHERE lower(tg) = $1
                        ))
                       AND ($2 = '' OR lower(p.name) LIKE $3
                            OR lower(p.description) LIKE $3
                            OR lower(p.author) LIKE $3
                            OR lower(p.tags::text) LIKE $3
                            OR lower(p.tracks::text) LIKE $3)
                     {order_sql}
                     LIMIT $4"
                );
                let rows = pg
                    .query(&sql, &[&t, &q, &like_pattern, &MAX_LIST_RESULTS, &voter])
                    .await
                    .map_err(|e| format!("Database query failed: {e}"))?;

                Ok(rows
                    .into_iter()
                    .map(|row| {
                        let tags_val: serde_json::Value = row.get(4);
                        let tracks_val: serde_json::Value = row.get(5);
                        CommunityPlaylist {
                            id: row.get(0),
                            name: row.get(1),
                            description: row.get(2),
                            author: row.get(3),
                            tags: serde_json::from_value(tags_val).unwrap_or_default(),
                            tracks: serde_json::from_value(tracks_val).unwrap_or_default(),
                            likes: row.get::<_, i64>(6).max(0) as u64,
                            created_at_unix: row.get::<_, i64>(7).max(0) as u64,
                            liked_by_me: row.get(8),
                        }
                    })
                    .collect())
            }
            Backend::File { inner, .. } => {
                let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                let mut out: Vec<CommunityPlaylist> = guard
                    .iter()
                    .filter(|e| {
                        let p = &e.playlist;
                        if !t.is_empty() && !p.tags.iter().any(|x| x.to_ascii_lowercase() == t) {
                            return false;
                        }
                        if q.is_empty() {
                            return true;
                        }
                        p.name.to_ascii_lowercase().contains(&q)
                            || p.description.to_ascii_lowercase().contains(&q)
                            || p.author.to_ascii_lowercase().contains(&q)
                            || p.tags.iter().any(|x| x.to_ascii_lowercase().contains(&q))
                            || p.tracks.iter().any(|tr| {
                                tr.title.to_ascii_lowercase().contains(&q)
                                    || tr
                                        .artist
                                        .as_deref()
                                        .is_some_and(|a| a.to_ascii_lowercase().contains(&q))
                            })
                    })
                    .map(|e| {
                        let mut p = e.playlist.clone();
                        p.liked_by_me = !voter.is_empty() && e.liked_by.iter().any(|v| v == &voter);
                        p
                    })
                    .collect();

                if sort == "top" {
                    out.sort_by(|a, b| {
                        b.likes
                            .cmp(&a.likes)
                            .then_with(|| b.created_at_unix.cmp(&a.created_at_unix))
                    });
                } else {
                    out.sort_by(|a, b| b.created_at_unix.cmp(&a.created_at_unix));
                }
                out.truncate(MAX_LIST_RESULTS as usize);
                Ok(out)
            }
        }
    }

    async fn publish(&self, req: PublishRequest) -> Result<(CommunityPlaylist, String), (u16, String)> {
        let (playlist, delete_token) = validate_and_build(req).map_err(|e| (400, e))?;

        match &self.backend {
            Backend::Postgres { client, .. } => {
                self.ensure_pg_client().await.map_err(|e| (503, e))?;
                let guard = client.read().await;
                let pg = guard.as_ref().ok_or((503, "Database unavailable.".to_string()))?;

                let tags_json = serde_json::to_value(&playlist.tags).unwrap_or_default();
                let tracks_json = serde_json::to_value(&playlist.tracks).unwrap_or_default();
                pg.execute(
                    "INSERT INTO community_playlists
                        (id, name, description, author, tags, tracks, likes, created_at_unix, delete_token)
                     VALUES ($1, $2, $3, $4, $5, $6, 0, $7, $8)",
                    &[
                        &playlist.id,
                        &playlist.name,
                        &playlist.description,
                        &playlist.author,
                        &tags_json,
                        &tracks_json,
                        &(playlist.created_at_unix as i64),
                        &delete_token,
                    ],
                )
                .await
                .map_err(|e| (500, format!("Failed to save playlist to database: {e}")))?;
                Ok((playlist, delete_token))
            }
            Backend::File { inner, path } => {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.push(StoredEntry {
                    playlist: playlist.clone(),
                    delete_token: delete_token.clone(),
                    liked_by: Vec::new(),
                });
                if guard.len() > MAX_LOCAL_PLAYLISTS {
                    if let Some((idx, _)) = guard
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, e)| (e.playlist.likes, e.playlist.created_at_unix))
                    {
                        guard.remove(idx);
                    }
                }
                Self::persist_file(path, &guard);
                Ok((playlist, delete_token))
            }
        }
    }

    /// Toggle like once per anonymous `voter_id` (enforced via Postgres PRIMARY KEY).
    async fn toggle_like(&self, id: &str, voter_id: &str) -> Result<Option<(u64, bool)>, String> {
        let voter = clean_voter_id(voter_id);
        if voter.is_empty() {
            return Err("Missing voter ID.".into());
        }
        match &self.backend {
            Backend::Postgres { client, .. } => {
                self.ensure_pg_client().await?;
                let guard = client.read().await;
                let pg = guard.as_ref().ok_or("Database unavailable.")?;

                // Verify playlist exists first.
                let exists = pg
                    .query_opt("SELECT 1 FROM community_playlists WHERE id = $1", &[&id])
                    .await
                    .map_err(|e| format!("Database lookup failed: {e}"))?;
                if exists.is_none() {
                    return Ok(None);
                }

                // Try removing an existing like first; if none existed, insert atomically.
                let deleted = pg
                    .execute(
                        "DELETE FROM community_playlist_likes WHERE playlist_id = $1 AND voter_id = $2",
                        &[&id, &voter],
                    )
                    .await
                    .map_err(|e| format!("Database unlike failed: {e}"))?;

                let (liked, delta): (bool, i64) = if deleted > 0 {
                    (false, -1)
                } else {
                    let inserted = pg
                        .execute(
                            "INSERT INTO community_playlist_likes (playlist_id, voter_id)
                             VALUES ($1, $2) ON CONFLICT DO NOTHING",
                            &[&id, &voter],
                        )
                        .await
                        .map_err(|e| format!("Database like failed: {e}"))?;
                    (true, if inserted > 0 { 1 } else { 0 })
                };

                let row = pg
                    .query_one(
                        "UPDATE community_playlists
                         SET likes = GREATEST(0, likes + $2)
                         WHERE id = $1
                         RETURNING likes",
                        &[&id, &delta],
                    )
                    .await
                    .map_err(|e| format!("Database like update failed: {e}"))?;
                Ok(Some((row.get::<_, i64>(0).max(0) as u64, liked)))
            }
            Backend::File { inner, path } => {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                let Some(entry) = guard.iter_mut().find(|e| e.playlist.id == id) else {
                    return Ok(None);
                };
                let liked = if let Some(pos) = entry.liked_by.iter().position(|v| v == &voter) {
                    entry.liked_by.remove(pos);
                    entry.playlist.likes = entry.playlist.likes.saturating_sub(1);
                    false
                } else {
                    entry.liked_by.push(voter);
                    entry.playlist.likes = entry.playlist.likes.saturating_add(1);
                    true
                };
                let likes = entry.playlist.likes;
                Self::persist_file(path, &guard);
                Ok(Some((likes, liked)))
            }
        }
    }

    async fn delete(&self, id: &str, token: &str) -> Result<(), (u16, &'static str)> {
        if token.is_empty() {
            return Err((403, "Invalid delete token."));
        }
        match &self.backend {
            Backend::Postgres { client, .. } => {
                self.ensure_pg_client()
                    .await
                    .map_err(|_| (503, "Database unavailable."))?;
                let guard = client.read().await;
                let pg = guard.as_ref().ok_or((503, "Database unavailable."))?;
                let row = pg
                    .query_opt(
                        "SELECT delete_token FROM community_playlists WHERE id = $1",
                        &[&id],
                    )
                    .await
                    .map_err(|_| (500, "Database query failed."))?;
                let Some(row) = row else {
                    return Err((404, "Playlist not found."));
                };
                let stored: String = row.get(0);
                if !constant_time_eq(stored.as_bytes(), token.as_bytes()) {
                    return Err((403, "Invalid delete token."));
                }
                pg.execute("DELETE FROM community_playlists WHERE id = $1", &[&id])
                    .await
                    .map_err(|_| (500, "Database delete failed."))?;
                Ok(())
            }
            Backend::File { inner, path } => {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                let Some(pos) = guard.iter().position(|e| e.playlist.id == id) else {
                    return Err((404, "Playlist not found."));
                };
                if !constant_time_eq(guard[pos].delete_token.as_bytes(), token.as_bytes()) {
                    return Err((403, "Invalid delete token."));
                }
                guard.remove(pos);
                Self::persist_file(path, &guard);
                Ok(())
            }
        }
    }
}

fn validate_and_build(req: PublishRequest) -> Result<(CommunityPlaylist, String), String> {
    let name = clean_str(&req.name, 80);
    if name.is_empty() {
        return Err("Playlist name cannot be empty.".into());
    }
    if req.tracks.is_empty() {
        return Err("Playlist must contain at least one track.".into());
    }
    if req.tracks.len() > MAX_TRACKS_PER_PLAYLIST {
        return Err(format!("Playlist cannot exceed {MAX_TRACKS_PER_PLAYLIST} tracks."));
    }
    let mut tracks = Vec::with_capacity(req.tracks.len());
    for tr in req.tracks {
        let title = clean_str(&tr.title, 180);
        let uri = tr.uri.trim();
        if title.is_empty() || !is_allowed_uri(uri) {
            return Err(
                "Every track must have a title and a valid Spotify, Apple Music, or https:// link."
                    .into(),
            );
        }
        let artist = tr
            .artist
            .as_deref()
            .map(|a| clean_str(a, 120))
            .filter(|a| !a.is_empty());
        let source = match tr.source.trim() {
            "spotify" | "apple_music" | "youtube_music" | "link" => tr.source.trim().to_string(),
            _ => "link".to_string(),
        };
        tracks.push(CommunityTrack {
            title,
            artist,
            source,
            uri: uri.to_string(),
            duration_ms: tr.duration_ms.min(24 * 60 * 60 * 1000),
        });
    }

    let author = {
        let a = clean_str(&req.author, 48);
        if a.is_empty() {
            "Listener".to_string()
        } else {
            a
        }
    };
    let description = clean_str(&req.description, 240);
    let mut tags = Vec::new();
    for raw in req.tags {
        let cleaned = clean_str(&raw, 24).to_ascii_lowercase();
        if !cleaned.is_empty() && !tags.contains(&cleaned) {
            tags.push(cleaned);
        }
        if tags.len() >= MAX_TAGS {
            break;
        }
    }

    let playlist = CommunityPlaylist {
        id: Uuid::new_v4().to_string(),
        name,
        description,
        author,
        tags,
        likes: 0,
        liked_by_me: false,
        created_at_unix: now_unix(),
        tracks,
    };
    let delete_token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    Ok((playlist, delete_token))
}

fn clean_voter_id(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect();
    if s.len() < 8 {
        String::new()
    } else {
        s
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn clean_str(s: &str, max_chars: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

fn is_allowed_uri(uri: &str) -> bool {
    !uri.is_empty()
        && uri.len() <= 1024
        && (uri.starts_with("spotify:") || uri.starts_with("music:") || uri.starts_with("https://"))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn is_api_request(raw: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(raw) else {
        return false;
    };
    let Some(first) = text.lines().next() else {
        return false;
    };
    let mut parts = first.split_whitespace();
    let Some(method) = parts.next() else {
        return false;
    };
    let Some(target) = parts.next() else {
        return false;
    };
    matches!(method, "GET" | "POST" | "DELETE" | "OPTIONS") && target.starts_with("/api/playlists")
}

fn parse_query_param(query: &str, key: &str) -> String {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return percent_decode(v);
        }
    }
    String::new()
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
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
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

async fn write_json(stream: &mut TcpStream, status: u16, reason: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, X-Delete-Token, X-Voter-Id\r\n\
         Cache-Control: no-store\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

/// Read the full HTTP request (headers + optional Content-Length body) and handle `/api/playlists*`.
pub async fn handle_http_api(stream: &mut TcpStream, store: &CommunityStore) {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end;

    loop {
        let Ok(Ok(n)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.read(&mut tmp),
        )
        .await
        else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 16 * 1024 {
            write_json(stream, 413, "Payload Too Large", r#"{"error":"Headers too large."}"#).await;
            return;
        }
    }

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let Some(req_line) = lines.next() else {
        return;
    };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    let mut content_length = 0usize;
    let mut delete_token = String::new();
    let mut voter_header = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            if kl == "content-length" {
                content_length = v.trim().parse::<usize>().unwrap_or(0);
            } else if kl == "x-delete-token" {
                delete_token = v.trim().to_string();
            } else if kl == "x-voter-id" {
                voter_header = v.trim().to_string();
            }
        }
    }

    if content_length > MAX_HTTP_BODY {
        write_json(stream, 413, "Payload Too Large", r#"{"error":"Playlist payload too large."}"#).await;
        return;
    }

    while buf.len().saturating_sub(header_end) < content_length {
        let Ok(Ok(n)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.read(&mut tmp),
        )
        .await
        else {
            return;
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }

    let body = if buf.len() >= header_end + content_length {
        &buf[header_end..header_end + content_length]
    } else {
        &buf[header_end..]
    };

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

    if method == "OPTIONS" {
        write_json(stream, 204, "No Content", "").await;
        return;
    }

    match (method, segments.as_slice()) {
        ("GET", ["api", "playlists"]) => {
            let q = parse_query_param(query, "q");
            let tag = parse_query_param(query, "tag");
            let sort = parse_query_param(query, "sort");
            let voter_q = parse_query_param(query, "voter_id");
            let voter = if voter_q.is_empty() { &voter_header } else { &voter_q };
            match store.list(&q, &tag, &sort, voter).await {
                Ok(playlists) => {
                    let json = serde_json::json!({
                        "storage": store.storage_kind(),
                        "playlists": playlists
                    })
                    .to_string();
                    write_json(stream, 200, "OK", &json).await;
                }
                Err(msg) => {
                    let json = serde_json::json!({ "error": msg }).to_string();
                    write_json(stream, 503, "Service Unavailable", &json).await;
                }
            }
        }
        ("POST", ["api", "playlists"]) => {
            let Ok(req) = serde_json::from_slice::<PublishRequest>(body) else {
                write_json(stream, 400, "Bad Request", r#"{"error":"Invalid JSON playlist body."}"#).await;
                return;
            };
            match store.publish(req).await {
                Ok((playlist, delete_token)) => {
                    let json = serde_json::json!({
                        "playlist": playlist,
                        "delete_token": delete_token
                    })
                    .to_string();
                    write_json(stream, 201, "Created", &json).await;
                }
                Err((code, msg)) => {
                    let reason = if code == 503 {
                        "Service Unavailable"
                    } else if code == 500 {
                        "Internal Server Error"
                    } else {
                        "Bad Request"
                    };
                    let json = serde_json::json!({ "error": msg }).to_string();
                    write_json(stream, code, reason, &json).await;
                }
            }
        }
        ("POST", ["api", "playlists", id, "like"]) => {
            let body_voter = serde_json::from_slice::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v.get("voter_id").and_then(|s| s.as_str()).map(str::to_string))
                .unwrap_or_default();
            let voter = if !body_voter.trim().is_empty() {
                body_voter
            } else {
                voter_header.clone()
            };
            match store.toggle_like(id, &voter).await {
                Ok(Some((likes, liked))) => {
                    let json = serde_json::json!({
                        "id": id,
                        "likes": likes,
                        "liked": liked
                    })
                    .to_string();
                    write_json(stream, 200, "OK", &json).await;
                }
                Ok(None) => {
                    write_json(stream, 404, "Not Found", r#"{"error":"Playlist not found."}"#).await;
                }
                Err(msg) => {
                    let code = if msg.contains("Missing voter") { 400 } else { 503 };
                    let reason = if code == 400 { "Bad Request" } else { "Service Unavailable" };
                    let json = serde_json::json!({ "error": msg }).to_string();
                    write_json(stream, code, reason, &json).await;
                }
            }
        }
        ("DELETE", ["api", "playlists", id]) => match store.delete(id, &delete_token).await {
            Ok(()) => write_json(stream, 200, "OK", r#"{"ok":true}"#).await,
            Err((403, msg)) => {
                let json = serde_json::json!({ "error": msg }).to_string();
                write_json(stream, 403, "Forbidden", &json).await;
            }
            Err((503, msg)) => {
                let json = serde_json::json!({ "error": msg }).to_string();
                write_json(stream, 503, "Service Unavailable", &json).await;
            }
            Err((_, msg)) => {
                let json = serde_json::json!({ "error": msg }).to_string();
                write_json(stream, 404, "Not Found", &json).await;
            }
        },
        _ => {
            write_json(stream, 404, "Not Found", r#"{"error":"Unknown community endpoint."}"#).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (CommunityStore, PathBuf) {
        let path = std::env::temp_dir().join(format!("unison-community-test-{}.json", Uuid::new_v4()));
        (CommunityStore::new(path.clone()), path)
    }

    #[test]
    fn strips_channel_binding_from_neon_url() {
        assert_eq!(
            sanitize_database_url(
                "postgresql://u:p@ep-cool.neon.tech/neondb?sslmode=require&channel_binding=require"
            ),
            "postgresql://u:p@ep-cool.neon.tech/neondb?sslmode=require"
        );
        assert_eq!(
            sanitize_database_url("postgresql://u:p@host/db?channel_binding=require"),
            "postgresql://u:p@host/db"
        );
    }

    #[tokio::test]
    async fn publish_search_like_and_delete_roundtrip() {
        let (store, path) = temp_store();
        let (created, token) = store
            .publish(PublishRequest {
                name: "Late Night Vibes".into(),
                description: "Chill Hindi & English".into(),
                author: "Swapnil".into(),
                tags: vec!["Chill".into(), "Party".into(), "chill".into()],
                tracks: vec![CommunityTrack {
                    title: "Cradles".into(),
                    artist: Some("Sub Urban".into()),
                    source: "spotify".into(),
                    uri: "spotify:track:12345".into(),
                    duration_ms: 209_000,
                }],
            })
            .await
            .unwrap();

        assert_eq!(created.tags, vec!["chill", "party"]);
        assert_eq!(store.list("late", "", "new", "device-abc123").await.unwrap().len(), 1);
        assert_eq!(store.list("", "party", "new", "device-abc123").await.unwrap().len(), 1);
        assert!(store.list("nope", "", "new", "device-abc123").await.unwrap().is_empty());

        // Toggle like ON once per voter, second click toggles OFF (never inflates past 1).
        assert_eq!(store.toggle_like(&created.id, "device-abc123").await.unwrap(), Some((1, true)));
        assert!(store.list("", "", "new", "device-abc123").await.unwrap()[0].liked_by_me);
        assert!(!store.list("", "", "new", "device-other456").await.unwrap()[0].liked_by_me);
        assert_eq!(store.toggle_like(&created.id, "device-other456").await.unwrap(), Some((2, true)));
        assert_eq!(store.toggle_like(&created.id, "device-abc123").await.unwrap(), Some((1, false)));
        assert!(store.delete(&created.id, "wrong").await.is_err());
        assert!(store.delete(&created.id, &token).await.is_ok());
        assert!(store.list("", "", "new", "device-abc123").await.unwrap().is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn rejects_invalid_uri_and_empty_tracks() {
        let (store, path) = temp_store();
        let bad = store
            .publish(PublishRequest {
                name: "Bad".into(),
                description: "".into(),
                author: "A".into(),
                tags: vec![],
                tracks: vec![CommunityTrack {
                    title: "Evil".into(),
                    artist: None,
                    source: "link".into(),
                    uri: "javascript:alert(1)".into(),
                    duration_ms: 0,
                }],
            })
            .await;
        assert!(bad.is_err());
        let _ = std::fs::remove_file(path);
    }
}
