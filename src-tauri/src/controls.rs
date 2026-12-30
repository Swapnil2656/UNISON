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

static SAVED_EQ: Mutex<audio::EqSettings> = Mutex::new(audio::EqSettings {
    low_db: 0.0,
    mid_db: 0.0,
    high_db: 0.0,
    limiter_enabled: false,
});

struct LocalMonitor {
    pipeline: HostPipeline,
    _stop_capture: std_mpsc::Sender<()>,
    _stop_player: std_mpsc::Sender<()>,
    started_at: std::time::Instant,
}

static LOCAL_MONITOR: Mutex<Option<LocalMonitor>> = Mutex::new(None);

pub(crate) fn saved_eq() -> audio::EqSettings {
    *SAVED_EQ.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn stop_local_monitor_now() {
    let _ = LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()).take();
    stop_passive_meter_now();
}

// ─────────────────────────────────────────────────────────────────────────
// Passive default-on unmuted FFT meter (zero muting, zero latency, no BlackHole)
// ─────────────────────────────────────────────────────────────────────────

struct PassiveStats {
    peak_left: std::sync::atomic::AtomicU32,
    peak_right: std::sync::atomic::AtomicU32,
    rms: std::sync::atomic::AtomicU32,
    has_signal: std::sync::atomic::AtomicBool,
    spectrum: Mutex<[f32; syncspeaker_engine::SPECTRUM_BANDS]>,
}

struct PassiveMeter {
    stats: std::sync::Arc<PassiveStats>,
    _stop_capture: std_mpsc::Sender<()>,
    task: tauri::async_runtime::JoinHandle<()>,
}

impl Drop for PassiveMeter {
    fn drop(&mut self) {
        self.task.abort();
    }
}

static PASSIVE_METER: Mutex<Option<PassiveMeter>> = Mutex::new(None);
static PASSIVE_LAST_TRY: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn stop_passive_meter_now() {
    let _ = PASSIVE_METER.lock().unwrap_or_else(|e| e.into_inner()).take();
    *PASSIVE_LAST_TRY.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

fn maybe_start_passive_meter() {
    if !audio::native_system_capture_supported() || audio::builtin_capture_keeps_original_audible() {
        return;
    }
    if !matches!(&*lock_session(), Session::Idle) {
        return;
    }
    if LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    if PASSIVE_METER.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    {
        let mut last = PASSIVE_LAST_TRY.lock().unwrap_or_else(|e| e.into_inner());
        let now = std::time::Instant::now();
        if last.is_some_and(|t| now.duration_since(t) < Duration::from_secs(10)) {
            return;
        }
        *last = Some(now);
    }

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<proto::AudioPacket>();
    let Ok((_cap_stats, stop_capture)) = crate::commands::spawn_capture_with_options(
        crate::commands::CaptureSource::ThisComputer,
        tx,
        0,
        false, // UNMUTED: never silences Spotify/Apple Music/YT Music!
    ) else {
        return;
    };

    let stats = std::sync::Arc::new(PassiveStats {
        peak_left: std::sync::atomic::AtomicU32::new(0),
        peak_right: std::sync::atomic::AtomicU32::new(0),
        rms: std::sync::atomic::AtomicU32::new(0),
        has_signal: std::sync::atomic::AtomicBool::new(false),
        spectrum: Mutex::new([0.0; syncspeaker_engine::SPECTRUM_BANDS]),
    });
    let st = stats.clone();

    let task = tauri::async_runtime::spawn(async move {
        use std::sync::atomic::Ordering;
        const FFT_N: usize = 1024;
        let mut fft_ring = vec![0.0f32; FFT_N];
        let mut fft_pos = 0usize;
        let mut fft_filled = 0usize;

        while let Some(packet) = rx.recv().await {
            let mut pl = 0.0f32;
            let mut pr = 0.0f32;
            let mut sum_sq = 0.0f32;
            let mut count = 0usize;
            for frame in packet.samples.as_chunks::<2>().0 {
                let l = frame[0];
                let r = frame[1];
                pl = pl.max(l.abs());
                pr = pr.max(r.abs());
                sum_sq += 0.5 * (l * l + r * r);
                count += 1;
                fft_ring[fft_pos] = 0.5 * (l + r);
                fft_pos = (fft_pos + 1) % FFT_N;
                fft_filled = (fft_filled + 1).min(FFT_N);
            }
            let rms = if count > 0 { (sum_sq / count as f32).sqrt() } else { 0.0 };
            if rms > 0.0005 || pl > 0.001 || pr > 0.001 {
                st.has_signal.store(true, Ordering::Relaxed);
            }
            st.peak_left.store(pl.to_bits(), Ordering::Relaxed);
            st.peak_right.store(pr.to_bits(), Ordering::Relaxed);
            st.rms.store(rms.to_bits(), Ordering::Relaxed);

            if fft_filled == FFT_N {
                let bands = syncspeaker_engine::compute_spectrum_32(
                    &fft_ring,
                    fft_pos,
                    proto::DEFAULT_SAMPLE_RATE,
                );
                let mut spec = st.spectrum.lock().unwrap_or_else(|e| e.into_inner());
                for (slot, &now) in spec.iter_mut().zip(bands.iter()) {
                    *slot = now.max(*slot * 0.72);
                }
            }
        }
    });

    *PASSIVE_METER.lock().unwrap_or_else(|e| e.into_inner()) = Some(PassiveMeter {
        stats,
        _stop_capture: stop_capture,
        task,
    });
    tracing::info!("Default passive unmuted FFT meter started (0 ms delay, no BlackHole)");
}

/// Low playout delay for local-only EQ/FFT monitoring (no network jitter budget).
const LOCAL_PLAYOUT_DELAY_NS: u64 = 60_000_000;

/// How long to probe with an unmuted tap before concluding macOS returned silence.
const LOCAL_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
const LOCAL_PROBE_POLL: Duration = Duration::from_millis(50);

/// Open the OS privacy pane for Screen & System Audio Recording so the user can
/// grant permission in one click.
#[tauri::command]
pub fn open_audio_privacy_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
            .spawn()
            .map_err(|e| format!("Could not open System Settings: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("System Audio Recording settings are only available on macOS.".into())
    }
}

/// Start local-only live EQ & FFT Spectrum monitoring using this computer's
/// system audio tap (no hosting, no network server, no room code required).
///
/// Safety: probes with an **unmuted** tap first so Spotify/Apple Music/browser
/// audio is never silenced when macOS blocks System Audio Recording permission.
#[tauri::command]
pub async fn start_local_monitor(output_device: Option<String>) -> Result<(), String> {
    if !matches!(&*lock_session(), Session::Idle) {
        return Err("Already in an active session — EQ & FFT are already live.".into());
    }
    if !audio::native_system_capture_supported() {
        return Err("Built-in system audio capture is not supported on this OS version.".into());
    }
    if audio::builtin_capture_keeps_original_audible() {
        return Err("Local EQ/FFT monitor requires muted system capture (macOS 14.2+ / Linux).".into());
    }
    stop_audition_now();
    stop_local_monitor_now();

    let output_device = output_device
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let handle = audio::PlayerHandle::new();
    // Keep local player silent during the unmuted probe so nothing doubles up,
    // while keeping this process registered with Core Audio so the tap excludes it.
    handle.set_volume(0.0);
    let stop_player = spawn_player(output_device, handle.clone())?;

    // Stage 1: Probe with an UNMUTED tap so music keeps playing normally.
    let (probe_tx, _probe_rx) = tokio::sync::mpsc::unbounded_channel();
    let (probe_stats, stop_probe) = crate::commands::spawn_capture_with_options(
        crate::commands::CaptureSource::ThisComputer,
        probe_tx,
        LOCAL_PLAYOUT_DELAY_NS,
        false,
    )?;

    let mut heard_signal = false;
    let deadline = std::time::Instant::now() + LOCAL_PROBE_TIMEOUT;
    while std::time::Instant::now() < deadline {
        if probe_stats.last_signal_ns().is_some() {
            heard_signal = true;
            break;
        }
        tokio::time::sleep(LOCAL_PROBE_POLL).await;
    }

    let probe_packets = probe_stats.packets();
    let probe_level = probe_stats.level();
    // Always tear down the probe tap before either failing or switching to muted mode.
    drop(stop_probe);

    if !heard_signal {
        drop(stop_player);
        let apps = crate::music_apps::get_music_apps_state().await;
        let playing_app = apps.iter().find(|a| a.playing).map(|a| a.app_name.as_str());
        tracing::warn!(
            "Local EQ/FFT unmuted probe received silence (packets={}, peak={:.5}, playing_app={:?})",
            probe_packets,
            probe_level,
            playing_app
        );
        if let Some(app_name) = playing_app {
            return Err(format!(
                "macOS blocked system audio capture while {} was playing — your music was kept playing. Open System Settings → Privacy & Security → Screen & System Audio Recording, enable Unison (or Terminal / Antigravity in dev mode), then click Enable again.",
                app_name
            ));
        }
        return Err(
            "No system audio signal was detected (your music was kept unmuted). Play audio first — or if music is already playing in a browser, enable Unison (or Terminal / Antigravity in dev mode) in System Settings → Privacy & Security → Screen & System Audio Recording."
                .into(),
        );
    }

    // Brief settle so Core Audio finishes destroying the probe aggregate device
    // before we create the muted tap with low local latency.
    tokio::time::sleep(Duration::from_millis(60)).await;

    // Stage 2: Signal verified! Switch to MutedWhenTapped at low latency (60 ms)
    // so only the EQ'd stream plays with real-time post-EQ FFT telemetry.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let (_stats, stop_capture) = crate::commands::spawn_capture_with_options(
        crate::commands::CaptureSource::ThisComputer,
        tx,
        LOCAL_PLAYOUT_DELAY_NS,
        true,
    )?;
    let pipeline = HostPipeline::start_local(rx, handle.buffer());
    pipeline.set_eq(saved_eq());
    handle.set_volume(1.0);

    *LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()) = Some(LocalMonitor {
        pipeline,
        _stop_capture: stop_capture,
        _stop_player: stop_player,
        started_at: std::time::Instant::now(),
    });
    tracing::info!(
        "Local EQ/FFT monitor started (verified live signal: packets={}, peak={:.4}, latency={} ms)",
        probe_packets,
        probe_level,
        LOCAL_PLAYOUT_DELAY_NS / 1_000_000
    );
    Ok(())
}

/// Stop local-only live EQ & FFT monitoring and restore normal speaker routing.
#[tauri::command]
pub fn stop_local_monitor() {
    stop_local_monitor_now();
    tracing::info!("Local EQ/FFT monitor stopped");
}

/// Whether local-only live EQ & FFT monitoring is currently active.
#[tauri::command]
pub fn is_local_monitor_active() -> bool {
    LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Current master 3-band EQ & soft limiter settings
#[tauri::command]
pub fn get_eq_settings() -> audio::EqSettings {
    if let Session::Host(host) = &*lock_session() {
        return host.pipeline.eq();
    }
    if let Some(mon) = &*LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()) {
        return mon.pipeline.eq();
    }
    saved_eq()
}

/// Update master 3-band EQ & soft limiter settings in real time (works both
/// while hosting AND in local-only EQ/FFT monitor mode, and persists when idle).
#[tauri::command]
pub fn set_eq_settings(settings: audio::EqSettings) -> Result<audio::EqSettings, String> {
    let clamped = settings.clamped();
    *SAVED_EQ.lock().unwrap_or_else(|e| e.into_inner()) = clamped;
    if let Session::Host(host) = &*lock_session() {
        host.pipeline.set_eq(clamped);
    }
    if let Some(mon) = &*LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()) {
        mon.pipeline.set_eq(clamped);
    }
    Ok(clamped)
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
    pub spectrum: [f32; 32],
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
        is_playing: transport.is_none_or(|t| t.playing),
        uptime_secs: host.uptime_secs,
        spectrum: host.audio.spectrum,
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

fn local_monitor_telemetry() -> Option<HostTelemetry> {
    let guard = LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mon = guard.as_ref()?;
    let audio = mon.pipeline.stats();
    Some(HostTelemetry {
        packets_sent: audio.packets_sent,
        buffer_health_pct: 100.0,
        active_sockets: 0,
        position_ms: 0,
        duration_ms: 0,
        level_db_per_channel: [to_db(audio.peak_left), to_db(audio.peak_right)],
        rms_db: to_db(audio.rms),
        peak_db: to_db(audio.peak_left.max(audio.peak_right)),
        sample_position: 0,
        total_samples: 0,
        is_playing: true,
        uptime_secs: mon.started_at.elapsed().as_secs(),
        spectrum: audio.spectrum,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioLevelsEvent {
    pub left_db: f32,
    pub right_db: f32,
    pub rms_db: f32,
    pub spectrum: [f32; 32],
    /// Speaker output delay in ms so visualizers hit when sound leaves the speakers.
    pub delay_ms: u64,
}

fn current_audio_levels() -> Option<AudioLevelsEvent> {
    match &*lock_session() {
        Session::Host(host) => {
            let a = host.pipeline.stats();
            let delay_ms = if host.source_kind == crate::commands::SourceKind::File {
                host.file.as_ref().map_or(proto::PLAYOUT_DELAY_MS, |f| f.playout_delay_ms())
            } else {
                proto::PLAYOUT_DELAY_MS
            };
            return Some(AudioLevelsEvent {
                left_db: to_db(a.peak_left),
                right_db: to_db(a.peak_right),
                rms_db: to_db(a.rms),
                spectrum: a.spectrum,
                delay_ms,
            });
        }
        Session::Client(client) => {
            let a = client.pipeline.stats();
            let snap = client.pipeline.snapshot();
            let delay_ms = snap.buffer_ms.round().clamp(0.0, 600.0) as u64;
            return Some(AudioLevelsEvent {
                left_db: to_db(a.peak_left),
                right_db: to_db(a.peak_right),
                rms_db: to_db(a.rms),
                spectrum: a.spectrum,
                delay_ms,
            });
        }
        _ => {}
    }
    if let Some(mon) = LOCAL_MONITOR.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let a = mon.pipeline.stats();
        return Some(AudioLevelsEvent {
            left_db: to_db(a.peak_left),
            right_db: to_db(a.peak_right),
            rms_db: to_db(a.rms),
            spectrum: a.spectrum,
            delay_ms: LOCAL_PLAYOUT_DELAY_NS / 1_000_000,
        });
    }
    let guard = PASSIVE_METER.lock().unwrap_or_else(|e| e.into_inner());
    let pm = guard.as_ref()?;
    if !pm.stats.has_signal.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let pl = f32::from_bits(pm.stats.peak_left.load(std::sync::atomic::Ordering::Relaxed));
    let pr = f32::from_bits(pm.stats.peak_right.load(std::sync::atomic::Ordering::Relaxed));
    let rms = f32::from_bits(pm.stats.rms.load(std::sync::atomic::Ordering::Relaxed));
    let spectrum = *pm.stats.spectrum.lock().unwrap_or_else(|e| e.into_inner());
    Some(AudioLevelsEvent {
        left_db: to_db(pl),
        right_db: to_db(pr),
        rms_db: to_db(rms),
        spectrum,
        delay_ms: 0,
    })
}

/// High-frequency (~60 fps) audio levels + 32-band FFT spectrum emitter.
/// Kept separate from `status`/`clients`/`queue` (250 ms) so the UI stays light.
fn spawn_audio_levels_emitter(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(16));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            maybe_start_passive_meter();
            if let Some(levels) = current_audio_levels() {
                let _ = app.emit("audio_levels", levels);
            } else {
                tokio::time::sleep(Duration::from_millis(84)).await;
            }
        }
    });
}

/// Send the interface fresh status and telemetry four times a second
pub fn start_events(app: AppHandle) {
    crate::music_apps::set_app_handle(app.clone());
    crate::yt_embed::start_server();
    spawn_audio_levels_emitter(app.clone());
    tauri::async_runtime::spawn(async move {
        let mut last_broadcast_np: Option<proto::NowPlayingInfo> = None;
        let mut last_broadcast_at = std::time::Instant::now();
        let mut last_host_signal_at: Option<std::time::Instant> = None;
        let host_label = crate::commands::device_name();
        loop {
            let (host_np_to_send, ui_np): (Option<(Option<proto::NowPlayingInfo>, bool)>, Option<proto::NowPlayingInfo>) = {
                let mut guard = lock_session();
                match &mut *guard {
                    Session::Host(host) => {
                        crate::queue::tick_auto_advance(host);
                        let rms = host.pipeline.stats().rms;
                        if rms > 0.004 {
                            last_host_signal_at = Some(std::time::Instant::now());
                        }
                        let has_signal = last_host_signal_at
                            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
                        let np = if let Some(file) = &host.file {
                            let t = file.transport();
                            Some(proto::NowPlayingInfo {
                                title: t.file_name,
                                artist: None,
                                source: "file".into(),
                                playing: t.playing,
                                position_ms: t.position_ms,
                                duration_ms: t.duration_ms,
                                artwork_url: None,
                            })
                        } else {
                            crate::music_apps::current_streaming_now_playing_with_signal(
                                has_signal,
                                &host_label,
                            )
                        };
                        let changed = np.as_ref().map(|x| (&x.title, &x.artist, &x.source, x.playing, &x.artwork_url))
                            != last_broadcast_np.as_ref().map(|x| (&x.title, &x.artist, &x.source, x.playing, &x.artwork_url));
                        let due = last_broadcast_at.elapsed() >= Duration::from_secs(2);
                        let send_info = if changed || due {
                            if let Some(ref info) = np {
                                let _ = host.server.broadcast_message(&Message::NowPlaying(info.clone()));
                                Some((np.clone(), true))
                            } else if let Some(mut stopped) = last_broadcast_np.clone() {
                                if stopped.playing {
                                    stopped.playing = false;
                                    let _ = host.server.broadcast_message(&Message::NowPlaying(stopped.clone()));
                                    Some((Some(stopped), true))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        (send_info, np)
                    }
                    Session::Client(c) => {
                        last_host_signal_at = None;
                        (Some((None, false)), c.pipeline.now_playing())
                    }
                    _ => {
                        last_host_signal_at = None;
                        (Some((None, false)), None)
                    }
                }
            };
            if let Some((np, is_host)) = host_np_to_send {
                if is_host {
                    last_broadcast_np = np;
                    last_broadcast_at = std::time::Instant::now();
                } else {
                    last_broadcast_np = None;
                }
            }
            crate::queue::spawn_music_queue_tick();
            let status = get_status();
            let monitor_active = is_local_monitor_active();
            let _ = app.emit("local_monitor", monitor_active);
            if let Some(telemetry) = host_telemetry(&status) {
                let _ = app.emit("host_telemetry", telemetry);
                let _ = app.emit("clients", list_clients());
            } else if let Some(telemetry) = local_monitor_telemetry() {
                let _ = app.emit("host_telemetry", telemetry);
            }
            if let Some(telemetry) = client_telemetry(&status) {
                let _ = app.emit("client_telemetry", telemetry);
            }
            let _ = app.emit("now_playing", ui_np);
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
