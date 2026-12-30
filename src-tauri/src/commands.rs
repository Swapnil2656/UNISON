//! Tauri commands — the bridge between the React UI and the Rust core engine.
//!
//! The app is in exactly one of three modes: idle, hosting a session, or
//! joined to one. A session is a single value; dropping it stops every
//! thread, task and network service that belongs to it.

use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use syncspeaker_audio as audio;
use syncspeaker_discovery::{self as discovery, JoinTarget};
use syncspeaker_engine::{ClientPipeline, ClientSnapshot, FilePlayer, HostAudioStats, HostPipeline, LocalClock, SpeakerMixer, Transport};
use syncspeaker_network::{self as network, ConnectError, Connection, StreamClient, StreamServer};
use syncspeaker_protocol as proto;
use tokio::task::JoinHandle;

/// Built-in HTTPS/WSS (port 443) relay used by default when direct LAN
/// connections are blocked (e.g. college, hostel, or corporate Wi-Fi).
/// Note: Free-tier hosting may sleep after 15 min idle (~30–60 s cold start).
pub(crate) const DEFAULT_WSS_RELAY_URL: &str = "wss://syncspeaker-relay.onrender.com";

/// Legacy TCP relay fallback (bore.pub) kept for reference/custom setups
#[allow(dead_code)]
const RELAY_HOST: &str = "bore.pub";

/// How long a client looks for the host on the local network
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(4);

/// How long mDNS gets to answer before the local network is also scanned
const SCAN_HEAD_START: Duration = Duration::from_millis(1200);

/// Upper limit on scanning the local network for the session
const SCAN_TIMEOUT: Duration = Duration::from_secs(3);

/// How long to wait for an audio device to open
const DEVICE_TIMEOUT: Duration = Duration::from_secs(10);

// ─────────────────────────────────────────────────────────────────────────
// Session state
// ─────────────────────────────────────────────────────────────────────────

pub(crate) enum Session {
    Idle,
    /// A start or join is in progress
    Starting,
    Host(HostSession),
    Client(ClientSession),
}

pub(crate) static SESSION: Mutex<Session> = Mutex::new(Session::Idle);

pub(crate) fn lock_session() -> std::sync::MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

/// Claims the session slot while a start/join is in progress and gives it
/// back if that fails, so a failed attempt never leaves the app stuck.
pub(crate) struct StartGuard {
    committed: bool,
}

impl StartGuard {
    pub(crate) fn claim() -> Result<Self, String> {
        let mut session = lock_session();
        match *session {
            Session::Idle => {
                *session = Session::Starting;
                Ok(Self { committed: false })
            }
            Session::Starting => Err("Already starting, one moment…".into()),
            Session::Host(_) => Err("This computer is already hosting a session.".into()),
            Session::Client(_) => Err("This computer has already joined a session.".into()),
        }
    }

    fn commit(mut self, session: Session) {
        *lock_session() = session;
        self.committed = true;
    }
}

impl Drop for StartGuard {
    fn drop(&mut self) {
        if !self.committed {
            *lock_session() = Session::Idle;
        }
    }
}

/// State of the optional internet relay
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum RelayState {
    /// Not requested: the session is only reachable on the local network
    Off,
    Connecting,
    /// The session code also works from other networks
    Active,
    Failed { reason: String },
}

/// What the host is sharing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SourceKind {
    /// Everything this computer plays, captured by the system
    System,
    /// A loopback device such as BlackHole
    Device,
    /// A WAV file
    File,
}

pub(crate) struct HostSession {
    pub(crate) host_id: uuid::Uuid,
    pub(crate) code: String,
    pub(crate) server: Arc<StreamServer>,
    pub(crate) source_kind: SourceKind,
    /// Plays the audio file being shared, if that is the source
    pub(crate) file: Option<FilePlayer>,
    /// Shared packet sink so switching queued tracks keeps the session alive
    pub(crate) packet_tx: tokio::sync::mpsc::UnboundedSender<proto::AudioPacket>,
    /// Collaborative queue owned by the host
    pub(crate) queue: syncspeaker_engine::SessionQueue,
    /// Temporary upload folder cleaned up when hosting stops
    upload_dir: std::path::PathBuf,
    /// Handles queue edits and uploads from connected clients
    queue_task: Option<JoinHandle<()>>,
    /// Per-speaker settings, kept in step with the speakers
    pub(crate) mixer: Arc<SpeakerMixer>,
    /// The host's own speakers
    pub(crate) monitor: audio::PlayerHandle,
    /// Keeps the session visible on the local network; `None` if that failed
    advertiser: Option<discovery::ServiceAdvertiser>,
    discovery_error: Option<String>,
    pub(crate) input_device: String,
    pub(crate) output_device: String,
    /// Whether the capture device can also be the system's sound output
    /// (true for loopback devices such as BlackHole)
    pub(crate) can_route_system_sound: bool,
    /// Capturing with the operating system's own capture (no loopback device)
    pub(crate) builtin_capture: bool,
    /// This computer's speakers play the original live, ahead of the others
    /// (Windows' built-in capture); Unison does not play here
    pub(crate) original_stays_audible: bool,
    /// The system sound output to put back when hosting stops, if this
    /// session changed it
    restore_output: Option<String>,
    /// Live capture measurements; `None` when sharing a file
    pub(crate) capture: Option<Arc<audio::CaptureStats>>,
    pub(crate) started_ns: u64,
    relay: Arc<Mutex<RelayState>>,
    relay_task: Option<JoinHandle<()>>,
    pub(crate) pipeline: HostPipeline,
    /// Master gain in dB, as last set
    pub(crate) gain_db: f32,
    // Dropping these ends the audio threads.
    pub(crate) _stop_capture: Option<std_mpsc::Sender<()>>,
    pub(crate) stop_player: std_mpsc::Sender<()>,
}

impl HostSession {
    /// Send everything this computer plays into the capture device, by
    /// making it the system's sound output. Remembers what to put back.
    pub(crate) fn route_system_sound(&mut self) -> Result<(), String> {
        if !self.can_route_system_sound {
            return Err(if self.builtin_capture {
                "This computer's sound is already being shared; nothing needs to be switched.".to_string()
            } else {
                format!(
                    "'{}' cannot be used as a sound output. To share everything this computer plays, \
                     pick a loopback device such as BlackHole as the sound to share.",
                    self.input_device
                )
            });
        }
        let current = audio::default_output_device_name();
        if current.as_deref() == Some(self.input_device.as_str()) {
            return Ok(()); // already routed
        }
        audio::set_system_output_device(&self.input_device).map_err(|e| format!("{e:#}"))?;
        // Keep the first one remembered: that is the user's own choice.
        if self.restore_output.is_none() {
            self.restore_output = current;
        }
        tracing::info!("System sound output switched to {}", self.input_device);
        Ok(())
    }

    /// Undo `route_system_sound`. Does nothing if this session did not
    /// switch the output, or if it has been changed again since.
    pub(crate) fn restore_system_sound(&mut self) {
        let Some(original) = self.restore_output.take() else {
            return;
        };
        if audio::default_output_device_name().as_deref() != Some(self.input_device.as_str()) {
            return; // changed by the user in the meantime: leave their choice alone
        }
        match audio::set_system_output_device(&original) {
            Ok(()) => tracing::info!("System sound output switched back to {}", original),
            Err(e) => tracing::warn!("Could not switch the sound output back to {}: {e:#}", original),
        }
    }
}

impl Drop for HostSession {
    fn drop(&mut self) {
        self.restore_system_sound();
        if let Some(task) = self.queue_task.take() {
            task.abort();
        }
        self.queue.clear();
        let _ = std::fs::remove_dir_all(&self.upload_dir);
        self.server.stop();
        if let Some(task) = self.relay_task.take() {
            task.abort();
        }
        tracing::info!("Host session {} stopped", self.code);
    }
}

pub(crate) struct ClientSession {
    pub(crate) code: String,
    pub(crate) host_name: String,
    /// How the host was reached, for display
    pub(crate) route: String,
    pub(crate) output_device: String,
    pub(crate) encrypted: bool,
    pub(crate) pipeline: ClientPipeline,
    /// This computer's own volume and mute, on top of the host's settings
    pub(crate) local_volume: f32,
    pub(crate) local_muted: bool,
    pub(crate) stop_player: std_mpsc::Sender<()>,
    /// Auto-reconnect monitor aborted automatically when the user leaves
    reconnect_task: Option<JoinHandle<()>>,
    /// Keeps a ws:// / wss:// loopback relay bridge alive for this session
    _ws_bridge: Option<syncspeaker_relay::ClientBridge>,
}

impl Drop for ClientSession {
    fn drop(&mut self) {
        if let Some(task) = self.reconnect_task.take() {
            task.abort();
        }
    }
}

impl ClientSession {
    pub(crate) fn apply_local_volume(&self) {
        let volume = if self.local_muted { 0.0 } else { self.local_volume };
        self.pipeline.player().set_volume(volume);
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Audio threads (cpal streams must stay on the thread that created them)
// ─────────────────────────────────────────────────────────────────────────

/// Play `handle` on `output_device` (None = system default). Dropping the
/// returned sender stops playback; the handle, and its audio, live on, so a
/// new player on another device can carry on from it.
pub(crate) fn spawn_player(
    output_device: Option<String>,
    handle: audio::PlayerHandle,
) -> Result<std_mpsc::Sender<()>, String> {
    let (ready_tx, ready_rx) = std_mpsc::channel();
    let (stop_tx, stop_rx) = std_mpsc::channel::<()>();

    std::thread::spawn(move || {
        let mut player = audio::AudioPlayer::with_handle(audio::AudioConfig::default(), output_device, handle);
        match player.start() {
            Ok(()) => {
                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv(); // returns when the session is dropped
                player.stop();
            }
            Err(e) => {
                let _ = ready_tx.send(Err(format!("{e:#}")));
            }
        }
    });

    ready_rx
        .recv_timeout(DEVICE_TIMEOUT)
        .map_err(|_| "The audio output device did not respond.".to_string())?
        .map_err(|e| format!("Could not start audio output: {e}"))?;
    Ok(stop_tx)
}

/// Where the host's sound comes from. Never a microphone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CaptureSource {
    /// Everything this computer plays, captured by the operating system
    /// itself (macOS 14.2 and later)
    ThisComputer,
    /// A loopback device such as BlackHole or VB-CABLE
    Device(String),
}

impl CaptureSource {
    fn label(&self) -> String {
        match self {
            Self::ThisComputer => audio::builtin_capture_label().into(),
            Self::Device(name) => name.clone(),
        }
    }
}

/// What to say when this computer has no way to capture its own sound
fn no_source_help() -> String {
    let setup = if cfg!(target_os = "windows") {
        "install the free VB-CABLE driver, choose “CABLE Input” as the sound output in Windows settings, \
         and pick “CABLE Output” as the sound to share"
    } else if cfg!(target_os = "linux") {
        "run PulseAudio or PipeWire with its pactl tool (packages pulseaudio-utils or pipewire-pulse); \
         Unison then sets everything up by itself"
    } else {
        "update to macOS 14.2 or later, or install the free BlackHole driver and pick it as the sound to share"
    };
    format!(
        "This computer has no way to share its own sound yet, and Unison never uses the microphone \
         instead. To share everything it plays, {setup}."
    )
}

/// Pick the capture source. `requested` is what the user chose (None means
/// "whatever is best"); `builtin` says whether the system can capture its
/// own sound; `devices` are the loopback devices present.
fn choose_capture_source(
    requested: Option<&str>,
    builtin: bool,
    devices: &[String],
) -> Result<CaptureSource, String> {
    match requested.map(str::trim).filter(|r| !r.is_empty()) {
        Some(name) if name == audio::SYSTEM_SOUND_DEVICE_NAME => {
            if builtin {
                Ok(CaptureSource::ThisComputer)
            } else {
                Err(no_source_help())
            }
        }
        Some(name) if audio::is_system_sound_source(name) => Ok(CaptureSource::Device(name.to_string())),
        Some(name) => Err(format!(
            "'{name}' is a microphone or other input, not this computer's sound. Unison only shares \
             what this computer plays."
        )),
        // An installed loopback device is the long-proven route; the built-in
        // capture needs no setup at all.
        None => match devices.first() {
            Some(device) => Ok(CaptureSource::Device(device.clone())),
            None if builtin => Ok(CaptureSource::ThisComputer),
            None => Err(no_source_help()),
        },
    }
}

/// Start capturing from `source` with default multi-device playout delay and muted system tap.
pub(crate) fn spawn_capture(
    source: CaptureSource,
    packet_tx: tokio::sync::mpsc::UnboundedSender<proto::AudioPacket>,
) -> Result<(Arc<audio::CaptureStats>, std_mpsc::Sender<()>), String> {
    spawn_capture_with_options(source, packet_tx, proto::PLAYOUT_DELAY_MS * 1_000_000, true)
}

/// Start capturing from `source` with explicit playout delay and tap mute behavior.
pub(crate) fn spawn_capture_with_options(
    source: CaptureSource,
    packet_tx: tokio::sync::mpsc::UnboundedSender<proto::AudioPacket>,
    delay_ns: u64,
    mute_original: bool,
) -> Result<(Arc<audio::CaptureStats>, std_mpsc::Sender<()>), String> {
    let (ready_tx, ready_rx) = std_mpsc::channel();
    let (stop_tx, stop_rx) = std_mpsc::channel::<()>();

    std::thread::spawn(move || {
        // The system capture lives on this thread, next to the stream
        // reading it, and goes away after it (normal sound comes back then).
        let started = match &source {
            CaptureSource::ThisComputer => {
                let tap_res = if mute_original {
                    audio::SystemAudioTap::start()
                } else {
                    audio::SystemAudioTap::start_unmuted()
                };
                tap_res.and_then(|tap| {
                    let capture = tap.open_capture(delay_ns, packet_tx)?;
                    Ok((capture, Some(tap)))
                })
            }
            CaptureSource::Device(name) => {
                let mut capture = audio::AudioCapture::new(name.clone(), delay_ns, packet_tx);
                capture.start().map(|()| (capture, None))
            }
        };
        match started {
            Ok((mut capture, tap)) => {
                let _ = ready_tx.send(Ok(capture.stats()));
                let _ = stop_rx.recv(); // returns when the session is dropped
                capture.stop();
                drop(tap);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(format!("{e:#}")));
            }
        }
    });

    let stats = ready_rx
        .recv_timeout(DEVICE_TIMEOUT)
        .map_err(|_| "The audio input device did not respond.".to_string())?
        .map_err(|e| format!("Could not start audio capture: {e}"))?;
    Ok((stats, stop_tx))
}

pub(crate) fn device_name() -> String {
    let name = gethostname::gethostname().to_string_lossy().to_string();
    name.trim_end_matches(".local").to_string()
}

/// This computer's IPv4 addresses on the local network, the address of the
/// network it is actually using first. Read fresh each time: the address
/// changes whenever the computer joins another network.
pub(crate) fn lan_addresses() -> Vec<String> {
    let primary = primary_address();
    let mut addresses: Vec<String> = local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, ip)| match ip {
            std::net::IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => {
                Some(v4.to_string())
            }
            _ => None,
        })
        .collect();
    addresses.sort();
    addresses.dedup();
    if let Some(primary) = primary {
        if let Some(i) = addresses.iter().position(|a| *a == primary) {
            let primary = addresses.remove(i);
            addresses.insert(0, primary);
        }
    }
    addresses
}

/// The address this computer would use to reach other networks: the one on
/// its active network connection, as opposed to VPN or virtual adapters.
///
/// Asks the operating system to pick a route to a reserved address (no
/// packet is sent: connecting a UDP socket only selects the route).
fn primary_address() -> Option<String> {
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) if !v4.is_unspecified() && !v4.is_loopback() => Some(v4.to_string()),
        _ => None,
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Commands
// ─────────────────────────────────────────────────────────────────────────

/// Application info returned to the frontend
#[derive(Debug, Serialize)]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub protocol_version: u8,
    pub device_name: String,
    pub opus_available: bool,
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        protocol_version: proto::PROTOCOL_VERSION,
        device_name: device_name(),
        opus_available: audio::opus_available(),
    }
}

/// List available audio devices (input and output)
#[tauri::command]
pub fn list_audio_devices() -> serde_json::Value {
    let builtin = audio::native_system_capture_supported();
    let devices = audio::list_system_sound_sources();

    // Only sources of this computer's own sound: microphones are not offered.
    let mut sources = Vec::new();
    if builtin {
        sources.push(serde_json::json!({
            "id": audio::SYSTEM_SOUND_DEVICE_NAME,
            "label": CaptureSource::ThisComputer.label(),
            "builtin": true,
        }));
    }
    for device in &devices {
        sources.push(serde_json::json!({ "id": device, "label": device, "builtin": false }));
    }

    let recommended = match choose_capture_source(None, builtin, &devices) {
        Ok(CaptureSource::ThisComputer) => Some(audio::SYSTEM_SOUND_DEVICE_NAME.to_string()),
        Ok(CaptureSource::Device(name)) => Some(name),
        Err(_) => None,
    };

    serde_json::json!({
        "sources": sources,
        "recommended_source": recommended,
        "output": audio::list_output_devices(),
        "default_output": audio::default_output_device_name(),
    })
}

/// Host a session: capture audio on this computer and stream it to every
/// computer that joins with the session code.
///
/// `code`: a code chosen by the user, or `None` to generate one.
/// `internet`: also make the session reachable from other networks through
/// the public relay.
#[tauri::command]
pub async fn start_host(
    code: Option<String>,
    input_device: Option<String>,
    file_path: Option<String>,
    output_device: Option<String>,
    internet: bool,
    encrypted: Option<bool>,
    use_opus: Option<bool>,
    opus_bitrate_kbps: Option<u32>,
    relay_url: Option<String>,
) -> Result<String, String> {
    let guard = StartGuard::claim()?;
    crate::controls::stop_audition_now();
    crate::controls::stop_local_monitor_now();

    let custom_code = match code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(typed) => Some(
            discovery::normalize_code(typed)
                .ok_or_else(|| "A session code must be 4 to 8 digits.".to_string())?,
        ),
        None => None,
    };

    // A WAV file, or this computer's own sound (never the microphone)
    let file_path = file_path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    let source = match &file_path {
        Some(path) => {
            audio::audio_file_info(std::path::Path::new(path)).map_err(|e| format!("{e:#}"))?;
            None
        }
        None => Some(choose_capture_source(
            input_device.as_deref(),
            audio::native_system_capture_supported(),
            &audio::list_system_sound_sources(),
        )?),
    };

    // Playing the capture device's own audio back into it would loop forever.
    let output_name = output_device.clone().or_else(audio::default_output_device_name);
    if let Some(CaptureSource::Device(device)) = &source {
        if output_name.as_deref() == Some(device.as_str()) {
            return Err(format!(
                "'{device}' is selected as both the sound to share and the output. \
                 That would feed the sound back into itself — choose your speakers as the output."
            ));
        }
    }

    let custom_relay_url = relay_url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(syncspeaker_relay::normalize_relay_url)
        .transpose()
        .map_err(|e| format!("{e:#}"))?;

    // Prefer the built-in HTTPS/443 WSS relay whenever remote networks are
    // enabled without a custom URL (works through strict college/hostel Wi-Fi).
    let active_wss_relay = custom_relay_url.or_else(|| {
        if internet && !cfg!(test) {
            Some(DEFAULT_WSS_RELAY_URL.to_string())
        } else {
            None
        }
    });

    // Legacy bore.pub fallback only runs in unit tests (`internet_option` test)
    // or if no WSS relay is active.
    let relay = Arc::new(Mutex::new(RelayState::Off));
    let (code, relay_client) = if internet && active_wss_relay.is_none() {
        open_relay(custom_code, &relay).await
    } else {
        (custom_code.unwrap_or_else(discovery::generate_code), None)
    };

    // When routing through the relay, auto-enable encryption and Opus (default
    // 128 kbps ≈ 58 MB/hr/listener) so audio stays private and within free-tier egress.
    let using_relay = active_wss_relay.is_some();
    let effective_encrypted = encrypted.unwrap_or(false) || using_relay;
    let opus_kbps = if (use_opus.unwrap_or(false) || using_relay) && audio::opus_available() {
        let default_kbps = if using_relay { 128 } else { 192 };
        opus_bitrate_kbps.unwrap_or(default_kbps).clamp(64, 320)
    } else {
        0
    };
    let codec = if opus_kbps > 0 { proto::Codec::Opus } else { proto::Codec::PcmF32 };
    let server = Arc::new(
        StreamServer::new(None, code.clone())
            .with_host_name(device_name())
            .with_encryption(effective_encrypted)
            .with_codec(codec),
    );
    let server_port = server.start().await.map_err(|e| format!("{e:#}"))?.port();

    // Open the output by name rather than as "the default": the default is
    // about to be pointed at the capture device.
    // Where the system's own speakers keep playing the original (Windows'
    // built-in capture), playing it here as well would be heard twice.
    let original_stays_audible =
        source == Some(CaptureSource::ThisComputer) && audio::builtin_capture_keeps_original_audible();
    let monitor = audio::PlayerHandle::new();
    let stop_player = if original_stays_audible {
        std_mpsc::channel().0
    } else {
        spawn_player(output_name.clone(), monitor.clone())?
    };
    let (packet_tx, packet_rx) = tokio::sync::mpsc::unbounded_channel();
    let host_id = uuid::Uuid::new_v4();
    let mut queue = crate::queue::take_staged_queue();
    let (file, capture, stop_capture) = match (&source, &file_path) {
        (Some(source), _) => {
            let (stats, stop) = spawn_capture(source.clone(), packet_tx.clone())?;
            (None, Some(stats), Some(stop))
        }
        (None, Some(path)) => {
            let delay_ns = proto::PLAYOUT_DELAY_MS * 1_000_000;
            let info = audio::audio_file_info(std::path::Path::new(path)).map_err(|e| format!("{e:#}"))?;
            let title = std::path::Path::new(&info.name)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| info.name.clone());
            queue.add(
                std::path::PathBuf::from(path),
                title,
                info.name,
                info.duration_ms,
                device_name(),
                host_id,
                "host",
                false,
            );
            let player = FilePlayer::start(std::path::Path::new(path), packet_tx.clone(), delay_ns, true)
                .map_err(|e| format!("{e:#}"))?;
            (Some(player), None, None)
        }
        (None, None) => unreachable!("either a file or a capture source"),
    };
    let upload_dir = std::env::temp_dir().join("syncspeaker-queue").join(host_id.to_string());
    let queue_task = Some(crate::queue::spawn_queue_pump(
        server.subscribe_client_messages(),
        upload_dir.clone(),
    ));
    let pipeline = HostPipeline::start(
        server.clone(),
        packet_rx,
        (!original_stays_audible).then(|| monitor.buffer()),
    );
    pipeline.set_opus_bitrate_kbps(opus_kbps);
    pipeline.set_eq(crate::controls::saved_eq());
    let mixer = SpeakerMixer::start(server.clone());

    // Make the session findable by its code on the local network.
    let advertised = {
        let code = code.clone();
        tokio::task::spawn_blocking(move || {
            discovery::ServiceAdvertiser::start(
                &code,
                &device_name(),
                network::DEFAULT_PORT,
                proto::PROTOCOL_VERSION,
            )
        })
        .await
        .map_err(|e| e.to_string())?
    };
    let (advertiser, discovery_error) = match advertised {
        Ok(advertiser) => (Some(advertiser), None),
        Err(e) => {
            tracing::warn!("Could not advertise the session: {e:#}");
            (None, Some(format!("{e:#}")))
        }
    };

    let relay_task = if let Some(url) = active_wss_relay {
        let relay = relay.clone();
        let code = code.clone();
        *relay.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Connecting;
        Some(tokio::spawn(async move {
            let relay_active = relay.clone();
            let res = syncspeaker_relay::run_host_bridge_with_retry(&url, &code, server_port, move || {
                *relay_active.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Active;
            })
            .await;
            let reason = match res {
                Ok(()) => "The WSS relay closed the connection.".to_string(),
                Err(e) => format!(
                    "{e:#} (if using the free Render relay, it may still be waking from sleep — wait ~30–60 s and retry)"
                ),
            };
            *relay.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Failed { reason };
        }))
    } else {
        relay_client.map(|client| {
            let relay = relay.clone();
            tokio::spawn(async move {
                let reason = match client.listen().await {
                    Ok(()) => "The relay closed the connection.".to_string(),
                    Err(e) => format!("{e:#}"),
                };
                *relay.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Failed { reason };
            })
        })
    };

    tracing::info!("Hosting session {}", code);
    guard.commit(Session::Host(HostSession {
        host_id,
        code: code.clone(),
        server,
        advertiser,
        discovery_error,
        // Pointing the sound output at the capture device is only needed
        // (and only possible) for a loopback device.
        source_kind: match &source {
            Some(CaptureSource::ThisComputer) => SourceKind::System,
            Some(CaptureSource::Device(_)) => SourceKind::Device,
            None => SourceKind::File,
        },
        input_device: match (&source, &file) {
            (Some(source), _) => source.label(),
            (None, Some(file)) => file.transport().file_name,
            (None, None) => String::new(),
        },
        file,
        packet_tx,
        queue,
        upload_dir,
        queue_task,
        mixer,
        monitor,
        can_route_system_sound: audio::can_set_system_output_device()
            && matches!(&source, Some(CaptureSource::Device(d)) if audio::list_output_devices().contains(d)),
        builtin_capture: source == Some(CaptureSource::ThisComputer),
        restore_output: None,
        output_device: if original_stays_audible {
            "This PC's own speakers (live)".into()
        } else {
            output_name.unwrap_or_else(|| "System default".into())
        },
        original_stays_audible,
        capture,
        started_ns: proto::now_ns(),
        relay,
        relay_task,
        pipeline,
        gain_db: 0.0,
        _stop_capture: stop_capture,
        stop_player,
    }));

    Ok(code)
}

/// Open the public relay, choosing the session code so that it is also the
/// relay's public port. Returns the code to use and the live relay
/// connection, if one could be made. Failure is recorded in `state`; the
/// session then simply stays local.
async fn open_relay(
    custom_code: Option<String>,
    state: &Arc<Mutex<RelayState>>,
) -> (String, Option<bore_cli::client::Client>) {
    *state.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Connecting;
    let generated = custom_code.is_none();
    let mut failure = String::new();

    // A generated code can simply be re-rolled if its port is taken on the relay.
    for _ in 0..if generated { 5 } else { 1 } {
        let code = custom_code.clone().unwrap_or_else(discovery::generate_code);
        let Some(port) = discovery::code_as_port(&code) else {
            *state.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Failed {
                reason: "To be reachable over the internet the code must be a number from 1024 to 65535.".into(),
            };
            return (code, None);
        };

        let attempt = tokio::time::timeout(
            Duration::from_secs(8),
            bore_cli::client::Client::new("127.0.0.1", network::DEFAULT_PORT, RELAY_HOST, port, None),
        )
        .await;
        match attempt {
            Ok(Ok(client)) => {
                *state.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Active;
                return (code, Some(client));
            }
            Ok(Err(e)) => {
                failure = format!("{e:#}");
                tracing::warn!("Relay refused port {port}: {failure}");
                if !failure.contains("in use") {
                    break; // not a port clash: retrying will not help
                }
            }
            Err(_) => {
                failure = format!("{RELAY_HOST} did not respond.");
                break;
            }
        }
    }

    *state.lock().unwrap_or_else(|e| e.into_inner()) = RelayState::Failed { reason: failure };
    (custom_code.unwrap_or_else(discovery::generate_code), None)
}

/// Join a session with its code and play its audio on this computer.
///
/// `input` is what the user typed: the session code, or `CODE@ADDRESS` to
/// skip discovery.
#[tauri::command]
pub async fn join_session(
    input: String,
    output_device: Option<String>,
    relay_url: Option<String>,
) -> Result<String, String> {
    let target = discovery::parse_join_input(&input)?;
    crate::controls::stop_local_monitor_now();
    let custom_relay = relay_url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(syncspeaker_relay::normalize_relay_url)
        .transpose()
        .map_err(|e| format!("{e:#}"))?
        .or_else(|| {
            if !cfg!(test) {
                Some(DEFAULT_WSS_RELAY_URL.to_string())
            } else {
                None
            }
        });
    let guard = StartGuard::claim()?;
    crate::controls::stop_audition_now();
    crate::controls::stop_local_monitor_now();

    let client = Arc::new(StreamClient::new(device_name()));
    let (joined, ws_bridge) = match reach_host(&client, &target).await {
        Ok(joined) => (joined, None),
        Err(lan_err) => {
            if let Some(url) = &custom_relay {
                match syncspeaker_relay::open_client_bridge_with_retry(url, target.code()).await {
                    Ok(bridge) => match client.connect("127.0.0.1", bridge.local_port, target.code()).await {
                        Ok(connection) => (
                            Joined {
                                host_name: host_name_of(&connection, "Remote host"),
                                connection,
                                route: if url == DEFAULT_WSS_RELAY_URL {
                                    "built-in WSS relay".into()
                                } else {
                                    format!("WSS relay ({url})")
                                },
                            },
                            Some(bridge),
                        ),
                        Err(e) => return Err(format!("{lan_err} (WSS relay failed: {})", explain(&e, target.code()))),
                    },
                    Err(e) => return Err(format!(
                        "{lan_err} (WSS relay unreachable: {e:#}. Note: free-tier relays sleep after 15 min idle and take ~30–60 s to wake up — try again in a moment.)"
                    )),
                }
            } else {
                return Err(lan_err);
            }
        }
    };

    let output_name = output_device.clone().or_else(audio::default_output_device_name);
    let player = audio::PlayerHandle::new();
    let stop_player = spawn_player(output_device, player.clone())?;
    let encrypted = joined.connection.encrypted;
    let pipeline = ClientPipeline::start(joined.connection, player, LocalClock::system());

    tracing::info!("Joined session {} via {} (encrypted={})", target.code(), joined.route, encrypted);
    let summary = format!("Joined {} ({})", joined.host_name, joined.route);
    let reconnect_task = Some(spawn_auto_reconnect(target.clone(), client.clone(), custom_relay));
    guard.commit(Session::Client(ClientSession {
        code: target.code().to_string(),
        host_name: joined.host_name,
        route: joined.route,
        output_device: output_name.unwrap_or_else(|| "System default".into()),
        encrypted,
        pipeline,
        local_volume: 1.0,
        local_muted: false,
        stop_player,
        reconnect_task,
        _ws_bridge: ws_bridge,
    }));

    Ok(summary)
}

/// Watch the active client connection and reconnect with exponential backoff
/// if the host restarts or Wi-Fi drops unexpectedly. Stops immediately if the
/// user leaves the session or if the host explicitly removed this speaker.
fn spawn_auto_reconnect(
    target: discovery::JoinTarget,
    stream_client: Arc<StreamClient>,
    relay_url: Option<String>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut attempt = 0u32;
        const MAX_ATTEMPTS: u32 = 12;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let state = {
                let guard = lock_session();
                match &*guard {
                    Session::Client(c) if c.code == target.code() => {
                        let snap = c.pipeline.snapshot();
                        if snap.connected {
                            attempt = 0;
                            continue;
                        }
                        if snap.ended_reason.is_some() {
                            return; // Removed by host: do not reconnect.
                        }
                        Some((c.local_volume, c.local_muted, c.pipeline.snapshot().trim_ms, c.pipeline.player().clone()))
                    }
                    _ => return, // User stopped or switched sessions.
                }
            };
            let Some((local_volume, local_muted, trim_ms, player)) = state else {
                return;
            };
            if attempt >= MAX_ATTEMPTS {
                tracing::warn!("Giving up auto-reconnect to session {} after {MAX_ATTEMPTS} attempts", target.code());
                return;
            }
            let backoff_s = (1u64 << attempt.min(4)).min(15);
            attempt += 1;
            tracing::info!("Reconnecting to session {} (attempt {attempt}/{MAX_ATTEMPTS}) in {backoff_s}s...", target.code());
            tokio::time::sleep(Duration::from_secs(backoff_s)).await;

            // Abort if session changed while waiting.
            {
                let guard = lock_session();
                match &*guard {
                    Session::Client(c) if c.code == target.code() && !c.pipeline.is_connected() => {}
                    _ => return,
                }
            }

            let reconnected = match reach_host(&stream_client, &target).await {
                Ok(joined) => Some((joined, None)),
                Err(_) => match &relay_url {
                    Some(url) => match syncspeaker_relay::open_client_bridge(url, target.code()).await {
                        Ok(bridge) => stream_client
                            .connect("127.0.0.1", bridge.local_port, target.code())
                            .await
                            .ok()
                            .map(|connection| {
                                (
                                    Joined {
                                        host_name: host_name_of(&connection, "Remote host"),
                                        connection,
                                        route: format!("WSS relay ({url})"),
                                    },
                                    Some(bridge),
                                )
                            }),
                        Err(_) => None,
                    },
                    None => None,
                },
            };
            if let Some((joined, ws_bridge)) = reconnected {
                let mut guard = lock_session();
                if let Session::Client(c) = &mut *guard {
                    if c.code == target.code() && !c.pipeline.is_connected() {
                        let encrypted = joined.connection.encrypted;
                        let new_pipeline = ClientPipeline::start(joined.connection, player, LocalClock::system());
                        new_pipeline.set_trim_ms(trim_ms);
                        c.pipeline = new_pipeline;
                        c.host_name = joined.host_name;
                        c.route = format!("reconnected via {}", joined.route);
                        c.encrypted = encrypted;
                        c._ws_bridge = ws_bridge;
                        c.local_volume = local_volume;
                        c.local_muted = local_muted;
                        c.apply_local_volume();
                        attempt = 0;
                        tracing::info!("Auto-reconnected to session {}", target.code());
                    }
                }
            }
        }
    })
}

struct Joined {
    connection: Connection,
    host_name: String,
    route: String,
}

/// Find the host for a join target and connect to it.
/// How a session is looked for. The app uses `Lookup::real()`; tests use
/// stand-ins so they do not depend on the network they run on.
#[derive(Clone)]
struct Lookup {
    /// Ask the local network who has this code (mDNS)
    discover: Arc<dyn Fn(&str) -> anyhow::Result<Option<discovery::DiscoveredHost>> + Send + Sync>,
    /// Addresses to try the code at when that gets no answer
    scan_targets: Arc<dyn Fn() -> Vec<std::net::SocketAddr> + Send + Sync>,
    /// Internet relay to try last, if any
    relay_host: Option<String>,
}

impl Lookup {
    fn real() -> Self {
        Self {
            discover: Arc::new(|code: &str| discovery::find_host(code, DISCOVERY_TIMEOUT)),
            scan_targets: Arc::new(|| {
                discovery::lan_scan_targets()
                    .into_iter()
                    .map(|ip| std::net::SocketAddr::from((ip, network::DEFAULT_PORT)))
                    .collect()
            }),
            relay_host: Some(RELAY_HOST.to_string()),
        }
    }
}

async fn reach_host(client: &Arc<StreamClient>, target: &JoinTarget) -> Result<Joined, String> {
    reach_host_with(client, target, &Lookup::real()).await
}

async fn reach_host_with(
    client: &Arc<StreamClient>,
    target: &JoinTarget,
    lookup: &Lookup,
) -> Result<Joined, String> {
    let code = target.code().to_string();
    let mut notes = SearchNotes::default();

    if let JoinTarget::Direct { host, port, .. } = target {
        let port = port.unwrap_or(network::DEFAULT_PORT);
        match client.connect(host, port, &code).await {
            Ok(connection) => {
                return Ok(Joined {
                    host_name: host_name_of(&connection, host),
                    connection,
                    route: format!("direct to {host}"),
                })
            }
            // An address that does not answer is often just out of date: the
            // host's address changes whenever it joins another network. The
            // code still identifies the session, so look for it instead.
            Err(e) if e.should_try_next_address() => {
                tracing::info!("{e}; looking for session {code} by its code instead");
                notes.typed_address = Some(e.to_string());
            }
            Err(e) => return Err(explain(&e, &code)),
        }
    }

    search_by_code(client, &code, notes, lookup).await
}

/// What the search learned on the way, so a failure can say why.
#[derive(Default)]
struct SearchNotes {
    /// The address the user typed did not answer (the error, as text)
    typed_address: Option<String>,
    /// A host announced this code but could not be connected to
    unreachable_host: Option<String>,
    /// The local network search itself failed
    discovery_failed: Option<String>,
    /// Number of private LAN addresses probed when mDNS got no answer
    scanned_targets: usize,
    /// Why the internet relay fallback failed (e.g. campus firewall blocking high ports)
    relay_error: Option<String>,
}

/// Find the host for `code` and join it: same network first, then the relay.
async fn search_by_code(
    client: &Arc<StreamClient>,
    code: &str,
    mut notes: SearchNotes,
    lookup: &Lookup,
) -> Result<Joined, String> {
    // 1. Ask who has this code (mDNS). Where that works the answer comes
    //    within a fraction of a second.
    let mut search = {
        let code = code.to_string();
        let discover = lookup.discover.clone();
        tokio::task::spawn_blocking(move || discover(&code))
    };
    let mut discovered = false;
    let mut searching = true;
    if let Ok(finished) = tokio::time::timeout(SCAN_HEAD_START, &mut search).await {
        searching = false;
        if let Some(host) = discovery_result(finished, &mut notes)? {
            discovered = true;
            if let Some(joined) = join_discovered(client, &host, code, &mut notes).await? {
                return Ok(joined);
            }
        }
    }

    // 2. No answer yet. Many networks and firewalls drop mDNS, so go and
    //    look: try this code at the nearest addresses on the local network.
    //    Not needed when the host has already answered: we know where it is.
    if !discovered {
        let targets = (lookup.scan_targets)();
        notes.scanned_targets = targets.len();
        if let Some(joined) = scan_local_network(client, code, targets).await {
            return Ok(joined);
        }
    }

    // 3. Give a slow mDNS answer the rest of its time.
    if searching {
        if let Some(host) = discovery_result(search.await, &mut notes)? {
            if let Some(joined) = join_discovered(client, &host, code, &mut notes).await? {
                return Ok(joined);
            }
        }
    }

    // 4. Different networks, or a network that keeps devices apart: the
    //    host may have opened the session on the relay.
    if let (Some(relay), Some(port)) = (&lookup.relay_host, discovery::code_as_port(code)) {
        match client.connect(relay, port, code).await {
            Ok(connection) => {
                return Ok(Joined {
                    host_name: host_name_of(&connection, "Remote host"),
                    connection,
                    route: "internet relay".into(),
                })
            }
            Err(e) if e.should_try_next_address() => {
                notes.relay_error = Some(e.to_string());
            }
            Err(e) => return Err(explain(&e, code)),
        }
    }

    Err(not_found_message(code, &notes))
}

/// Unpack a finished mDNS search, noting a failure of the search itself.
fn discovery_result(
    finished: Result<anyhow::Result<Option<discovery::DiscoveredHost>>, tokio::task::JoinError>,
    notes: &mut SearchNotes,
) -> Result<Option<discovery::DiscoveredHost>, String> {
    match finished.map_err(|e| e.to_string())? {
        Ok(found) => Ok(found),
        Err(e) => {
            tracing::warn!("Local network search failed: {e:#}");
            notes.discovery_failed = Some(format!("{e:#}"));
            Ok(None)
        }
    }
}

/// What to do when the computers cannot reach each other directly
const RELAY_ADVICE: &str = "If the two computers are on different networks, or this network does not let \
    devices connect to each other (common on office, campus and hostel Wi-Fi), use the internet relay: on the \
    host, stop hosting, open “Sound source and options”, tick “Let computers on other networks join too”, start \
    hosting again, and join with the code it shows.";

fn not_found_message(code: &str, notes: &SearchNotes) -> String {
    if let Some(found) = &notes.unreachable_host {
        return format!(
            "{found} Either the host's firewall is blocking Unison (allow it to accept incoming \
             connections), or this network does not let devices connect to each other. {RELAY_ADVICE}"
        );
    }

    let mut details = Vec::new();
    if let Some(err) = &notes.discovery_failed {
        details.push(format!("mDNS failed: {err}"));
    }
    if notes.scanned_targets > 0 {
        details.push(format!("scanned {} local LAN address(es)", notes.scanned_targets));
    }
    if let Some(err) = &notes.relay_error {
        details.push(format!("relay unreachable: {err}"));
    }
    let summary = if details.is_empty() {
        String::new()
    } else {
        format!(" [{}]", details.join("; "))
    };

    if let Some(typed) = &notes.typed_address {
        return format!(
            "{}, and no session with code {code} was found on this network either.{summary} The host's \
             address changes when it joins another network: check the address the host shows now, or type just \
             the code. On campus/office Wi-Fi with client isolation, try a personal hotspot or enable the internet relay. {RELAY_ADVICE}",
            capitalized(typed)
        );
    }

    format!(
        "No session with code {code} was found.{summary} Check that the host is running, both devices are on the same \
         network, and firewalls allow Unison. On college/hostel Wi-Fi that blocks peer-to-peer traffic or high ports, \
         try typing CODE@HOST_IP, switching to a phone hotspot, or enabling the internet relay. {RELAY_ADVICE}"
    )
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The name the host gave for itself, or `fallback` for hosts that give none
fn host_name_of(connection: &Connection, fallback: &str) -> String {
    connection
        .stream
        .host_name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

/// Join a host that answered the "who has this code" query.
///
/// `Ok(None)` means none of its addresses could be reached; that is noted,
/// and the caller goes on to try the relay.
async fn join_discovered(
    client: &StreamClient,
    host: &discovery::DiscoveredHost,
    code: &str,
    notes: &mut SearchNotes,
) -> Result<Option<Joined>, String> {
    let mut last_error = None;
    for address in &host.addresses {
        match client.connect(&address.to_string(), host.port, code).await {
            Ok(connection) => {
                return Ok(Some(Joined {
                    connection,
                    host_name: host.name.clone(),
                    route: format!("local network, {address}"),
                }))
            }
            Err(e) if e.should_try_next_address() => last_error = Some(e),
            Err(e) => return Err(explain(&e, code)),
        }
    }
    let tried: Vec<String> = host.addresses.iter().map(|a| a.to_string()).collect();
    tracing::warn!("Found {} at {} but could not connect", host.name, tried.join(", "));
    notes.unreachable_host = Some(format!(
        "Found '{}' on this network at {}, but could not connect to it ({}).",
        host.name,
        tried.join(", "),
        last_error.map(|e| e.to_string()).unwrap_or_default(),
    ));
    Ok(None)
}

/// Look for the session at each of `targets`.
async fn scan_local_network(
    client: &Arc<StreamClient>,
    code: &str,
    targets: Vec<std::net::SocketAddr>,
) -> Option<Joined> {
    if targets.is_empty() {
        return None;
    }
    tracing::info!("Looking for session {} at {} local addresses", code, targets.len());

    let (address, connection) = tokio::time::timeout(SCAN_TIMEOUT, client.connect_first(targets, code))
        .await
        .ok()??;
    let ip = address.ip().to_string();
    Some(Joined {
        host_name: host_name_of(&connection, &ip),
        connection,
        route: format!("local network, {ip}"),
    })
}

fn explain(error: &ConnectError, code: &str) -> String {
    match error {
        ConnectError::Rejected(_) => {
            format!("The host did not accept code {code}. Check the code shown on the host computer.")
        }
        other => format!("{}.", capitalized(&other.to_string())),
    }
}

/// Stop hosting or leave the session.
#[tauri::command]
pub async fn stop_session() -> Result<(), String> {
    let session = {
        let mut guard = lock_session();
        if matches!(*guard, Session::Starting) {
            // Leave an in-progress start alone; it owns the slot.
            return Err("Still starting, one moment…".into());
        }
        std::mem::replace(&mut *guard, Session::Idle)
    };
    // Tearing down says goodbye on the network, which can take a moment.
    tokio::task::spawn_blocking(move || drop(session))
        .await
        .map_err(|e| e.to_string())
}

/// Stop any session immediately. Called when the app is closing, so that a
/// sound output this app switched is switched back.
pub fn shutdown() {
    let session = std::mem::replace(&mut *lock_session(), Session::Idle);
    drop(session);
}

/// While hosting: send everything this computer plays to the capture device
/// by making it the system's sound output. Undone when hosting stops.
#[tauri::command]
pub fn route_system_sound() -> Result<(), String> {
    match &mut *lock_session() {
        Session::Host(host) => host.route_system_sound(),
        _ => Err("Not hosting a session.".into()),
    }
}

/// While hosting: put the system's sound output back to what it was.
#[tauri::command]
pub fn restore_system_sound() -> Result<(), String> {
    match &mut *lock_session() {
        Session::Host(host) => {
            host.restore_system_sound();
            Ok(())
        }
        _ => Err("Not hosting a session.".into()),
    }
}

/// Adjust this speaker's timing by ear: positive plays later, negative earlier.
#[tauri::command]
pub fn set_sync_trim(trim_ms: i64) -> Result<i64, String> {
    match &*lock_session() {
        Session::Client(client) => Ok(client.pipeline.set_trim_ms(trim_ms)),
        _ => Err("Not joined to a session.".into()),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Speaker {
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HostStatus {
    pub code: String,
    pub speakers: Vec<Speaker>,
    /// Addresses for the `CODE@ADDRESS` fallback
    pub lan_addresses: Vec<String>,
    /// Whether other computers can find the session by its code
    pub discoverable: bool,
    pub discovery_error: Option<String>,
    pub input_device: String,
    pub output_device: String,
    /// Where this computer's sound is going right now
    pub system_output: Option<String>,
    /// Whether the app can point the system's sound at the capture device
    pub can_route_system_sound: bool,
    /// The operating system captures the sound itself: nothing to route
    pub builtin_capture: bool,
    /// This computer plays the original live, ahead of the others
    pub original_stays_audible: bool,
    /// The output that will be put back when hosting stops, if the app switched it
    pub restore_output: Option<String>,
    /// Capture level, 0.0 to 1.0
    pub level: f32,
    /// How long the capture device has delivered nothing but silence
    pub silent_ms: u64,
    relay: RelayState,
    /// What is being shared: "system", "device" or "file"
    pub source_kind: SourceKind,
    /// Playback of the file being shared, if that is the source
    pub transport: Option<Transport>,
    /// Master gain in dB
    pub gain_db: f32,
    /// Delay of the host's own speakers, set by auto-align
    pub monitor_delay_ms: f32,
    /// Levels of what is being sent, after the master gain
    pub audio: HostAudioStats,
    pub encrypted: bool,
    pub codec: &'static str,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientStatus {
    pub code: String,
    pub host_name: String,
    pub route: String,
    pub output_device: String,
    pub encrypted: bool,
    /// This computer's own volume (0.0 to 1.0) and mute
    pub local_volume: f32,
    pub local_muted: bool,
    #[serde(flatten)]
    pub sync: ClientSnapshot,
}

/// Everything the UI needs to draw the current state
#[derive(Debug, Clone, Serialize)]
pub struct AppStatus {
    /// "idle", "starting", "host" or "client"
    pub mode: &'static str,
    pub host: Option<HostStatus>,
    pub client: Option<ClientStatus>,
}

#[tauri::command]
pub fn get_status() -> AppStatus {
    match &*lock_session() {
        Session::Idle => AppStatus { mode: "idle", host: None, client: None },
        Session::Starting => AppStatus { mode: "starting", host: None, client: None },
        Session::Host(host) => {
            let now = proto::now_ns();
            let (level, silent_ms) = match &host.capture {
                Some(capture) => {
                    let last_sound = capture.last_signal_ns().unwrap_or(host.started_ns);
                    (capture.level(), now.saturating_sub(last_sound) / 1_000_000)
                }
                // A file plays what it holds; silence in it is not a fault.
                None => (host.pipeline.stats().peak_left.max(host.pipeline.stats().peak_right), 0),
            };
            AppStatus {
                mode: "host",
                host: Some(HostStatus {
                    code: host.code.clone(),
                    speakers: host
                        .server
                        .clients()
                        .into_iter()
                        .map(|c| Speaker { name: c.device_name, address: c.address })
                        .collect(),
                    lan_addresses: lan_addresses(),
                    discoverable: host.advertiser.is_some(),
                    discovery_error: host.discovery_error.clone(),
                    input_device: host.input_device.clone(),
                    output_device: host.output_device.clone(),
                    system_output: audio::default_output_device_name(),
                    can_route_system_sound: host.can_route_system_sound,
                    builtin_capture: host.builtin_capture,
                    original_stays_audible: host.original_stays_audible,
                    restore_output: host.restore_output.clone(),
                    level,
                    silent_ms,
                    relay: host.relay.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                    source_kind: host.source_kind,
                    transport: host.file.as_ref().map(|f| f.transport()),
                    gain_db: host.gain_db,
                    monitor_delay_ms: host.pipeline.monitor_delay_ms(),
                    audio: host.pipeline.stats(),
                    encrypted: host.server.is_encrypted(),
                    codec: if host.server.codec() == proto::Codec::Opus { "opus" } else { "pcm" },
                    uptime_secs: now.saturating_sub(host.started_ns) / 1_000_000_000,
                }),
                client: None,
            }
        }
        Session::Client(client) => AppStatus {
            mode: "client",
            host: None,
            client: Some(ClientStatus {
                code: client.code.clone(),
                host_name: client.host_name.clone(),
                route: client.route.clone(),
                output_device: client.output_device.clone(),
                encrypted: client.encrypted,
                local_volume: client.local_volume,
                local_muted: client.local_muted,
                sync: client.pipeline.snapshot(),
            }),
        },
    }
}

/// These tests drive the real command layer against this machine's audio
/// devices, local network and mDNS stack, standing in for "the other
/// computer" with the library crates. They are ignored by default; run with
///
/// ```text
/// cargo test -p syncspeaker-desktop -- --ignored --test-threads=1 --skip internet_option
/// ```
///
/// Only silence is ever played, so they are safe to run with speakers on.
#[cfg(test)]
mod tests {
    use super::*;
    use syncspeaker_protocol::Message;

    /// The session is process-wide state, so these tests must not overlap.
    static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[test]
    fn a_microphone_is_never_chosen_or_accepted() {
        let none: Vec<String> = Vec::new();
        for mic in ["MacBook Air Microphone", "External Microphone", "Microphone Array (Realtek(R) Audio)"] {
            let error = choose_capture_source(Some(mic), true, &none).unwrap_err();
            assert!(error.contains("microphone"), "{error}");
        }
        // With nothing to capture the computer's sound, hosting is refused
        // instead of falling back to the default input.
        let error = choose_capture_source(None, false, &none).unwrap_err();
        assert!(error.contains("never uses the microphone"), "{error}");
        let error = choose_capture_source(Some(audio::SYSTEM_SOUND_DEVICE_NAME), false, &none).unwrap_err();
        assert!(error.contains("never uses the microphone"), "{error}");
    }

    #[test]
    fn the_computers_own_sound_is_chosen_automatically() {
        let blackhole = vec!["BlackHole 2ch".to_string()];
        let none: Vec<String> = Vec::new();

        // An installed loopback device first, then the built-in capture.
        assert_eq!(
            choose_capture_source(None, true, &blackhole),
            Ok(CaptureSource::Device("BlackHole 2ch".into()))
        );
        assert_eq!(choose_capture_source(None, true, &none), Ok(CaptureSource::ThisComputer));
        assert_eq!(choose_capture_source(Some(""), true, &none), Ok(CaptureSource::ThisComputer));

        // Either can be picked explicitly.
        assert_eq!(
            choose_capture_source(Some(audio::SYSTEM_SOUND_DEVICE_NAME), true, &blackhole),
            Ok(CaptureSource::ThisComputer)
        );
        assert_eq!(
            choose_capture_source(Some("CABLE Output (VB-Audio Virtual Cable)"), false, &none),
            Ok(CaptureSource::Device("CABLE Output (VB-Audio Virtual Cable)".into()))
        );
    }

    #[test]
    fn the_device_list_offers_no_microphones() {
        let devices = list_audio_devices();
        let sources = devices["sources"].as_array().unwrap();
        for source in sources {
            let id = source["id"].as_str().unwrap();
            assert!(audio::is_system_sound_source(id), "{id} offered as a sound to share");
        }
        if let Some(recommended) = devices["recommended_source"].as_str() {
            assert!(sources.iter().any(|s| s["id"] == recommended));
        }
    }

    #[test]
    fn the_active_networks_address_is_listed_first() {
        let addresses = lan_addresses();
        if let Some(primary) = primary_address() {
            assert_eq!(addresses.first(), Some(&primary), "{addresses:?}");
        }
    }

    #[test]
    fn failure_messages_say_what_to_do() {
        let typed = SearchNotes {
            typed_address: Some("could not reach 192.168.31.157:4953 (timed out)".into()),
            ..SearchNotes::default()
        };
        let message = not_found_message("48213", &typed);
        assert!(
            message.starts_with("Could not reach 192.168.31.157:4953 (timed out), and no session with code 48213"),
            "{message}"
        );
        assert!(message.contains("type just the code"), "{message}");
        assert!(message.contains("Let computers on other networks join too"), "{message}");

        // Finding the host but not reaching it is the more telling fact.
        let unreachable = SearchNotes {
            typed_address: typed.typed_address.clone(),
            unreachable_host: Some(
                "Found 'Studio' on this network at 10.83.19.73, but could not connect to it \
                 (could not reach 10.83.19.73:4953 (timed out))."
                    .into(),
            ),
            ..SearchNotes::default()
        };
        let message = not_found_message("48213", &unreachable);
        assert!(message.starts_with("Found 'Studio'"), "{message}");
        assert!(message.contains("firewall"), "{message}");
        assert!(message.contains("does not let devices connect to each other"), "{message}");
        assert!(message.contains("Let computers on other networks join too"), "{message}");

        let message = not_found_message("48213", &SearchNotes::default());
        assert!(message.starts_with("No session with code 48213 was found."), "{message}");
        assert!(message.contains("Let computers on other networks join too"), "{message}");
    }

    // ── Finding the host. These use stand-ins for mDNS and the relay and
    //    only connect within this machine, so they run anywhere.

    /// A lookup that finds nothing and probes nothing
    fn lookup_nothing() -> Lookup {
        Lookup {
            discover: Arc::new(|_: &str| Ok(None)),
            scan_targets: Arc::new(Vec::new),
            relay_host: None,
        }
    }

    fn local(port: u16) -> std::net::SocketAddr {
        std::net::SocketAddr::from(([127, 0, 0, 1], port))
    }

    /// A port on this machine with nothing listening on it
    fn closed_port() -> u16 {
        std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn direct(code: &str, port: u16) -> JoinTarget {
        JoinTarget::Direct {
            code: code.into(),
            host: "127.0.0.1".into(),
            port: Some(port),
        }
    }

    fn client() -> Arc<StreamClient> {
        Arc::new(StreamClient::new("Test Speaker".into()))
    }

    /// The reported problem: CODE@ADDRESS typed with an address where the
    /// host no longer is, for example after it moved to another network.
    #[tokio::test]
    async fn an_address_that_does_not_answer_falls_back_to_searching_by_code() {
        let code = "48213";
        let server = StreamServer::new(Some(0), code).with_host_name("Moved Host");
        let port = server.start().await.unwrap().port();
        let lookup = Lookup {
            scan_targets: Arc::new(move || vec![local(closed_port()), local(port)]),
            ..lookup_nothing()
        };

        let joined = reach_host_with(&client(), &direct(code, closed_port()), &lookup)
            .await
            .expect("found by its code instead");
        assert_eq!(joined.host_name, "Moved Host");
        assert_eq!(joined.route, "local network, 127.0.0.1");
    }

    #[tokio::test]
    async fn a_wrong_code_at_a_working_address_is_refused_without_searching() {
        let server = StreamServer::new(Some(0), "48213");
        let port = server.start().await.unwrap().port();
        let searched = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let lookup = Lookup {
            discover: {
                let searched = searched.clone();
                Arc::new(move |_: &str| {
                    searched.store(true, std::sync::atomic::Ordering::Relaxed);
                    Ok(None)
                })
            },
            ..lookup_nothing()
        };

        let error = reach_host_with(&client(), &direct("11111", port), &lookup)
            .await
            .err()
            .expect("refused");
        assert!(error.contains("did not accept code 11111"), "{error}");
        assert!(!searched.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[tokio::test]
    async fn an_address_that_does_not_answer_and_no_host_found_says_so() {
        let dead = closed_port();
        let error = reach_host_with(&client(), &direct("48213", dead), &lookup_nothing())
            .await
            .err()
            .expect("nothing to join");
        assert!(
            error.starts_with(&format!("Could not reach 127.0.0.1:{dead}")),
            "{error}"
        );
        assert!(error.contains("no session with code 48213 was found"), "{error}");
        assert!(error.contains("type just the code"), "{error}");
    }

    /// A network that passes announcements but blocks connections between
    /// devices: the host is found by its code but cannot be reached. That
    /// used to end the search; now the relay is still tried.
    #[tokio::test]
    async fn a_found_host_that_cannot_be_reached_still_leads_to_the_relay() {
        // A host reachable only "through the relay" (here: this machine),
        // under a code that is also its relay port, as the app arranges.
        let relay_port = std::net::TcpListener::bind(("0.0.0.0", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let code = relay_port.to_string();
        let server = StreamServer::new(Some(relay_port), code.clone()).with_host_name("Far Host");
        server.start().await.unwrap();

        let unreachable = discovery::DiscoveredHost {
            name: "Far Host".into(),
            addresses: vec![std::net::Ipv4Addr::LOCALHOST],
            port: closed_port(),
            code: code.clone(),
            protocol_version: Some(proto::PROTOCOL_VERSION),
        };
        let scanned = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let lookup = Lookup {
            discover: Arc::new(move |_: &str| Ok(Some(unreachable.clone()))),
            scan_targets: {
                let scanned = scanned.clone();
                Arc::new(move || {
                    scanned.store(true, std::sync::atomic::Ordering::Relaxed);
                    Vec::new()
                })
            },
            relay_host: Some("127.0.0.1".into()),
        };

        let joined = reach_host_with(&client(), &JoinTarget::Code(code), &lookup)
            .await
            .expect("joins through the relay");
        assert_eq!(joined.route, "internet relay");
        assert_eq!(joined.host_name, "Far Host");
        // The host answered, so there was no need to probe the network.
        assert!(!scanned.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[tokio::test]
    async fn a_found_host_that_cannot_be_reached_is_explained() {
        let unreachable = discovery::DiscoveredHost {
            name: "Studio".into(),
            addresses: vec![std::net::Ipv4Addr::LOCALHOST],
            port: closed_port(),
            code: "48213".into(),
            protocol_version: Some(proto::PROTOCOL_VERSION),
        };
        let lookup = Lookup {
            discover: Arc::new(move |_: &str| Ok(Some(unreachable.clone()))),
            ..lookup_nothing()
        };

        let error = reach_host_with(&client(), &JoinTarget::Code("48213".into()), &lookup)
            .await
            .err()
            .expect("cannot join");
        assert!(error.starts_with("Found 'Studio' on this network at 127.0.0.1, but could not connect"), "{error}");
        assert!(error.contains("Let computers on other networks join too"), "{error}");
    }

    async fn find(code: &str, secs: u64) -> Option<discovery::DiscoveredHost> {
        let code = code.to_string();
        tokio::task::spawn_blocking(move || discovery::find_host(&code, Duration::from_secs(secs)))
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "uses this machine's audio devices and local network"]
    async fn hosting_can_be_joined_by_code_and_stops_cleanly() {
        let _serial = SERIAL.lock().await;

        // Capture from a loopback device so nothing audible is recorded or played.
        let Some(input) = audio::list_input_devices()
            .into_iter()
            .find(|d| d.to_lowercase().contains("blackhole"))
        else {
            eprintln!("skipped: no loopback input device on this machine");
            return;
        };

        let code = start_host(None, Some(input.clone()), None, None, false, None, None, None, None)
            .await
            .expect("hosting starts");
        assert_eq!(discovery::normalize_code(&code).as_deref(), Some(code.as_str()));

        let status = get_status();
        assert_eq!(status.mode, "host");
        let host = status.host.expect("host status");
        assert_eq!(host.code, code);
        assert_eq!(host.input_device, input);
        assert!(host.discoverable, "{:?}", host.discovery_error);
        assert!(host.speakers.is_empty());

        // A second session cannot be started on top of the first.
        let again = start_host(None, Some(input.clone()), None, None, false, None, None, None, None).await;
        assert!(again.unwrap_err().contains("already hosting"));

        // "The other computer": find the session by its code and join it.
        let found = find(&code, 5).await.expect("session is discoverable by its code");
        assert_eq!(found.port, network::DEFAULT_PORT);
        let other = StreamClient::new("Other Computer".into());
        let mut conn = other
            .connect(&found.addresses[0].to_string(), found.port, &code)
            .await
            .expect("joins with the right code");

        // Live audio arrives as consecutive 20 ms packets, each stamped to
        // play about half a second after it was captured.
        let mut previous: Option<proto::AudioPacket> = None;
        let mut packets = 0;
        while packets < 50 {
            let received = tokio::time::timeout(Duration::from_secs(3), conn.incoming.recv())
                .await
                .expect("audio keeps arriving")
                .expect("connection stays open");
            let Message::AudioData(packet) = received.message else { continue };

            assert_eq!(packet.samples.len(), proto::SAMPLES_PER_CHUNK);
            let lead_ms = (packet.timestamp as i64 - received.received_at_ns as i64) / 1_000_000;
            assert!((350..=520).contains(&lead_ms), "packet due in {lead_ms} ms");
            if let Some(previous) = &previous {
                assert_eq!(packet.sequence, previous.sequence + 1);
                let gap_ms = (packet.timestamp - previous.timestamp) as f64 / 1e6;
                assert!((gap_ms - 20.0).abs() < 2.0, "packets {gap_ms} ms apart");
            }
            previous = Some(packet);
            packets += 1;
        }

        let host = get_status().host.unwrap();
        assert_eq!(host.speakers.len(), 1);
        assert_eq!(host.speakers[0].name, "Other Computer");

        // The wrong code is turned away.
        let stranger = StreamClient::new("Stranger".into());
        let wrong = if code == "11111" { "22222" } else { "11111" };
        let rejected = stranger.connect("127.0.0.1", network::DEFAULT_PORT, wrong).await;
        assert!(matches!(rejected, Err(ConnectError::Rejected(_))));

        stop_session().await.expect("stops");
        assert_eq!(get_status().mode, "idle");

        // The other computer sees the host go, the code disappears from the
        // network, and the port is free for the next session.
        let mut ended = false;
        for _ in 0..500 {
            match tokio::time::timeout(Duration::from_secs(2), conn.incoming.recv()).await {
                Ok(None) => {
                    ended = true;
                    break;
                }
                Ok(Some(_)) => {}
                Err(_) => break,
            }
        }
        assert!(ended, "client was not told the host stopped");
        // The host's "goodbye" announcement is still crossing the network
        // for a moment; a search started in that instant can overhear it.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(find(&code, 2).await.is_none(), "session still advertised after stopping");
        StreamServer::new(None, "0000")
            .start()
            .await
            .expect("port is released");
    }

    /// Changes this machine's sound output while it runs, and puts it back.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "uses this machine's audio devices and briefly changes its sound output"]
    async fn sharing_system_sound_switches_the_output_and_puts_it_back() {
        let _serial = SERIAL.lock().await;

        let Some(loopback) = audio::list_input_devices()
            .into_iter()
            .find(|d| d.to_lowercase().contains("blackhole"))
        else {
            eprintln!("skipped: no loopback input device on this machine");
            return;
        };
        let original = audio::default_output_device_name().expect("a sound output");
        if original == loopback {
            eprintln!("skipped: the sound output is already the loopback device");
            return;
        }

        // Whatever happens below, leave this machine's sound output as it was found.
        struct PutBack(String);
        impl Drop for PutBack {
            fn drop(&mut self) {
                shutdown();
                if audio::default_output_device_name().as_deref() != Some(self.0.as_str()) {
                    let _ = audio::set_system_output_device(&self.0);
                }
            }
        }
        let _put_back = PutBack(original.clone());

        // Not hosting: nothing to route.
        assert!(route_system_sound().is_err());

        start_host(None, Some(loopback.clone()), None, None, false, None, None, None, None).await.expect("hosting starts");
        let host = get_status().host.unwrap();
        assert!(host.can_route_system_sound);
        assert_eq!(host.system_output.as_deref(), Some(original.as_str()));
        assert_eq!(host.restore_output, None);
        // The host keeps playing through the real speakers, by name.
        assert_eq!(host.output_device, original);

        // "Share this computer's sound"
        route_system_sound().expect("switches the output");
        let host = get_status().host.unwrap();
        assert_eq!(host.system_output.as_deref(), Some(loopback.as_str()));
        assert_eq!(host.restore_output.as_deref(), Some(original.as_str()));

        // Pressing it again changes nothing and still remembers the original.
        route_system_sound().expect("already routed");
        assert_eq!(get_status().host.unwrap().restore_output.as_deref(), Some(original.as_str()));

        // "Switch back"
        restore_system_sound().expect("switches back");
        let host = get_status().host.unwrap();
        assert_eq!(host.system_output.as_deref(), Some(original.as_str()));
        assert_eq!(host.restore_output, None);

        // Stopping while shared puts the output back by itself.
        route_system_sound().expect("switches the output");
        assert_eq!(audio::default_output_device_name().as_deref(), Some(loopback.as_str()));
        stop_session().await.expect("stops");
        assert_eq!(audio::default_output_device_name().as_deref(), Some(original.as_str()));

        // So does the app closing while shared.
        start_host(None, Some(loopback.clone()), None, None, false, None, None, None, None).await.expect("hosting starts again");
        route_system_sound().expect("switches the output");
        shutdown();
        assert_eq!(get_status().mode, "idle");
        assert_eq!(audio::default_output_device_name().as_deref(), Some(original.as_str()));
    }

    /// Opens a public tunnel to this machine on bore.pub for a few seconds.
    /// Run it on its own, deliberately:
    /// `cargo test -p syncspeaker-desktop -- --ignored internet_option`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "opens a public tunnel through bore.pub"]
    async fn internet_option_makes_the_same_code_work_through_the_relay() {
        let _serial = SERIAL.lock().await;

        let Some(input) = audio::list_input_devices()
            .into_iter()
            .find(|d| d.to_lowercase().contains("blackhole"))
        else {
            eprintln!("skipped: no loopback input device on this machine");
            return;
        };

        let code = start_host(None, Some(input), None, None, true, None, None, None, None).await.expect("hosting starts");
        let relay = get_status().host.unwrap().relay;
        assert!(matches!(relay, RelayState::Active), "relay not active: {relay:?}");

        // Reach the session the way a computer on another network would.
        let port = discovery::code_as_port(&code).expect("relay codes are ports");
        let remote = StreamClient::new("Remote Computer".into());
        let mut conn = remote
            .connect(RELAY_HOST, port, &code)
            .await
            .expect("joins through the relay with the same code");

        let mut packets = 0;
        while packets < 25 {
            let received = tokio::time::timeout(Duration::from_secs(5), conn.incoming.recv())
                .await
                .expect("audio arrives through the relay")
                .expect("connection stays open");
            if matches!(received.message, Message::AudioData(_)) {
                packets += 1;
            }
        }

        stop_session().await.expect("stops");
        assert_eq!(get_status().mode, "idle");
    }

    /// The situation reported from two real computers: the host is there,
    /// but nothing answers the "who has this code" query, so only
    /// CODE@ADDRESS used to work.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "uses this machine's audio devices and local network"]
    async fn joining_by_code_works_when_discovery_gets_no_answer() {
        let _serial = SERIAL.lock().await;

        // A host on the usual port that is NOT advertised over mDNS.
        let code = discovery::generate_code();
        let server = Arc::new(
            StreamServer::new(None, code.clone()).with_host_name("Quiet Host"),
        );
        server.start().await.expect("the usual port is free");
        assert!(find(&code, 2).await.is_none(), "this test needs an unadvertised host");

        let started = std::time::Instant::now();
        let summary = join_session(code.clone(), None, None).await.expect("joins with the code alone");
        let took = started.elapsed();

        assert!(summary.contains("Quiet Host"), "{summary}");
        assert!(summary.contains("local network"), "{summary}");
        assert!(took < Duration::from_secs(5), "took {took:?}");
        assert_eq!(server.clients().len(), 1);
        let client = get_status().client.expect("joined");
        assert_eq!(client.code, code);
        assert!(client.sync.connected);

        stop_session().await.expect("leaves");

        // A code nobody is hosting is still reported as not found.
        let nobody = if code == "11111" { "22222" } else { "11111" };
        let error = join_session(format!("{nobody}@127.0.0.1"), None, None).await.unwrap_err();
        assert!(error.contains("did not accept code"), "{error}");
        assert_eq!(get_status().mode, "idle");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "uses this machine's audio devices and local network"]
    async fn joining_by_code_finds_the_host_and_synchronizes() {
        let _serial = SERIAL.lock().await;

        // "The other computer": a host streaming silence, advertised under a code.
        let code = discovery::generate_code();
        let server = Arc::new(StreamServer::new(Some(0), code.clone()));
        let port = server.start().await.unwrap().port();
        let advertiser = {
            let code = code.clone();
            tokio::task::spawn_blocking(move || {
                discovery::ServiceAdvertiser::start(&code, "Other Computer", port, proto::PROTOCOL_VERSION)
            })
            .await
            .unwrap()
            .expect("advertises")
        };
        let feeder = {
            let server = server.clone();
            tokio::spawn(async move {
                let start = proto::now_ns() + proto::PLAYOUT_DELAY_MS * 1_000_000;
                let mut tick = tokio::time::interval(Duration::from_millis(20));
                for sequence in 0u32..=u32::MAX {
                    tick.tick().await;
                    let _ = server.broadcast_audio(&proto::AudioPacket {
                        stream_id: 1,
                        sequence,
                        timestamp: start + sequence as u64 * proto::CHUNK_DURATION_NS,
                        samples: vec![0.0; proto::SAMPLES_PER_CHUNK],
                    });
                }
            })
        };

        // A wrong code typed with the right address is refused, and the app stays idle.
        let wrong = if code == "11111" { "22222" } else { "11111" };
        let refused = join_session(format!("{wrong}@127.0.0.1:{port}"), None, None).await;
        assert!(refused.unwrap_err().contains("did not accept code"));
        assert_eq!(get_status().mode, "idle");

        // The code alone is enough to find the host and join.
        let summary = join_session(code.clone(), None, None).await.expect("joins by code");
        assert!(summary.contains("Other Computer"), "{summary}");
        assert!(summary.contains("local network"), "{summary}");
        assert_eq!(server.clients().len(), 1);

        tokio::time::sleep(Duration::from_millis(2500)).await;
        let status = get_status();
        assert_eq!(status.mode, "client");
        let client = status.client.expect("client status");
        assert_eq!(client.code, code);
        assert_eq!(client.host_name, "Other Computer");
        assert!(client.sync.connected);
        assert!(client.sync.ready, "{:?}", client.sync);
        // Same machine, so the two clocks are one clock.
        assert!(client.sync.offset_ms.abs() < 3.0, "offset {} ms", client.sync.offset_ms);
        assert!(client.sync.rtt_ms < 20.0, "rtt {} ms", client.sync.rtt_ms);
        // About the playout delay's worth of audio is waiting for its turn.
        assert!((380.0..=560.0).contains(&client.sync.buffer_ms), "buffer {} ms", client.sync.buffer_ms);
        // Only packets that came due while the clocks were still being matched are skipped.
        assert!(client.sync.late_drops <= 30, "{} late drops", client.sync.late_drops);

        let drops_before = client.sync.late_drops;
        tokio::time::sleep(Duration::from_millis(1000)).await;
        assert_eq!(get_status().client.unwrap().sync.late_drops, drops_before, "dropping audio in steady state");

        assert_eq!(set_sync_trim(40), Ok(40));
        assert_eq!(set_sync_trim(9999), Ok(250));
        assert_eq!(get_status().client.unwrap().sync.trim_ms, 250);

        // The host goes away: the client notices.
        feeder.abort();
        drop(advertiser);
        server.stop();
        let mut noticed = false;
        for _ in 0..200 {
            if !get_status().client.unwrap().sync.connected {
                noticed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(noticed, "client did not notice the host stopping");

        stop_session().await.expect("leaves");
        assert_eq!(get_status().mode, "idle");
        assert!(set_sync_trim(0).is_err());
    }
}
