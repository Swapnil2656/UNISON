//! WebSocket (`ws://` / `wss://` over port 443) relay for SyncSpeaker.
//!
//! Designed for strict campus, hostel, and corporate firewalls that block raw
//! high TCP ports (like `bore.pub`'s ephemeral ports). Both host and clients
//! make only outbound HTTP/HTTPS WebSocket connections on port 443.
//!
//! Wire format on the host control socket (`/host/<code>`):
//! - Text JSON `{"type":"open","conn_id":"<uuid>"}` when a client connects
//! - Text JSON `{"type":"close","conn_id":"<uuid>"}` when a client disconnects
//! - Binary frame `[16-byte uuid][raw SyncSpeaker TCP bytes]` for client traffic
//!
//! On each client socket (`/join/<code>`):
//! - Binary frames carry raw SyncSpeaker TCP bytes directly.
//!
//! When session encryption is enabled, the relay only sees opaque
//! `EncryptedFrame` ciphertext.

pub mod community;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use anyhow::{bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{accept_hdr_async, connect_async};
use tracing::{info, warn};
use uuid::Uuid;

const MAX_ROOMS: usize = 128;
const MAX_CLIENTS_PER_ROOM: usize = 64;
const MAX_FRAME_BYTES: usize = 128 * 1024;
const TCP_READ_BUF: usize = 32 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ControlMsg {
    Open { conn_id: Uuid },
    Close { conn_id: Uuid },
    Error { message: String },
}

struct Room {
    host_tx: mpsc::Sender<WsMessage>,
    clients: HashMap<Uuid, mpsc::Sender<WsMessage>>,
}

type Rooms = Arc<Mutex<HashMap<String, Room>>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Install the `ring` crypto provider once so `wss://` (rustls 0.23) never panics.
fn ensure_tls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn valid_code(code: &str) -> bool {
    !code.is_empty() && code.len() <= 16 && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn pack_mux(conn_id: Uuid, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + payload.len());
    out.extend_from_slice(conn_id.as_bytes());
    out.extend_from_slice(payload);
    out
}

fn unpack_mux(bytes: &[u8]) -> Option<(Uuid, &[u8])> {
    if bytes.len() < 16 {
        return None;
    }
    let id = Uuid::from_slice(&bytes[..16]).ok()?;
    Some((id, &bytes[16..]))
}

/// Normalize a user-supplied relay base URL (`wss://relay.example.com` or `ws://127.0.0.1:8080`)
pub fn normalize_relay_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        bail!("Relay URL is empty.");
    }
    let normalized = if trimmed.starts_with("wss://") || trimmed.starts_with("ws://") {
        trimmed.to_string()
    } else if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        format!("wss://{trimmed}")
    };
    Ok(normalized)
}

// ─────────────────────────────────────────────────────────────────────────
// Self-hostable relay server
// ─────────────────────────────────────────────────────────────────────────

pub struct RelayServer {
    addr: SocketAddr,
    task: JoinHandle<()>,
}

impl RelayServer {
    /// Start listening on `bind_addr` (pass `127.0.0.1:0` in tests).
    pub async fn start(bind_addr: &str) -> Result<Self> {
        let listener = TcpListener::bind(bind_addr)
            .await
            .with_context(|| format!("Could not bind relay server to {bind_addr}"))?;
        let addr = listener.local_addr()?;
        info!("Unison WS relay listening on {}", addr);

        let rooms: Rooms = Arc::new(Mutex::new(HashMap::new()));
        let community = community::CommunityStore::default();
        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, peer)) => {
                        let rooms = rooms.clone();
                        let community = community.clone();
                        tokio::spawn(async move {
                            if let Err(e) = handle_ws_conn(stream, rooms, community).await {
                                warn!("Relay connection from {peer} ended: {e:#}");
                            }
                        });
                    }
                    Err(e) => {
                        warn!("Relay accept error: {e}");
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }
                }
            }
        });

        Ok(Self { addr, task })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn ws_url(&self) -> String {
        format!("ws://{}", self.addr)
    }
}

impl Drop for RelayServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Answer plain HTTP health checks (`GET /`, `GET /health`, `HEAD /`) with
/// `200 OK` so platforms like Hugging Face Spaces, Render, and Fly.io mark the
/// relay healthy without failing on the WebSocket handshake.
fn is_plain_http_health_check(raw: &[u8]) -> Option<bool> {
    let text = std::str::from_utf8(raw).ok()?;
    if !text.contains("\r\n\r\n") {
        return None;
    }
    let mut lines = text.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    let is_head = match method {
        "GET" => false,
        "HEAD" => true,
        _ => return None,
    };
    let path = target.split('?').next().unwrap_or(target);
    if !matches!(path, "/" | "/health" | "/healthz") {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("upgrade: websocket") {
        return None;
    }
    Some(is_head)
}

async fn handle_ws_conn(
    mut stream: TcpStream,
    rooms: Rooms,
    community: community::CommunityStore,
) -> Result<()> {
    let _ = stream.set_nodelay(true);

    // Peek before WebSocket upgrade so plain HTTP health probes and community API work.
    let mut peek_buf = [0u8; 2048];
    if let Ok(Ok(n)) = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        stream.peek(&mut peek_buf),
    )
    .await
    {
        if community::is_api_request(&peek_buf[..n]) {
            community::handle_http_api(&mut stream, &community).await;
            return Ok(());
        }
        if let Some(is_head) = is_plain_http_health_check(&peek_buf[..n]) {
            // Drain the HTTP request before closing so TCP sends FIN, not RST.
            let mut drain = vec![0u8; n];
            let _ = stream.read(&mut drain).await;
            let body = if is_head { "" } else { "ok" };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{body}"
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.flush().await;
            let _ = stream.shutdown().await;
            return Ok(());
        }
    }

    let mut path = String::new();
    let ws = accept_hdr_async(stream, |req: &Request, resp: Response| {
        path = req.uri().path().to_string();
        Ok(resp)
    })
    .await
    .context("WebSocket handshake failed")?;

    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match parts.as_slice() {
        ["host", code] if valid_code(code) => handle_host(ws, (*code).to_string(), rooms).await,
        ["join", code] if valid_code(code) => handle_client(ws, (*code).to_string(), rooms).await,
        _ => {
            let (mut sink, _) = ws.split();
            let err = serde_json::to_string(&ControlMsg::Error {
                message: "Expected /host/<code> or /join/<code>".into(),
            })?;
            let _ = sink.send(WsMessage::Text(err)).await;
            let _ = sink.close().await;
            Ok(())
        }
    }
}

async fn handle_host(
    ws: tokio_tungstenite::WebSocketStream<TcpStream>,
    code: String,
    rooms: Rooms,
) -> Result<()> {
    let (host_tx, mut host_rx) = mpsc::channel::<WsMessage>(256);
    let insert_result = {
        let mut map = lock(&rooms);
        if map.contains_key(&code) {
            Err(format!("Session code {code} is already active on this relay."))
        } else if map.len() >= MAX_ROOMS {
            Err(format!("relay at room capacity ({MAX_ROOMS})"))
        } else {
            map.insert(
                code.clone(),
                Room {
                    host_tx,
                    clients: HashMap::new(),
                },
            );
            Ok(())
        }
    };
    if let Err(message) = insert_result {
        let (mut sink, _) = ws.split();
        let err = serde_json::to_string(&ControlMsg::Error { message })?;
        let _ = sink.send(WsMessage::Text(err)).await;
        let _ = sink.close().await;
        return Ok(());
    }
    info!("Relay room {code} opened");

    let (mut sink, mut stream) = ws.split();
    let writer = tokio::spawn(async move {
        while let Some(msg) = host_rx.recv().await {
            if sink.send(msg).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    while let Some(item) = stream.next().await {
        let msg = match item {
            Ok(m) => m,
            Err(_) => break,
        };
        match msg {
            WsMessage::Binary(bytes) => {
                if bytes.len() > MAX_FRAME_BYTES {
                    continue;
                }
                let Some((conn_id, payload)) = unpack_mux(&bytes) else {
                    continue;
                };
                let client_tx = lock(&rooms)
                    .get(&code)
                    .and_then(|r| r.clients.get(&conn_id).cloned());
                if let Some(tx) = client_tx {
                    let _ = tx.try_send(WsMessage::Binary(payload.to_vec()));
                }
            }
            WsMessage::Text(text) => {
                if let Ok(ControlMsg::Close { conn_id }) = serde_json::from_str(&text) {
                    if let Some(room) = lock(&rooms).get_mut(&code) {
                        room.clients.remove(&conn_id);
                    }
                }
            }
            WsMessage::Close(_) => break,
            _ => {}
        }
    }

    // Room closed: remove host & drop every attached client channel.
    lock(&rooms).remove(&code);
    writer.abort();
    info!("Relay room {code} closed");
    Ok(())
}

async fn handle_client(
    ws: tokio_tungstenite::WebSocketStream<TcpStream>,
    code: String,
    rooms: Rooms,
) -> Result<()> {
    let conn_id = Uuid::new_v4();
    let (client_tx, mut client_rx) = mpsc::channel::<WsMessage>(256);

    let host_lookup = {
        let mut map = lock(&rooms);
        match map.get_mut(&code) {
            None => Err(format!("No host with code {code} is connected to this relay.")),
            Some(room) if room.clients.len() >= MAX_CLIENTS_PER_ROOM => {
                Err(format!("room {code} at client capacity"))
            }
            Some(room) => {
                room.clients.insert(conn_id, client_tx);
                Ok(room.host_tx.clone())
            }
        }
    };
    let host_tx = match host_lookup {
        Ok(tx) => tx,
        Err(message) => {
            let (mut sink, _) = ws.split();
            let err = serde_json::to_string(&ControlMsg::Error { message })?;
            let _ = sink.send(WsMessage::Text(err)).await;
            let _ = sink.close().await;
            return Ok(());
        }
    };

    let open = serde_json::to_string(&ControlMsg::Open { conn_id })?;
    if host_tx.send(WsMessage::Text(open)).await.is_err() {
        return Ok(());
    }

    let (mut sink, mut stream) = ws.split();
    let writer = tokio::spawn(async move {
        while let Some(msg) = client_rx.recv().await {
            if sink.send(msg).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    while let Some(item) = stream.next().await {
        let msg = match item {
            Ok(m) => m,
            Err(_) => break,
        };
        match msg {
            WsMessage::Binary(bytes) => {
                if bytes.len() > MAX_FRAME_BYTES {
                    continue;
                }
                if host_tx
                    .send(WsMessage::Binary(pack_mux(conn_id, &bytes)))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            WsMessage::Close(_) => break,
            _ => {}
        }
    }

    if let Some(room) = lock(&rooms).get_mut(&code) {
        room.clients.remove(&conn_id);
    }
    let close = serde_json::to_string(&ControlMsg::Close { conn_id })?;
    let _ = host_tx.send(WsMessage::Text(close)).await;
    writer.abort();
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────
// Host & Client bridges (connect outbound over ws:// / wss:// port 443)
// ─────────────────────────────────────────────────────────────────────────

/// Connect the host's local TCP server (`127.0.0.1:<local_port>`) to a
/// `ws://` / `wss://` relay room under `code`.
pub async fn run_host_bridge(
    relay_base_url: &str,
    code: &str,
    local_port: u16,
    on_connected: impl FnOnce() + Send,
) -> Result<()> {
    ensure_tls_provider();
    let base = normalize_relay_url(relay_base_url)?;
    let url = format!("{base}/host/{code}");
    let (ws, _) = connect_async(&url)
        .await
        .with_context(|| format!("Could not connect to relay {url}"))?;
    on_connected();

    let (mut ws_sink, mut ws_stream) = ws.split();
    let (out_tx, mut out_rx) = mpsc::channel::<WsMessage>(256);
    let writer = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if ws_sink.send(msg).await.is_err() {
                break;
            }
        }
    });

    let mut locals: HashMap<Uuid, mpsc::Sender<Vec<u8>>> = HashMap::new();

    while let Some(item) = ws_stream.next().await {
        let msg = match item {
            Ok(m) => m,
            Err(e) => {
                writer.abort();
                return Err(e).context("Relay connection lost");
            }
        };
        match msg {
            WsMessage::Text(text) => {
                let Ok(ctrl) = serde_json::from_str::<ControlMsg>(&text) else {
                    continue;
                };
                match ctrl {
                    ControlMsg::Open { conn_id } => {
                        let local_addr = format!("127.0.0.1:{local_port}");
                        match TcpStream::connect(&local_addr).await {
                            Ok(tcp) => {
                                let _ = tcp.set_nodelay(true);
                                let (mut r, mut w) = tcp.into_split();
                                let (to_tcp_tx, mut to_tcp_rx) = mpsc::channel::<Vec<u8>>(128);
                                locals.insert(conn_id, to_tcp_tx);

                                // WS -> local TCP
                                tokio::spawn(async move {
                                    while let Some(bytes) = to_tcp_rx.recv().await {
                                        if w.write_all(&bytes).await.is_err() {
                                            break;
                                        }
                                    }
                                });

                                // local TCP -> WS
                                let out_tx = out_tx.clone();
                                tokio::spawn(async move {
                                    let mut buf = vec![0u8; TCP_READ_BUF];
                                    loop {
                                        match r.read(&mut buf).await {
                                            Ok(0) | Err(_) => break,
                                            Ok(n) => {
                                                if out_tx
                                                    .send(WsMessage::Binary(pack_mux(conn_id, &buf[..n])))
                                                    .await
                                                    .is_err()
                                                {
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    if let Ok(close) = serde_json::to_string(&ControlMsg::Close { conn_id }) {
                                        let _ = out_tx.send(WsMessage::Text(close)).await;
                                    }
                                });
                            }
                            Err(e) => {
                                warn!("Host bridge failed to reach local server {local_addr}: {e}");
                                if let Ok(close) = serde_json::to_string(&ControlMsg::Close { conn_id }) {
                                    let _ = out_tx.send(WsMessage::Text(close)).await;
                                }
                            }
                        }
                    }
                    ControlMsg::Close { conn_id } => {
                        locals.remove(&conn_id);
                    }
                    ControlMsg::Error { message } => {
                        writer.abort();
                        bail!("{message}");
                    }
                }
            }
            WsMessage::Binary(bytes) => {
                if let Some((conn_id, payload)) = unpack_mux(&bytes) {
                    if let Some(tx) = locals.get(&conn_id) {
                        let _ = tx.send(payload.to_vec()).await;
                    }
                }
            }
            WsMessage::Close(_) => break,
            _ => {}
        }
    }

    writer.abort();
    Ok(())
}

/// Active loopback bridge allowing `StreamClient` to connect transparently
/// over a `ws://` / `wss://` relay on port 443.
pub struct ClientBridge {
    pub local_port: u16,
    task: JoinHandle<()>,
}

impl Drop for ClientBridge {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Fire-and-forget wake-up ping to `<relay_base_url>/health` over TLS/TCP.
///
/// Reuses the existing `tokio-tungstenite` + `rustls` stack (zero extra HTTP
/// dependencies, zero webview CSP changes). Wakes sleeping free-tier relays
/// like Render in the background while silently ignoring offline/non-101 replies.
pub async fn prewarm_relay(relay_base_url: &str) {
    ensure_tls_provider();
    let Ok(base) = normalize_relay_url(relay_base_url) else {
        return;
    };
    let url = format!("{base}/health");
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        connect_async(&url),
    )
    .await;
}

/// Open an outbound WebSocket to `<relay_base_url>/join/<code>` with gentle
/// cold-start retries (useful for sleeping free-tier relays like Render, which
/// take ~30–60 s to wake up on the first request).
pub async fn open_client_bridge_with_retry(relay_base_url: &str, code: &str) -> Result<ClientBridge> {
    let delays_s = [0u64, 3, 6, 10, 15];
    let mut last_err = None;
    for (i, delay) in delays_s.iter().enumerate() {
        if *delay > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(*delay)).await;
        }
        match open_client_bridge(relay_base_url, code).await {
            Ok(bridge) => return Ok(bridge),
            Err(e) => {
                warn!("WSS relay join attempt {}/{} failed: {e:#}", i + 1, delays_s.len());
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Could not reach WSS relay")))
}

/// Host bridge wrapper with cold-start retries for sleeping free-tier relays.
pub async fn run_host_bridge_with_retry(
    relay_base_url: &str,
    code: &str,
    local_port: u16,
    mut on_connected: impl FnMut() + Send,
) -> Result<()> {
    let delays_s = [0u64, 3, 6, 10, 15];
    let mut last_err = None;
    for (i, delay) in delays_s.iter().enumerate() {
        if *delay > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(*delay)).await;
        }
        let mut connected = false;
        let res = run_host_bridge(relay_base_url, code, local_port, || {
            connected = true;
            on_connected();
        })
        .await;
        match res {
            Ok(()) => return Ok(()),
            Err(e) => {
                if connected {
                    return Err(e);
                }
                warn!("WSS relay host attempt {}/{} failed: {e:#}", i + 1, delays_s.len());
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Could not reach WSS relay")))
}

/// Open an outbound WebSocket to `<relay_base_url>/join/<code>` and expose it
/// as a local loopback TCP port for `StreamClient::connect("127.0.0.1", port, code)`.
pub async fn open_client_bridge(relay_base_url: &str, code: &str) -> Result<ClientBridge> {
    ensure_tls_provider();
    let base = normalize_relay_url(relay_base_url)?;
    let url = format!("{base}/join/{code}");
    let (ws, _) = connect_async(&url)
        .await
        .with_context(|| format!("Could not connect to relay {url}"))?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let local_port = listener.local_addr()?.port();

    let task = tokio::spawn(async move {
        let Ok((tcp, _)) = listener.accept().await else {
            return;
        };
        let _ = tcp.set_nodelay(true);
        let (mut tcp_r, mut tcp_w) = tcp.into_split();
        let (mut ws_sink, mut ws_stream) = ws.split();

        let to_ws = tokio::spawn(async move {
            let mut buf = vec![0u8; TCP_READ_BUF];
            loop {
                match tcp_r.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if ws_sink.send(WsMessage::Binary(buf[..n].to_vec())).await.is_err() {
                            break;
                        }
                    }
                }
            }
            let _ = ws_sink.close().await;
        });

        let to_tcp = tokio::spawn(async move {
            while let Some(Ok(msg)) = ws_stream.next().await {
                match msg {
                    WsMessage::Binary(bytes) => {
                        if tcp_w.write_all(&bytes).await.is_err() {
                            break;
                        }
                    }
                    WsMessage::Close(_) => break,
                    _ => {}
                }
            }
            let _ = tcp_w.shutdown().await;
        });

        tokio::select! {
            _ = to_ws => {}
            _ = to_tcp => {}
        }
    });

    Ok(ClientBridge { local_port, task })
}
