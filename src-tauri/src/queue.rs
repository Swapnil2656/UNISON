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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use syncspeaker_audio as audio;
use syncspeaker_engine::{sanitize_upload_filename, FilePlayer, HostQueueEntry, SessionQueue};
use syncspeaker_network::ClientMessage;
use syncspeaker_protocol::{
    self as proto, Message, QueueAddMusicMessage, QueueCommand, QueueMoveMessage,
    QueueRemoveMessage, QueueSnapshot, RemoteControlCommand, TrackUploadChunk, TrackUploadEnd,
    TrackUploadError, TrackUploadStart,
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

pub(crate) fn is_music_source(source: &str) -> bool {
    matches!(source, "spotify" | "apple_music" | "youtube_music" | "link" | "music_app")
}

fn is_allowed_music_uri(uri: &str) -> bool {
    let u = uri.trim();
    !u.is_empty()
        && u.len() <= 1024
        && (u.starts_with("spotify:") || u.starts_with("music:") || u.starts_with("https://"))
}

fn format_music_display(title: &str, artist: Option<&str>) -> String {
    let t: String = title.trim().chars().take(200).collect();
    match artist
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|a| a.chars().take(120).collect::<String>())
    {
        Some(a) => format!("{t} — {a}"),
        None => t,
    }
}

#[derive(Default)]
struct MusicQueueTracker {
    active_item_id: Option<String>,
    active_source: Option<String>,
    active_uri: Option<String>,
    launched_at: Option<std::time::Instant>,
    seen_playing: bool,
    last_pos_ms: u64,
    last_dur_ms: u64,
    last_checked_at: Option<std::time::Instant>,
    last_advance_at: Option<std::time::Instant>,
}

fn music_tracker() -> &'static Mutex<MusicQueueTracker> {
    static TRACKER: OnceLock<Mutex<MusicQueueTracker>> = OnceLock::new();
    TRACKER.get_or_init(|| Mutex::new(MusicQueueTracker::default()))
}

fn record_launched_music_item(item_id: &str, source: &str, uri: &str) {
    let mut t = music_tracker().lock().unwrap_or_else(|e| e.into_inner());
    t.active_item_id = Some(item_id.to_string());
    t.active_source = Some(source.to_string());
    t.active_uri = Some(uri.to_string());
    t.launched_at = Some(std::time::Instant::now());
    t.seen_playing = false;
    t.last_pos_ms = 0;
    t.last_dur_ms = 0;
}

fn record_resolved_playback(item_id: &str, resolved: &crate::music_apps::PlayResolved) {
    let mut t = music_tracker().lock().unwrap_or_else(|e| e.into_inner());
    if t.active_item_id.as_deref() == Some(item_id) {
        t.active_source = Some(resolved.source.clone());
        t.active_uri = Some(resolved.uri.clone());
    }
}

fn normalize_title(s: &str) -> String {
    let base = s.split(" — ").next().unwrap_or(s);
    let base = base.split(" - ").next().unwrap_or(base);
    // Strip parenthetical / bracketed qualifiers like "(From ...)" or "[Remix]"
    let mut cleaned = String::with_capacity(base.len());
    let mut depth_p = 0usize;
    let mut depth_b = 0usize;
    for c in base.chars() {
        match c {
            '(' => depth_p += 1,
            ')' => depth_p = depth_p.saturating_sub(1),
            '[' => depth_b += 1,
            ']' => depth_b = depth_b.saturating_sub(1),
            _ if depth_p == 0 && depth_b == 0 && (c.is_alphanumeric() || c.is_whitespace()) => {
                cleaned.push(c.to_ascii_lowercase());
            }
            _ => {}
        }
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn titles_match(queued_title: &str, playing_title: Option<&str>) -> bool {
    let Some(pt) = playing_title else {
        return false;
    };
    let a = normalize_title(queued_title);
    let b = normalize_title(pt);
    !a.is_empty() && !b.is_empty() && (a == b || b.starts_with(&a) || a.starts_with(&b))
}

static TICK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Single-flight wrapper so 250 ms UI events never stack overlapping osascript calls.
pub(crate) fn spawn_music_queue_tick() {
    if TICK_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    tokio::task::spawn_blocking(|| {
        let _guard = ResetFlag(&TICK_IN_FLIGHT);
        tick_music_queue_auto_advance();
    });
}

struct ResetFlag(&'static AtomicBool);
impl Drop for ResetFlag {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Watch Spotify / Apple Music playback and automatically advance **Unison's**
/// queue before the player rolls into its own native queue.
pub(crate) fn tick_music_queue_auto_advance() {
    use std::time::{Duration, Instant};

    // Poll every ~450 ms so we catch track endings BEFORE Spotify/Music gapless rollover.
    {
        let mut t = music_tracker().lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if t.last_checked_at.is_some_and(|last| now.duration_since(last) < Duration::from_millis(450)) {
            return;
        }
        t.last_checked_at = Some(now);
        if t.last_advance_at.is_some_and(|last| now.duration_since(last) < Duration::from_secs(4)) {
            return;
        }
    }

    // Grab active queue item (Host or Local Queue) without holding the lock across osascript.
    let active_info: Option<(bool, String, String, String, String, bool)> = {
        let guard = lock_session();
        match &*guard {
            Session::Host(host) => {
                let has_more = host.queue.len() > 1;
                host.queue
                    .current()
                    .filter(|e| is_music_source(&e.item.source))
                    .map(|e| {
                        (
                            true,
                            e.item.id.clone(),
                            e.item.title.clone(),
                            e.item.source.clone(),
                            e.item.file_name.clone(),
                            has_more,
                        )
                    })
            }
            Session::Idle => {
                let q = local_queue().lock().unwrap_or_else(|e| e.into_inner());
                let has_more = q.len() > 1;
                q.current()
                    .filter(|e| is_music_source(&e.item.source))
                    .map(|e| {
                        (
                            false,
                            e.item.id.clone(),
                            e.item.title.clone(),
                            e.item.source.clone(),
                            e.item.file_name.clone(),
                            has_more,
                        )
                    })
            }
            _ => None,
        }
    };

    let Some((is_host, item_id, item_title, source, uri, has_more)) = active_info else {
        return;
    };
    if !has_more {
        return;
    }

    // Respect the ACTUAL resolved playback backend when an Apple Music track
    // fell back to Spotify or the embedded YouTube player.
    let (effective_source, effective_uri) = {
        let t = music_tracker().lock().unwrap_or_else(|e| e.into_inner());
        if t.active_item_id.as_deref() == Some(item_id.as_str()) {
            (
                t.active_source.clone().unwrap_or_else(|| source.clone()),
                t.active_uri.clone().unwrap_or_else(|| uri.clone()),
            )
        } else {
            (source.clone(), uri.clone())
        }
    };

    // Embedded YouTube player drives its own exact `ENDED` auto-advance event.
    if effective_source == "youtube_embed" {
        return;
    }

    // Support Spotify AND Apple Music (both library `music:track:` AND streaming `https://music.apple.com/...`).
    let app_name = match effective_source.as_str() {
        "spotify" => "Spotify",
        "apple_music" => "Music",
        _ => return,
    };

    let Some((playing, current_uri, current_title, dur_ms, pos_ms)) =
        crate::music_apps::query_playback_brief(app_name)
    else {
        return;
    };

    let matches_active = current_uri.as_deref() == Some(effective_uri.as_str())
        || titles_match(&item_title, current_title.as_deref());

    let should_advance = {
        let mut t = music_tracker().lock().unwrap_or_else(|e| e.into_inner());
        // If user switched to a different queued item, seed tracking state.
        if t.active_item_id.as_deref() != Some(item_id.as_str()) {
            t.active_item_id = Some(item_id.clone());
            t.active_source = Some(source.clone());
            t.active_uri = Some(uri.clone());
            t.launched_at = None;
            t.seen_playing = playing && matches_active;
            t.last_pos_ms = pos_ms;
            t.last_dur_ms = dur_ms;
            return;
        }
        let settled = t
            .launched_at
            .is_none_or(|at| Instant::now().duration_since(at) > Duration::from_secs(3));
        if playing && matches_active {
            t.seen_playing = true;
            t.last_pos_ms = pos_ms;
            t.last_dur_ms = dur_ms;
            // Advance slightly early (~2.2 s left) so the player never rolls into its native queue.
            dur_ms > 5_000 && pos_ms + 2_200 >= dur_ms
        } else if t.seen_playing && settled {
            let near_end = t.last_dur_ms > 5_000 && t.last_pos_ms + 10_000 >= t.last_dur_ms;
            let switched_away = !matches_active;
            near_end && (switched_away || !playing)
        } else {
            false
        }
    };

    if !should_advance {
        return;
    }

    let next_to_play: Option<(String, String, String, String, Option<HostQueueEntry>)> = if is_host {
        let mut guard = lock_session();
        if let Session::Host(host) = &mut *guard {
            host.queue.next().cloned().map(|entry| {
                let id = entry.item.id.clone();
                let title = entry.item.title.clone();
                let src = entry.item.source.clone();
                let u = entry.item.file_name.clone();
                if is_music_source(&src) {
                    broadcast_queue(host);
                    (id, title, src, u, None)
                } else {
                    (id, title, src, u, Some(entry))
                }
            })
        } else {
            None
        }
    } else {
        let mut q = local_queue().lock().unwrap_or_else(|e| e.into_inner());
        q.next().cloned().map(|entry| {
            (
                entry.item.id,
                entry.item.title,
                entry.item.source,
                entry.item.file_name,
                None,
            )
        })
    };

    if let Some((next_id, next_title, next_src, next_uri, file_entry)) = next_to_play {
        // Always pause the finishing app FIRST (before starting the next track,
        // even if it's on the same app) so there is zero race condition and the
        // finishing app NEVER rolls into its own native queue.
        crate::music_apps::pause_app_if_running(app_name);
        {
            let mut t = music_tracker().lock().unwrap_or_else(|e| e.into_inner());
            t.last_advance_at = Some(Instant::now());
        }
        record_launched_music_item(&next_id, &next_src, &next_uri);
        if let Some(entry) = file_entry {
            let mut guard = lock_session();
            if let Session::Host(host) = &mut *guard {
                let _ = load_queue_entry(host, &entry, true);
            }
        } else if is_music_source(&next_src) {
            std::thread::spawn(move || {
                match crate::music_apps::play_track_sync(&next_src, &next_uri, &next_title) {
                    Ok(resolved) => record_resolved_playback(&next_id, &resolved),
                    Err(e) => tracing::warn!("Could not auto-advance queued music track: {e}"),
                }
            });
        }
    }
}

/// Switch the host's active playback to `entry`, replacing any previous file
/// player (or stopping live capture) while keeping all connected speakers alive.
/// Music-app entries (Spotify, Apple Music, YouTube Music) launch directly in
/// their app so system audio capture keeps sharing them in sync.
pub(crate) fn load_queue_entry(host: &mut HostSession, entry: &HostQueueEntry, play: bool) -> Result<(), String> {
    if is_music_source(&entry.item.source) {
        if play {
            record_launched_music_item(&entry.item.id, &entry.item.source, &entry.item.file_name);
            let item_id = entry.item.id.clone();
            let source = entry.item.source.clone();
            let uri = entry.item.file_name.clone();
            let title = entry.item.title.clone();
            std::thread::spawn(move || {
                match crate::music_apps::play_track_sync(&source, &uri, &title) {
                    Ok(resolved) => record_resolved_playback(&item_id, &resolved),
                    Err(e) => tracing::warn!("Could not launch queued music track: {e}"),
                }
            });
        }
        broadcast_queue(host);
        return Ok(());
    }
    crate::music_apps::emit_yt_stop();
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
                Message::QueueAddMusic(req) => {
                    let clean_title = req.title.trim();
                    let clean_uri = req.uri.trim();
                    if clean_title.is_empty() || !is_allowed_music_uri(clean_uri) {
                        continue;
                    }
                    let display = format_music_display(clean_title, req.artist.as_deref());
                    let src = if is_music_source(req.source.trim()) {
                        req.source.trim().to_string()
                    } else {
                        "link".to_string()
                    };
                    let mut guard = lock_session();
                    if let Session::Host(host) = &mut *guard {
                        host.queue.add(
                            PathBuf::new(),
                            display,
                            clean_uri.to_string(),
                            req.duration_ms,
                            msg.device_name,
                            msg.device_id,
                            src,
                            false,
                        );
                        broadcast_queue(host);
                    }
                }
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
                Message::RemoteControl(cmd) => {
                    apply_remote_control(cmd);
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

pub(crate) fn apply_remote_control(cmd: RemoteControlCommand) {
    // 1. Handle local file transport or queue-based Next/Prev under the session lock.
    let external: Option<(String, RemoteControlCommand)> = {
        let mut guard = lock_session();
        let Session::Host(host) = &mut *guard else {
            return;
        };
        if let Some(file) = &host.file {
            match cmd {
                RemoteControlCommand::PlayPause => {
                    if file.transport().playing {
                        if file.pause() {
                            flush_everywhere(host, Message::Pause);
                        }
                    } else {
                        file.play();
                    }
                    return;
                }
                RemoteControlCommand::Seek { position_ms } => {
                    if file.seek(position_ms).is_ok() {
                        flush_everywhere(host, Message::Seek(proto::SeekMessage { position: position_ms * 1_000_000 }));
                    }
                    return;
                }
                RemoteControlCommand::Next if !host.queue.is_empty() => {
                    apply_queue_command(host, QueueCommand::Next);
                    return;
                }
                RemoteControlCommand::Prev if !host.queue.is_empty() => {
                    apply_queue_command(host, QueueCommand::Prev);
                    return;
                }
                _ => return,
            }
        }
        // When streaming from Spotify / Apple Music / YT Music, route Next/Prev
        // through Unison's unified queue if it has items!
        if !host.queue.is_empty() {
            match cmd {
                RemoteControlCommand::Next => {
                    apply_queue_command(host, QueueCommand::Next);
                    return;
                }
                RemoteControlCommand::Prev => {
                    apply_queue_command(host, QueueCommand::Prev);
                    return;
                }
                _ => {}
            }
        }
        crate::music_apps::active_remote_target().map(|target| (target, cmd))
    };

    // 2. Execute external app AppleScript or embedded YT control outside the session lock.
    if let Some((target, cmd)) = external {
        if target == "youtube_embed" {
            match cmd {
                RemoteControlCommand::PlayPause => crate::music_apps::emit_yt_control("toggle", None),
                RemoteControlCommand::Seek { position_ms } => {
                    crate::music_apps::emit_yt_control("seek", Some(position_ms));
                }
                _ => {}
            }
        } else {
            std::thread::spawn(move || {
                let res = match cmd {
                    RemoteControlCommand::PlayPause => crate::music_apps::control_sync(&target, "play_pause"),
                    RemoteControlCommand::Next => crate::music_apps::control_sync(&target, "next"),
                    RemoteControlCommand::Prev => crate::music_apps::control_sync(&target, "prev"),
                    RemoteControlCommand::Seek { position_ms } => crate::music_apps::seek_sync(&target, position_ms),
                };
                if let Err(e) = res {
                    tracing::warn!("Remote control '{target}' failed: {e}");
                }
            });
        }
    }
}

/// Send a remote playback command (Play/Pause, Next, Prev, Seek) from a listening
/// guest to the host (or apply locally if called on the host).
#[tauri::command]
pub async fn remote_control(action: RemoteControlCommand) -> Result<(), String> {
    let outgoing = {
        let guard = lock_session();
        match &*guard {
            Session::Client(c) => Some(c.pipeline.outgoing_sender()),
            Session::Host(_) => None,
            _ => return Err("Not in a session.".into()),
        }
    };
    if let Some(tx) = outgoing {
        tx.send(Message::RemoteControl(action))
            .await
            .map_err(|_| "Lost connection to host.".to_string())
    } else {
        apply_remote_control(action);
        Ok(())
    }
}

pub(crate) fn apply_queue_command(host: &mut HostSession, cmd: QueueCommand) {
    match cmd {
        QueueCommand::Next => {
            let entry = host.queue.next().cloned().or_else(|| {
                let first_id = host.queue.snapshot().items.first()?.id.clone();
                host.queue.jump(&first_id).cloned()
            });
            if let Some(entry) = entry {
                let _ = load_queue_entry(host, &entry, true);
            } else {
                broadcast_queue(host);
            }
        }
        QueueCommand::Prev => {
            let entry = {
                let snap = host.queue.snapshot();
                let at_start = snap.items.len() > 1
                    && snap.current_id.as_deref() == snap.items.first().map(|i| i.id.as_str());
                if at_start {
                    let last_id = snap.items.last().map(|i| i.id.clone()).unwrap_or_default();
                    host.queue.jump(&last_id).cloned()
                } else {
                    host.queue.prev().cloned()
                }
            };
            if let Some(entry) = entry {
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
            crate::music_apps::emit_yt_stop();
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

/// Pre-session local queue so users can build, reorder, and edit a queue before
/// starting or joining a room. Automatically carried into the host session.
fn local_queue() -> &'static Mutex<SessionQueue> {
    static LOCAL_QUEUE: OnceLock<Mutex<SessionQueue>> = OnceLock::new();
    LOCAL_QUEUE.get_or_init(|| Mutex::new(SessionQueue::new()))
}

pub(crate) fn take_staged_queue() -> SessionQueue {
    let mut q = local_queue().lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *q)
}

#[tauri::command]
pub fn get_queue() -> QueueSnapshot {
    match &*lock_session() {
        Session::Host(host) => host.queue.snapshot(),
        Session::Client(client) => client.pipeline.queue_snapshot(),
        _ => local_queue().lock().unwrap_or_else(|e| e.into_inner()).snapshot(),
    }
}

/// Add a track from Spotify, Apple Music, YouTube Music, or a pasted link to
/// the queue (no file picker required). Works while hosting, joined as a guest
/// (relayed to host so playback runs only on the host), OR idle.
#[tauri::command]
pub async fn queue_add_music_track(
    title: String,
    artist: Option<String>,
    source: String,
    uri: String,
    duration_ms: u64,
) -> Result<QueueSnapshot, String> {
    let clean_title = title.trim().to_string();
    if clean_title.is_empty() {
        return Err("Track title cannot be empty.".into());
    }
    let clean_uri = uri.trim().to_string();
    if !is_allowed_music_uri(&clean_uri) {
        return Err("Track must have a valid Spotify, Apple Music, or https:// link.".into());
    }
    let display = format_music_display(&clean_title, artist.as_deref());
    let src = if is_music_source(source.trim()) {
        source.trim().to_string()
    } else {
        "link".to_string()
    };

    enum Outcome {
        Done(QueueSnapshot),
        SendToHost(tokio::sync::mpsc::Sender<Message>, QueueAddMusicMessage),
    }

    let outcome = {
        let mut guard = lock_session();
        match &mut *guard {
            Session::Host(host) => {
                host.queue.add(
                    PathBuf::new(),
                    display,
                    clean_uri,
                    duration_ms,
                    device_name(),
                    host.host_id,
                    src,
                    false,
                );
                broadcast_queue(host);
                Outcome::Done(host.queue.snapshot())
            }
            Session::Client(c) => Outcome::SendToHost(
                c.pipeline.outgoing_sender(),
                QueueAddMusicMessage {
                    title: clean_title,
                    artist: artist.map(|a| a.trim().to_string()).filter(|a| !a.is_empty()),
                    source: src,
                    uri: clean_uri,
                    duration_ms,
                },
            ),
            _ => {
                let mut q = local_queue().lock().unwrap_or_else(|e| e.into_inner());
                q.add(
                    PathBuf::new(),
                    display,
                    clean_uri,
                    duration_ms,
                    device_name(),
                    Uuid::nil(),
                    src,
                    false,
                );
                Outcome::Done(q.snapshot())
            }
        }
    };

    match outcome {
        Outcome::Done(snapshot) => Ok(snapshot),
        Outcome::SendToHost(outgoing, msg) => {
            outgoing
                .send(Message::QueueAddMusic(msg))
                .await
                .map_err(|_| "Lost connection to host.".to_string())?;
            Ok(get_queue())
        }
    }
}

/// Add a local audio file to the collaborative session queue.
/// Works whether hosting, joined as a client, OR idle (staged locally).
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
        Idle(QueueSnapshot),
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
            _ => {
                let mut q = local_queue().lock().unwrap_or_else(|e| e.into_inner());
                q.add(
                    path.clone(),
                    title.clone(),
                    info.name.clone(),
                    info.duration_ms,
                    device_name(),
                    Uuid::nil(),
                    "local",
                    false,
                );
                Role::Idle(q.snapshot())
            }
        }
    };

    match role {
        Role::Host(snapshot) | Role::Idle(snapshot) => Ok(snapshot),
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
            _ => {
                local_queue().lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
                return Ok(());
            }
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
            _ => {
                local_queue()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .move_item(from_index, to_index);
                return Ok(());
            }
        }
    };
    outgoing
        .send(Message::QueueMove(QueueMoveMessage { from_index, to_index }))
        .await
        .map_err(|_| "Lost connection to host.".to_string())
}

#[tauri::command]
pub async fn queue_action(action: QueueCommand) -> Result<(), String> {
    enum Outcome {
        Done,
        PlayMusic { item_id: String, source: String, uri: String, title: String },
        SendToHost(tokio::sync::mpsc::Sender<Message>, QueueCommand),
    }

    let outcome = {
        let mut guard = lock_session();
        match &mut *guard {
            Session::Host(host) => {
                apply_queue_command(host, action);
                Outcome::Done
            }
            Session::Client(c) => Outcome::SendToHost(c.pipeline.outgoing_sender(), action),
            _ => {
                let mut q = local_queue().lock().unwrap_or_else(|e| e.into_inner());
                let entry_to_play = match action {
                    QueueCommand::Next => q.next().cloned().or_else(|| {
                        let first_id = q.snapshot().items.first()?.id.clone();
                        q.jump(&first_id).cloned()
                    }),
                    QueueCommand::Prev => {
                        let snap = q.snapshot();
                        let at_start = snap.items.len() > 1
                            && snap.current_id.as_deref() == snap.items.first().map(|i| i.id.as_str());
                        if at_start {
                            let last_id = snap.items.last().map(|i| i.id.clone()).unwrap_or_default();
                            q.jump(&last_id).cloned()
                        } else {
                            q.prev().cloned()
                        }
                    }
                    QueueCommand::Jump { id } => q.jump(&id).cloned(),
                    QueueCommand::Clear => {
                        q.clear();
                        crate::music_apps::emit_yt_stop();
                        None
                    }
                };
                if let Some(entry) = entry_to_play {
                    if is_music_source(&entry.item.source) {
                        record_launched_music_item(&entry.item.id, &entry.item.source, &entry.item.file_name);
                        Outcome::PlayMusic {
                            item_id: entry.item.id,
                            source: entry.item.source,
                            uri: entry.item.file_name,
                            title: entry.item.title,
                        }
                    } else {
                        Outcome::Done
                    }
                } else {
                    Outcome::Done
                }
            }
        }
    };

    match outcome {
        Outcome::Done => Ok(()),
        Outcome::PlayMusic { item_id, source, uri, title } => {
            tracing::info!("Queue action launching music track: source={source} uri={uri} title={title}");
            let resolved = tokio::task::spawn_blocking(move || {
                crate::music_apps::play_track_sync(&source, &uri, &title)
            })
            .await
            .map_err(|e| format!("Failed to launch track: {e}"))??;
            record_resolved_playback(&item_id, &resolved);
            Ok(())
        }
        Outcome::SendToHost(outgoing, action) => outgoing
            .send(Message::QueueAction(action))
            .await
            .map_err(|_| "Lost connection to host.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize_title, titles_match};

    #[test]
    fn normalize_title_strips_artist_and_qualifiers() {
        assert_eq!(normalize_title("Cradles — Sub Urban"), "cradles");
        assert_eq!(
            normalize_title("Nazar Lag Jayegi (From \"Nazar Lag Jayegi\") - Millind Gaba"),
            "nazar lag jayegi"
        );
        assert_eq!(normalize_title("Suzume [feat. Toaka]"), "suzume");
        assert_eq!(normalize_title("Kesariya (From Brahmastra)"), "kesariya");
    }

    #[test]
    fn titles_match_across_platforms() {
        assert!(titles_match("Cradles — Sub Urban", Some("Cradles")));
        assert!(titles_match(
            "Kesariya — Pritam",
            Some("Kesariya (From \"Brahmastra\")")
        ));
        assert!(titles_match("Suzume [Official Audio]", Some("Suzume — RADWIMPS")));
        assert!(!titles_match("Cradles — Sub Urban", Some("Suzume")));
        assert!(!titles_match("Cradles", None));
    }
}
