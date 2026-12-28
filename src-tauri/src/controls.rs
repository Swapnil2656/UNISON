//! Commands behind the full interface: per-speaker controls, file transport,
//! output devices, finding sessions, previewing files, auto-align, and the
//! live event feed the interface listens to.

use std::path::Path;
use std::sync::{mpsc as std_mpsc, Mutex};
use std::time::Duration;

use serde::Serialize;
use syncspeaker_audio as audio;
use syncspeaker_discovery as discovery;
use syncspeaker_engine::{effective_settings, FilePlayer, HostPipeline, SpeakerSetup, Transport, MAX_SPEAKER_DELAY_MS};
use syncspeaker_network::ConnectedClient;
use syncspeaker_protocol::{self as proto, ChannelMode, Message, TestTone};
use tauri::{AppHandle, Emitter};

use crate::commands::{get_status, lan_addresses, lock_session, spawn_player, AppStatus, HostSession, Session};

/// How often the interface is sent fresh status and telemetry
const EVENT_INTERVAL: Duration = Duration::from_millis(250);

/// The test tone that identifies a speaker in the room
const TEST_TONE: TestTone = TestTone { frequency_hz: 440.0, duration_ms: 1500 };

/// Lowest master gain; anything at or below it is silence
const GAIN_FLOOR_DB: f32 = -60.0;
const GAIN_CEILING_DB: f32 = 6.0;

fn with_host<R>(f: impl FnOnce(&mut HostSession) -> Result<R, String>) -> Result<R, String> {
    match &mut *lock_session() {
        Session::Host(host) => f(host),
        _ => Err("Not hosting a session.".into()),
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Output devices
// ─────────────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct OutputDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub transport: audio::DeviceTransport,
    pub is_bluetooth: bool,
    pub suggested_delay_ms: Option<f32>,
}

#[tauri::command]
pub fn list_output_devices() -> Vec<OutputDeviceInfo> {
    audio::list_output_device_details()
        .into_iter()
        .filter(|d| d.name != audio::SYSTEM_SOUND_DEVICE_NAME)
        .map(|d| OutputDeviceInfo {
            id: d.name.clone(),
            name: d.name,
            is_default: d.is_default,
            transport: d.transport,
            is_bluetooth: d.is_bluetooth,
            suggested_delay_ms: d.suggested_delay_ms,
        })
        .collect()
}

/// Move this computer's playback to another output device, mid-session.
#[tauri::command]
pub fn set_output_device(device_name: String) -> Result<(), String> {
    let mut session = lock_session();
    let (handle, stop_player, output_device) = match &mut *session {
        Session::Host(host) => {
            // Playing into the device being captured would feed back forever.
            if host.source_kind == crate::commands::SourceKind::Device && host.input_device == device_name {
                return Err(format!(
                    "'{device_name}' is the sound being shared; playing into it would feed back. Choose your speakers."
                ));
            }
            if host.original_stays_audible {
                return Err("This PC plays the shared sound through its own speakers directly. \
                            Install VB-CABLE to choose where the host plays."
                    .into());
            }
            (host.monitor.clone(), &mut host.stop_player, &mut host.output_device)
        }
        Session::Client(client) => (
            client.pipeline.player().clone(),
            &mut client.stop_player,
            &mut client.output_device,
        ),
        _ => return Err("Not in a session.".into()),
    };

    // Stop the old player first so two never drain the same audio at once.
    let (placeholder, _) = std_mpsc::channel();
    drop(std::mem::replace(stop_player, placeholder));
    match spawn_player(Some(device_name.clone()), handle.clone()) {
        Ok(stop) => {
            *stop_player = stop;
            *output_device = device_name;
            Ok(())
        }
        Err(e) => {
            // Fall back to the previous device rather than going silent.
            if let Ok(stop) = spawn_player(Some(output_device.clone()), handle) {
                *stop_player = stop;
            }
            Err(e)
        }
    }
}

#[tauri::command]
pub fn get_local_addresses() -> Vec<String> {
    lan_addresses()
}

// ─────────────────────────────────────────────────────────────────────────
// File transport and master gain (host)
// ─────────────────────────────────────────────────────────────────────────

fn with_file<R>(f: impl FnOnce(&HostSession, &FilePlayer) -> Result<R, String>) -> Result<R, String> {
    with_host(|host| match &host.file {
        Some(file) => f(host, file),
        None => Err("Play, pause and seek apply to an audio file. This session shares the computer's sound.".into()),
    })
}

/// Silence what the speakers and this computer have queued: used when the
/// timeline jumps (pause, stop, seek)
pub(crate) fn flush_everywhere(host: &HostSession, message: Message) {
    let _ = host.server.broadcast_message(&message);
    host.pipeline.flush();
}

#[tauri::command]
pub fn play() -> Result<(), String> {
    with_file(|_, file| {
        file.play();
        Ok(())
    })
}

#[tauri::command]
pub fn pause() -> Result<(), String> {
    with_file(|host, file| {
        if file.pause() {
            flush_everywhere(host, Message::Pause);
        }
        Ok(())
    })
}

#[tauri::command]
pub fn stop_playback() -> Result<(), String> {
    with_file(|host, file| {
        file.stop();
        flush_everywhere(host, Message::Stop);
        Ok(())
    })
}

#[tauri::command]
pub fn seek(position_ms: u64) -> Result<(), String> {
    with_file(|host, file| {
        file.seek(position_ms).map_err(|e| format!("{e:#}"))?;
        flush_everywhere(host, Message::Seek(proto::SeekMessage { position: position_ms * 1_000_000 }));
        Ok(())
    })
}

#[tauri::command]
pub fn set_loop(enabled: bool) -> Result<(), String> {
    with_file(|_, file| {
        file.set_loop(enabled);
        Ok(())
    })
}

/// Master gain in dB, -60 (silence) to +6. Returns what was applied.
#[tauri::command]
pub fn set_master_gain(db: f32) -> Result<f32, String> {
    let db = if db.is_finite() { db.clamp(GAIN_FLOOR_DB, GAIN_CEILING_DB) } else { GAIN_FLOOR_DB };
    let gain = if db <= GAIN_FLOOR_DB { 0.0 } else { 10f32.powf(db / 20.0) };
    with_host(|host| {
        host.pipeline.set_gain(gain);
        host.gain_db = db;
        Ok(db)
    })
}

/// Current master 3-band EQ & soft limiter settings
#[tauri::command]
pub fn get_eq_settings() -> audio::EqSettings {
    match &*lock_session() {
        Session::Host(host) => host.pipeline.eq(),
        _ => audio::EqSettings::default(),
    }
}

/// Update master 3-band EQ & soft limiter settings in real time
#[tauri::command]
pub fn set_eq_settings(settings: audio::EqSettings) -> Result<audio::EqSettings, String> {
    let clamped = settings.clamped();
    with_host(|host| {
        host.pipeline.set_eq(clamped);
        Ok(clamped)
    })
}

// ─────────────────────────────────────────────────────────────────────────
// Speakers (host)
// ─────────────────────────────────────────────────────────────────────────

/// One joined speaker, as the host's mixer shows it
#[derive(Debug, Clone, Serialize)]
pub struct ClientSpeakerInfo {
    pub id: String,
    pub name: String,
    pub addr: String,
    pub platform: String,
    pub rtt_ms: f32,
    pub volume: f32,
    pub muted: bool,
    pub channel_mode: String,
    pub delay_ms: f32,
    pub phase_inverted: bool,
    pub balance: f32,
    pub solo: bool,
    /// "syncing", "locked" (in sync and playing) or "muted"
    pub status: String,
    pub synced: bool,
    pub output_latency_ms: Option<f32>,
    pub buffer_ms: f32,
    pub packets_received: u64,
    pub packets_dropped: u64,
}

fn channel_mode_name(mode: ChannelMode) -> &'static str {
    match mode {
        ChannelMode::Stereo => "Stereo",
        ChannelMode::Left => "Left",
        ChannelMode::Right => "Right",
        ChannelMode::Mono => "Mono",
    }
}

fn parse_channel_mode(mode: &str) -> Result<ChannelMode, String> {
    match mode.trim().to_lowercase().replace([' ', '_', '-'], "").as_str() {
        "stereo" | "lr" => Ok(ChannelMode::Stereo),
        "left" | "l" => Ok(ChannelMode::Left),
        "right" | "r" => Ok(ChannelMode::Right),
        "mono" | "monosum" => Ok(ChannelMode::Mono),
        _ => Err(format!("'{mode}' is not a channel mode (Stereo, Left, Right or Mono).")),
    }
}

fn speakers_of(host: &HostSession) -> Vec<ClientSpeakerInfo> {
    let clients = host.server.clients();
    let any_solo = clients.iter().any(|c| host.mixer.setup(&c.device_name).solo);
    clients
        .into_iter()
        .map(|client| {
            let setup = host.mixer.setup(&client.device_name);
            let heard = effective_settings(&setup, any_solo);
            let report = client.report.unwrap_or_default();
            let status = if client.report.is_none() || !report.synced {
                "syncing"
            } else if heard.muted || heard.volume == 0.0 {
                "muted"
            } else {
                "locked"
            };
            ClientSpeakerInfo {
                id: client.device_id.to_string(),
                name: client.device_name.clone(),
                addr: client.address.clone(),
                platform: format!("{:?}", client.platform),
                rtt_ms: report.rtt_ms,
                volume: setup.settings.volume,
                muted: setup.settings.muted,
                channel_mode: channel_mode_name(setup.settings.channel_mode).into(),
                delay_ms: setup.settings.delay_ms,
                phase_inverted: setup.settings.phase_inverted,
                balance: setup.settings.balance,
                solo: setup.solo,
                status: status.into(),
                synced: report.synced,
                output_latency_ms: (report.output_latency_ms >= 0.0).then_some(report.output_latency_ms),
                buffer_ms: report.buffer_ms,
                packets_received: report.packets_received,
                packets_dropped: report.packets_dropped,
            }
        })
        .collect()
}

#[tauri::command]
pub fn list_clients() -> Vec<ClientSpeakerInfo> {
    with_host(|host| Ok(speakers_of(host))).unwrap_or_default()
}

fn find_client(host: &HostSession, client_id: &str) -> Result<ConnectedClient, String> {
    host.server
        .clients()
        .into_iter()
        .find(|c| c.device_id.to_string() == client_id)
        .ok_or_else(|| "That speaker is no longer connected.".to_string())
}

fn update_speaker(client_id: &str, change: impl FnOnce(&mut SpeakerSetup)) -> Result<(), String> {
    with_host(|host| {
        let client = find_client(host, client_id)?;
        host.mixer.update(&client.device_name, change);
        Ok(())
    })
}

#[tauri::command]
pub fn set_client_volume(client_id: String, volume: f32) -> Result<(), String> {
    let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
    update_speaker(&client_id, |s| s.settings.volume = volume)
}

#[tauri::command]
pub fn set_client_mute(client_id: String, muted: bool) -> Result<(), String> {
    update_speaker(&client_id, |s| s.settings.muted = muted)
}

#[tauri::command]
pub fn set_client_delay(client_id: String, delay_ms: f32) -> Result<(), String> {
    let delay = if delay_ms.is_finite() { delay_ms.clamp(-MAX_SPEAKER_DELAY_MS, MAX_SPEAKER_DELAY_MS) } else { 0.0 };
    update_speaker(&client_id, |s| s.settings.delay_ms = delay)
}

#[tauri::command]
pub fn set_client_channel_mode(client_id: String, mode: String) -> Result<(), String> {
    let mode = parse_channel_mode(&mode)?;
    update_speaker(&client_id, |s| s.settings.channel_mode = mode)
}

#[tauri::command]
pub fn set_client_phase_invert(client_id: String, inverted: bool) -> Result<(), String> {
    update_speaker(&client_id, |s| s.settings.phase_inverted = inverted)
}

#[tauri::command]
pub fn set_client_balance(client_id: String, balance: f32) -> Result<(), String> {
    let balance = if balance.is_finite() { balance.clamp(-1.0, 1.0) } else { 0.0 };
    update_speaker(&client_id, |s| s.settings.balance = balance)
}

#[tauri::command]
pub fn set_client_solo(client_id: String, solo: bool) -> Result<(), String> {
    update_speaker(&client_id, |s| s.solo = solo)
}

#[tauri::command]
pub fn kick_client(client_id: String) -> Result<(), String> {
    with_host(|host| {
        let client = find_client(host, &client_id)?;
        if host
            .server
            .remove_client(client.device_id, "The host removed this speaker from the session.")
        {
            Ok(())
        } else {
            Err("That speaker is no longer connected.".into())
        }
    })
}

#[tauri::command]
pub fn send_test_tone(client_id: String) -> Result<(), String> {
    with_host(|host| {
        let client = find_client(host, &client_id)?;
        if host.server.send_to(client.device_id, &Message::TestTone(TEST_TONE)) {
            Ok(())
        } else {
            Err("That speaker is no longer connected.".into())
        }
    })
}

/// Put every speaker back to defaults, including the host's own delay
#[tauri::command]
pub fn reset_matrix() -> Result<(), String> {
    with_host(|host| {
        host.mixer.reset();
        host.pipeline.set_monitor_delay_ms(0.0);
        Ok(())
    })
}

#[derive(Debug, Serialize)]
pub struct CalibrationResult {
    pub success: bool,
    pub message: String,
    pub measured_delays: Vec<ClientSpeakerInfo>,
    /// Delay given to the host's own speakers
    pub host_delay_ms: f32,
}

/// What auto-align should set, given each speaker's sound-card delay:
/// every speaker is delayed to match the slowest one, so all are heard
/// together. Returns `(slowest, delay for each)`, or `None` with fewer than
/// two measurements.
pub fn alignment(latencies: &[f32]) -> Option<(f32, Vec<f32>)> {
    if latencies.len() < 2 {
        return None;
    }
    let slowest = latencies.iter().copied().fold(f32::MIN, f32::max);
    let delays = latencies
        .iter()
        .map(|l| ((slowest - l).clamp(0.0, MAX_SPEAKER_DELAY_MS) * 10.0).round() / 10.0)
        .collect();
    Some((slowest, delays))
}

/// Auto-align: delay each speaker so that all are heard at the same moment,
/// using the delay each sound card reports (Bluetooth and some USB devices
/// add a lot). Network delay is not involved: clock sync already removes it.
#[tauri::command]
pub fn run_calibration() -> Result<CalibrationResult, String> {
    with_host(|host| {
        // The speakers that report their delay, then the host itself
        let mut names: Vec<Option<String>> = Vec::new();
        let mut latencies: Vec<f32> = Vec::new();
        for client in host.server.clients() {
            if let Some(latency) = client.report.map(|r| r.output_latency_ms).filter(|l| *l >= 0.0) {
                names.push(Some(client.device_name.clone()));
                latencies.push(latency);
            }
        }
        if let Some(latency) = host.monitor.output_latency_ms() {
            names.push(None);
            latencies.push(latency);
        }

        let Some((slowest, delays)) = alignment(&latencies) else {
            return Ok(CalibrationResult {
                success: false,
                message: "Auto-align needs at least two speakers that report their sound card's delay. \
                          Wait a few seconds after a speaker joins and try again."
                    .into(),
                measured_delays: speakers_of(host),
                host_delay_ms: host.pipeline.monitor_delay_ms(),
            });
        };

        for (name, delay) in names.iter().zip(&delays) {
            match name {
                Some(name) => {
                    host.mixer.update(name, |s| s.settings.delay_ms = *delay);
                }
                None => host.pipeline.set_monitor_delay_ms(*delay),
            }
        }
        let skipped = host.server.clients().len() + 1 - latencies.len();
        let mut message = format!(
            "Aligned {} outputs to the slowest one ({slowest:.1} ms).",
            latencies.len()
        );
        if skipped > 0 {
            message.push_str(&format!(" {skipped} did not report a delay yet and were left as they were."));
        }
        Ok(CalibrationResult {
            success: true,
            message,
            measured_delays: speakers_of(host),
            host_delay_ms: host.pipeline.monitor_delay_ms(),
        })
    })
}

// ─────────────────────────────────────────────────────────────────────────
// Finding sessions
// ─────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredHostInfo {
    pub name: String,
    pub address: String,
    pub port: u16,
    pub code: String,
    pub protocol_version: Option<u8>,
    /// Same app version as this computer, so it can be joined
    pub compatible: bool,
}

impl From<&discovery::DiscoveredHost> for DiscoveredHostInfo {
    fn from(host: &discovery::DiscoveredHost) -> Self {
        Self {
            name: host.name.clone(),
            address: host.addresses.first().map(|a| a.to_string()).unwrap_or_default(),
            port: host.port,
            code: host.code.clone(),
            protocol_version: host.protocol_version,
            compatible: host.protocol_version == Some(proto::PROTOCOL_VERSION),
        }
    }
}

/// Every session on the local network. Each is also sent as a `lan_host`
/// event the moment it answers.
#[tauri::command]
pub async fn scan_lan(app: AppHandle) -> Result<Vec<DiscoveredHostInfo>, String> {
    let own_code = match &*lock_session() {
        Session::Host(host) => Some(host.code.clone()),
        _ => None,
    };
    let found = tokio::task::spawn_blocking(move || {
        discovery::browse_sessions(Duration::from_secs(3), |host| {
            if own_code.as_deref() != Some(host.code.as_str()) {
                let _ = app.emit("lan_host", DiscoveredHostInfo::from(host));
            }
        })
        .map(|hosts| (hosts, own_code))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))?;

    let (hosts, own_code) = found;
    Ok(hosts
        .iter()
        .filter(|h| own_code.as_deref() != Some(h.code.as_str()))
        .map(DiscoveredHostInfo::from)
        .collect())
}

// ─────────────────────────────────────────────────────────────────────────
// Files and previewing them
// ─────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn get_audio_file_info(file_path: String) -> Result<audio::AudioFileInfo, String> {
    audio::audio_file_info(Path::new(&file_path)).map_err(|e| format!("{e:#}"))
}

struct Audition {
    file: FilePlayer,
    _pipeline: HostPipeline,
    _stop_player: std_mpsc::Sender<()>,
}

static AUDITION: Mutex<Option<Audition>> = Mutex::new(None);

/// Play a file on this computer only, before sharing it
#[tauri::command]
pub async fn audition_audio_file(file_path: String, output_device: Option<String>) -> Result<String, String> {
    if !matches!(&*lock_session(), Session::Idle) {
        return Err("Stop the current session to preview a file.".into());
    }
    stop_audition_now();

    let path = Path::new(&file_path);
    let info = audio::audio_file_info(path).map_err(|e| format!("{e:#}"))?;
    let handle = audio::PlayerHandle::new();
    let stop_player = spawn_player(output_device, handle.clone())?;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    // A short delay is enough when nothing crosses the network.
    let file = FilePlayer::start(path, tx, 120_000_000, true).map_err(|e| format!("{e:#}"))?;
    let pipeline = HostPipeline::start_local(rx, handle.buffer());

    *AUDITION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Audition {
        file,
        _pipeline: pipeline,
        _stop_player: stop_player,
    });
    Ok(format!("Previewing {}", info.name))
}

#[tauri::command]
pub fn stop_audition() {
    stop_audition_now();
}

/// The preview's progress, while one is playing
#[tauri::command]
pub fn get_audition() -> Option<Transport> {
    let mut audition = AUDITION.lock().unwrap_or_else(|e| e.into_inner());
    let transport = audition.as_ref()?.file.transport();
    if !transport.playing {
        *audition = None; // reached the end
    }
    Some(transport)
}

pub(crate) fn stop_audition_now() {
    AUDITION.lock().unwrap_or_else(|e| e.into_inner()).take();
}

// ─────────────────────────────────────────────────────────────────────────
// This computer's own volume (joined speaker)
// ─────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn set_client_output_volume(volume: f32) -> Result<(), String> {
    match &mut *lock_session() {
        Session::Client(client) => {
            client.local_volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
            client.apply_local_volume();
            Ok(())
        }
        _ => Err("Not joined to a session.".into()),
    }
}

#[tauri::command]
pub fn set_client_output_mute(muted: bool) -> Result<(), String> {
    match &mut *lock_session() {
        Session::Client(client) => {
            client.local_muted = muted;
            client.apply_local_volume();
            Ok(())
        }
        _ => Err("Not joined to a session.".into()),
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Live events
// ─────────────────────────────────────────────────────────────────────────

fn to_db(level: f32) -> f32 {
    if level <= 0.000_001 {
        -120.0
    } else {
        20.0 * level.log10()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct HostTelemetry {
    pub packets_sent: u64,
    pub buffer_health_pct: f32,
    pub active_sockets: usize,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub level_db_per_channel: [f32; 2],
    pub rms_db: f32,
    pub peak_db: f32,
    pub sample_position: u64,
    pub total_samples: u64,
    pub is_playing: bool,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientTelemetry {
    pub state: String,
    pub clock_offset_ms: f64,
    pub rtt_ms: f64,
    pub drift_ms_per_s: f64,
    pub jitter_buffer_ms: f64,
    pub jitter_fill_pct: f64,
    pub packets_received: u64,
    pub packets_dropped: u64,
    pub is_synced: bool,
    pub output_latency_ms: Option<f32>,
}

fn host_telemetry(status: &AppStatus) -> Option<HostTelemetry> {
    let host = status.host.as_ref()?;
    let transport = host.transport.as_ref();
    let rate = proto::DEFAULT_SAMPLE_RATE as u64;
    Some(HostTelemetry {
        packets_sent: host.audio.packets_sent,
        buffer_health_pct: 100.0,
        active_sockets: host.speakers.len(),
        position_ms: transport.map_or(0, |t| t.position_ms),
        duration_ms: transport.map_or(0, |t| t.duration_ms),
        level_db_per_channel: [to_db(host.audio.peak_left), to_db(host.audio.peak_right)],
        rms_db: to_db(host.audio.rms),
        peak_db: to_db(host.audio.peak_left.max(host.audio.peak_right)),
        sample_position: transport.map_or(0, |t| t.position_ms * rate / 1000),
        total_samples: transport.map_or(0, |t| t.duration_ms * rate / 1000),
        // A live capture is always "playing"; a file only when it is.
        is_playing: transport.map_or(true, |t| t.playing),
        uptime_secs: host.uptime_secs,
    })
}

fn client_telemetry(status: &AppStatus) -> Option<ClientTelemetry> {
    let client = status.client.as_ref()?;
    let s = &client.sync;
    Some(ClientTelemetry {
        state: format!("{:?}", s.sync_state).to_lowercase(),
        clock_offset_ms: s.offset_ms,
        rtt_ms: s.rtt_ms,
        drift_ms_per_s: s.drift_ms_per_sec,
        jitter_buffer_ms: s.buffer_ms,
        jitter_fill_pct: (s.buffer_ms / proto::PLAYOUT_DELAY_MS as f64 * 100.0).clamp(0.0, 100.0),
        packets_received: s.packets_received,
        packets_dropped: s.late_drops,
        is_synced: s.ready,
        output_latency_ms: s.output_latency_ms,
    })
}

/// Send the interface fresh status and telemetry four times a second
pub fn start_events(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            {
                let mut guard = lock_session();
                if let Session::Host(host) = &mut *guard {
                    crate::queue::tick_auto_advance(host);
                }
            }
            let status = get_status();
            if let Some(telemetry) = host_telemetry(&status) {
                let _ = app.emit("host_telemetry", telemetry);
                let _ = app.emit("clients", list_clients());
            }
            if let Some(telemetry) = client_telemetry(&status) {
                let _ = app.emit("client_telemetry", telemetry);
            }
            let _ = app.emit("queue", crate::queue::get_queue());
            let _ = app.emit("status", status);
            tokio::time::sleep(EVENT_INTERVAL).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_align_delays_everyone_to_the_slowest_output() {
        // Speakers at 10 ms and 40 ms, Bluetooth at 180 ms
        let (slowest, delays) = alignment(&[10.0, 180.0, 40.0]).unwrap();
        assert_eq!(slowest, 180.0);
        assert_eq!(delays, vec![170.0, 0.0, 140.0]);
    }

    #[test]
    fn auto_align_needs_two_measurements_and_stays_in_range() {
        assert!(alignment(&[]).is_none());
        assert!(alignment(&[12.0]).is_none());
        let (_, delays) = alignment(&[1.0, 900.0]).unwrap();
        assert_eq!(delays[0], MAX_SPEAKER_DELAY_MS);
        let (_, delays) = alignment(&[10.04, 10.0]).unwrap();
        assert_eq!(delays, vec![0.0, 0.0]); // rounded to 0.1 ms
    }

    #[test]
    fn channel_modes_are_read_leniently() {
        assert_eq!(parse_channel_mode("Stereo"), Ok(ChannelMode::Stereo));
        assert_eq!(parse_channel_mode("left"), Ok(ChannelMode::Left));
        assert_eq!(parse_channel_mode("R"), Ok(ChannelMode::Right));
        assert_eq!(parse_channel_mode("Mono Sum"), Ok(ChannelMode::Mono));
        assert_eq!(parse_channel_mode("MonoSum"), Ok(ChannelMode::Mono));
        assert!(parse_channel_mode("Rear-R").is_err());
        for mode in [ChannelMode::Stereo, ChannelMode::Left, ChannelMode::Right, ChannelMode::Mono] {
            assert_eq!(parse_channel_mode(channel_mode_name(mode)), Ok(mode));
        }
    }

    #[test]
    fn decibels() {
        assert!((to_db(1.0)).abs() < 1e-6);
        assert!((to_db(0.5) + 6.02).abs() < 0.01);
        assert_eq!(to_db(0.0), -120.0);
    }
}
