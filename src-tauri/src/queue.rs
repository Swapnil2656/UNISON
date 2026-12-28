//! Collaborative multi-user queue commands and host message pump.
//!
//! Both the host and any joined client can add audio files (WAV, MP3, FLAC,
//! OGG, M4A, AAC), remove tracks, reorder, skip, and jump to any track.
//! When a client adds a local file, it streams the file to the host in 32 KiB
//! chunks over the existing TCP session.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use syncspeaker_audio as audio;
use syncspeaker_engine::{sanitize_upload_filename, FilePlayer, HostQueueEntry};
use syncspeaker_network::ClientMessage;
use syncspeaker_protocol::{
    self as proto, Message, QueueCommand, QueueMoveMessage, QueueRemoveMessage, QueueSnapshot,
    TrackUploadChunk, TrackUploadEnd, TrackUploadError, TrackUploadStart,
};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::commands::{device_name, lock_session, HostSession, Session, SourceKind};
use crate::controls::flush_everywhere;

/// Maximum size for a single track uploaded by a client (100 MiB)
const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;

/// Binary upload chunk size (kept safely under protocol MAX_PAYLOAD_SIZE = 64 KiB)
const UPLOAD_CHUNK_BYTES: usize = 32 * 1024;

fn display_title_from_filename(file_name: &str) -> String {
    Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| file_name.to_string())
}

/// Broadcast the current queue snapshot to every connected client.
pub(crate) fn broadcast_queue(host: &HostSession) {
    let _ = host
        .server
        .broadcast_message(&Message::QueueState(host.queue.snapshot()));
}

/// Switch the host's active playback to `entry`, replacing any previous file
/// player (or stopping live capture) while keeping all connected speakers alive.
pub(crate) fn load_queue_entry(host: &mut HostSession, entry: &HostQueueEntry, play: bool) -> Result<(), String> {
    let delay_ns = proto::PLAYOUT_DELAY_MS * 1_000_000;
    let player = FilePlayer::start(&entry.path, host.packet_tx.clone(), delay_ns, play)
        .map_err(|e| format!("{e:#}"))?;
    // Stop live system capture if switching from live audio to the queue.
    host._stop_capture = None;
    host.capture = None;
    host.source_kind = SourceKind::File;
    host.can_route_system_sound = false;
    host.builtin_capture = false;
    host.input_device = entry.item.file_name.clone();
    host.file = Some(player);
    flush_everywhere(host, Message::Seek(proto::SeekMessage { position: 0 }));
    broadcast_queue(host);
    Ok(())
}

/// Check if the currently playing queued file finished and auto-advance.
pub(crate) fn tick_auto_advance(host: &mut HostSession) {
    if host.source_kind != SourceKind::File {
        return;
    }
    let finished = host.file.as_ref().is_some_and(|f| {
        let t = f.transport();
        !t.playing && !t.looping && t.duration_ms > 0 && t.position_ms + 50 >= t.duration_ms
    });
    if !finished {
        return;
    }
    if let Some(next_entry) = host.queue.next().cloned() {
        if let Err(e) = load_queue_entry(host, &next_entry, true) {
            tracing::warn!("Could not auto-advance queue to {}: {}", next_entry.item.file_name, e);
        }
    }
}

struct PendingUpload {
    owner: Uuid,
    owner_name: String,
    file_name: String,
    title: String,
    expected_size: u64,
    received: u64,
    path: PathBuf,
    file: File,
}

/// Spawn the background task that processes queue edits and file uploads from
/// connected clients.
pub(crate) fn spawn_queue_pump(
    mut rx: UnboundedReceiver<ClientMessage>,
    upload_dir: PathBuf,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut uploads: HashMap<String, PendingUpload> = HashMap::new();
        while let Some(msg) = rx.recv().await {
            match msg.message {
                Message::QueueRemove(req) => {
                    let mut guard = lock_session();
                    if let Session::Host(host) = &mut *guard {
                        let (_, was_current) = host.queue.remove(&req.id);
                        if was_current {
                            if let Some(next_entry) = host.queue.current().cloned() {
                                let _ = load_queue_entry(host, &next_entry, true);
                            } else {
                                if let Some(file) = &host.file {
                                    file.stop();
                                }
                                flush_everywhere(host, Message::Stop);
                                broadcast_queue(host);
                            }
                        } else {
                            broadcast_queue(host);
                        }
                    }
                }
                Message::QueueMove(req) => {
                    let mut guard = lock_session();
                    if let Session::Host(host) = &mut *guard {
                        if host.queue.move_item(req.from_index, req.to_index) {
                            broadcast_queue(host);
                        }
                    }
                }
                Message::QueueAction(cmd) => {
                    let mut guard = lock_session();
                    if let Session::Host(host) = &mut *guard {
                        apply_queue_command(host, cmd);
                    }
                }
                Message::TrackUploadStart(start) => {
                    let safe_name = sanitize_upload_filename(&start.file_name);
                    if start.size_bytes == 0 || start.size_bytes > MAX_UPLOAD_BYTES {
                        send_upload_error(
                            msg.device_id,
                            &start.upload_id,
                            format!(
                                "File size must be between 1 byte and {} MB.",
                                MAX_UPLOAD_BYTES / (1024 * 1024)
                            ),
                        );
                        continue;
                    }
                    if let Err(e) = std::fs::create_dir_all(&upload_dir) {
                        send_upload_error(msg.device_id, &start.upload_id, format!("Server storage error: {e}"));
                        continue;
                    }
                    let path = upload_dir.join(format!("{}-{}", Uuid::new_v4(), safe_name));
                    match File::create(&path) {
                        Ok(file) => {
                            let title = start
                                .title
                                .map(|t| t.trim().to_string())
                                .filter(|t| !t.is_empty())
                                .unwrap_or_else(|| display_title_from_filename(&safe_name));
                            uploads.insert(
                                start.upload_id,
                                PendingUpload {
                                    owner: msg.device_id,
                                    owner_name: msg.device_name,
                                    file_name: safe_name,
                                    title,
                                    expected_size: start.size_bytes,
                                    received: 0,
                                    path,
                                    file,
                                },
                            );
                        }
                        Err(e) => {
                            send_upload_error(msg.device_id, &start.upload_id, format!("Could not create temp file: {e}"));
                        }
                    }
                }
                Message::TrackUploadChunk(chunk) => {
                    let Some(pending) = uploads.get_mut(&chunk.upload_id) else {
                        continue;
                    };
                    if pending.owner != msg.device_id {
                        continue;
                    }
                    let next_total = pending.received.saturating_add(chunk.data.len() as u64);
                    if next_total > MAX_UPLOAD_BYTES || next_total > pending.expected_size.saturating_add(1024) {
                        let path = pending.path.clone();
                        uploads.remove(&chunk.upload_id);
                        let _ = std::fs::remove_file(path);
                        send_upload_error(msg.device_id, &chunk.upload_id, "Upload exceeded declared size limit.".into());
                        continue;
                    }
                    if pending.file.write_all(&chunk.data).is_ok() {
                        pending.received = next_total;
                    } else {
                        let path = pending.path.clone();
                        uploads.remove(&chunk.upload_id);
                        let _ = std::fs::remove_file(path);
                        send_upload_error(msg.device_id, &chunk.upload_id, "Failed while writing uploaded track.".into());
                    }
                }
                Message::TrackUploadEnd(end) => {
                    let Some(pending) = uploads.remove(&end.upload_id) else {
                        continue;
                    };
                    if pending.owner != msg.device_id {
                        let _ = std::fs::remove_file(&pending.path);
                        continue;
                    }
                    drop(pending.file);
                    let info = match audio::audio_file_info(&pending.path) {
                        Ok(info) => info,
                        Err(e) => {
                            let _ = std::fs::remove_file(&pending.path);
                            send_upload_error(msg.device_id, &end.upload_id, format!("{e:#}"));
                            continue;
                        }
                    };
                    let mut guard = lock_session();
                    if let Session::Host(host) = &mut *guard {
                        let was_idle_file = host.file.as_ref().is_none_or(|f| !f.transport().playing);
                        let was_empty = host.queue.is_empty();
                        host.queue.add(
                            pending.path,
                            pending.title,
                            pending.file_name,
                            info.duration_ms,
                            pending.owner_name,
                            pending.owner,
                            "upload",
                            true,
                        );
                        if was_empty || (host.source_kind == SourceKind::File && was_idle_file) {
                            if let Some(current) = host.queue.current().cloned() {
                                let _ = load_queue_entry(host, &current, true);
                                continue;
                            }
                        }
                        broadcast_queue(host);
                    } else {
                        let _ = std::fs::remove_file(&pending.path);
                    }
                }
                _ => {}
            }
        }
    })
}

fn send_upload_error(device_id: Uuid, upload_id: &str, reason: String) {
    let guard = lock_session();
    if let Session::Host(host) = &*guard {
        let _ = host.server.send_to(
            device_id,
            &Message::TrackUploadError(TrackUploadError {
                upload_id: upload_id.to_string(),
                reason,
            }),
        );
    }
}

pub(crate) fn apply_queue_command(host: &mut HostSession, cmd: QueueCommand) {
    match cmd {
        QueueCommand::Next => {
            if let Some(entry) = host.queue.next().cloned() {
                let _ = load_queue_entry(host, &entry, true);
            } else {
                broadcast_queue(host);
            }
        }
        QueueCommand::Prev => {
            if let Some(entry) = host.queue.prev().cloned() {
                let _ = load_queue_entry(host, &entry, true);
            } else {
                broadcast_queue(host);
            }
        }
        QueueCommand::Jump { id } => {
            if let Some(entry) = host.queue.jump(&id).cloned() {
                let _ = load_queue_entry(host, &entry, true);
            } else {
                broadcast_queue(host);
            }
        }
        QueueCommand::Clear => {
            host.queue.clear();
            if let Some(file) = &host.file {
                file.stop();
            }
            flush_everywhere(host, Message::Stop);
            broadcast_queue(host);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Tauri commands (work identically for Host AND Client!)
// ─────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn get_queue() -> QueueSnapshot {
    match &*lock_session() {
        Session::Host(host) => host.queue.snapshot(),
        Session::Client(client) => client.pipeline.queue_snapshot(),
        _ => QueueSnapshot::default(),
    }
}

/// Add a local audio file to the collaborative session queue.
/// Works whether this computer is hosting OR joined as a client!
#[tauri::command]
pub async fn queue_add_file(file_path: String) -> Result<QueueSnapshot, String> {
    let path = PathBuf::from(file_path.trim());
    let info = audio::audio_file_info(&path).map_err(|e| format!("{e:#}"))?;
    let title = display_title_from_filename(&info.name);

    // Check session role without holding the lock across async client upload.
    enum Role {
        Host(QueueSnapshot),
        Client {
            file_name: String,
            size_bytes: u64,
        },
        Idle,
    }

    let role = {
        let mut guard = lock_session();
        match &mut *guard {
            Session::Host(host) => {
                let was_empty = host.queue.is_empty();
                let was_paused_file = host.source_kind == SourceKind::File
                    && host.file.as_ref().is_none_or(|f| !f.transport().playing);
                host.queue.add(
                    path.clone(),
                    title.clone(),
                    info.name.clone(),
                    info.duration_ms,
                    device_name(),
                    host.host_id,
                    "host",
                    false,
                );
                if was_empty || was_paused_file {
                    if let Some(entry) = host.queue.current().cloned() {
                        load_queue_entry(host, &entry, true)?;
                    }
                } else {
                    broadcast_queue(host);
                }
                Role::Host(host.queue.snapshot())
            }
            Session::Client(_) => Role::Client {
                file_name: info.name.clone(),
                size_bytes: info.file_size_bytes,
            },
            _ => Role::Idle,
        }
    };

    match role {
        Role::Host(snapshot) => Ok(snapshot),
        Role::Idle => Err("Start or join a session first to add songs to the queue.".into()),
        Role::Client { file_name, size_bytes } => {
            if size_bytes == 0 || size_bytes > MAX_UPLOAD_BYTES {
                return Err(format!(
                    "Track must be smaller than {} MB to send over the session.",
                    MAX_UPLOAD_BYTES / (1024 * 1024)
                ));
            }
            let upload_id = Uuid::new_v4().to_string();
            upload_file_from_client(&path, upload_id, file_name, title, size_bytes).await
        }
    }
}

async fn upload_file_from_client(
    path: &Path,
    upload_id: String,
    file_name: String,
    title: String,
    size_bytes: u64,
) -> Result<QueueSnapshot, String> {
    let outgoing = {
        let guard = lock_session();
        match &*guard {
            Session::Client(c) => c.pipeline.outgoing_sender(),
            _ => return Err("No longer joined to a session.".into()),
        }
    };

    outgoing
        .send(Message::TrackUploadStart(TrackUploadStart {
            upload_id: upload_id.clone(),
            file_name,
            title: Some(title),
            size_bytes,
        }))
        .await
        .map_err(|_| "Lost connection to host while starting upload.".to_string())?;

    let mut file = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut buf = vec![0u8; UPLOAD_CHUNK_BYTES];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Could not read file: {e}"))?;
        if n == 0 {
            break;
        }
        outgoing
            .send(Message::TrackUploadChunk(TrackUploadChunk {
                upload_id: upload_id.clone(),
                data: buf[..n].to_vec(),
            }))
            .await
            .map_err(|_| "Lost connection to host while uploading track.".to_string())?;
    }

    outgoing
        .send(Message::TrackUploadEnd(TrackUploadEnd { upload_id }))
        .await
        .map_err(|_| "Lost connection to host while finishing upload.".to_string())?;

    Ok(get_queue())
}

#[tauri::command]
pub async fn queue_remove(id: String) -> Result<(), String> {
    let outgoing = {
        let mut guard = lock_session();
        match &mut *guard {
            Session::Host(host) => {
                let (_, was_current) = host.queue.remove(&id);
                if was_current {
                    if let Some(entry) = host.queue.current().cloned() {
                        load_queue_entry(host, &entry, true)?;
                    } else {
                        if let Some(file) = &host.file {
                            file.stop();
                        }
                        flush_everywhere(host, Message::Stop);
                        broadcast_queue(host);
                    }
                } else {
                    broadcast_queue(host);
                }
                return Ok(());
            }
            Session::Client(c) => c.pipeline.outgoing_sender(),
            _ => return Err("Not in a session.".into()),
        }
    };
    outgoing
        .send(Message::QueueRemove(QueueRemoveMessage { id }))
        .await
        .map_err(|_| "Lost connection to host.".to_string())
}

#[tauri::command]
pub async fn queue_move(from_index: usize, to_index: usize) -> Result<(), String> {
    let outgoing = {
        let mut guard = lock_session();
        match &mut *guard {
            Session::Host(host) => {
                if host.queue.move_item(from_index, to_index) {
                    broadcast_queue(host);
                }
                return Ok(());
            }
            Session::Client(c) => c.pipeline.outgoing_sender(),
            _ => return Err("Not in a session.".into()),
        }
    };
    outgoing
        .send(Message::QueueMove(QueueMoveMessage { from_index, to_index }))
        .await
        .map_err(|_| "Lost connection to host.".to_string())
}

#[tauri::command]
pub async fn queue_action(action: QueueCommand) -> Result<(), String> {
    let outgoing = {
        let mut guard = lock_session();
        match &mut *guard {
            Session::Host(host) => {
                apply_queue_command(host, action);
                return Ok(());
            }
            Session::Client(c) => c.pipeline.outgoing_sender(),
            _ => return Err("Not in a session.".into()),
        }
    };
    outgoing
        .send(Message::QueueAction(action))
        .await
        .map_err(|_| "Lost connection to host.".to_string())
}
