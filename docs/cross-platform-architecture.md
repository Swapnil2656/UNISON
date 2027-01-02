# Unison — Cross-Platform Ecosystem Architecture (`v1.0` Blueprint)

> [!IMPORTANT]
> **macOS Status: APPROVED & FROZEN (`v0.2.0` / commit `608d4bc`).**  
> Zero macOS source files were modified to produce this architecture. Every new platform (starting with **iOS**, followed by **Android**, **Windows**, and **Linux**) plugs into the existing Rust workspace and wire protocol so **any mix of OSes can host, listen, queue, control, and discover playlists in the same room.**

---

## 1. Guiding Architectural Principles

1. **One Wire Contract, Five Operating Systems.** Every client and host speaks the exact same binary protocol (`MAGIC`, `PROTOCOL_VERSION = 3`, message IDs `0x01..0x51`) with **pure-Rust E2E encryption** (`X25519` + `SHA-256` + `ChaCha20-Poly1305`) — no platform-specific wire quirks.
2. **One Canonical Internal Audio Bus.** Regardless of hardware sample rate (e.g., `44.1 kHz` Android/Bluetooth vs. `48 kHz` iOS/macOS/Windows/Linux), everything crossing the network is normalized to **`48 kHz · 2-channel stereo · 20 ms chunks (960 frames)`** in either **Opus** (mobile / relay / weak Wi-Fi) or **f32 PCM** (lossless LAN).
3. **Host Is the Single Clock Authority.** The host stamps every chunk with `T_play = T_capture + playout_delay_ns`. Every speaker (regardless of OS or network path) schedules playout on its own monotonic clock using four-timestamp NTP offset estimation and ±1% drift resampling.
4. **Capabilities Over Assumptions.** Each OS declares what it *can* do at handshake time (`HostSystemAudio`, `HostFile`, `HostMicBlocked`, `OpusCodec`, `RemoteMediaControl`, `BackgroundAudio`). The UI adapts gracefully instead of hiding broken buttons.
5. **Backward Compatibility with Approved macOS `v0.2.0`.** All future protocol extensions use **additive capability bits or new message IDs (`>= 0x60`)** — never breaking existing `0x01..0x51` frames.

---

## 2. High-Level Ecosystem Topology

```mermaid
flowchart TB
    subgraph CLOUD["Cloud Infrastructure (Already Live)"]
        RELAY["Unison WSS Relay (Rust / Render)\nwss://syncspeaker-relay.onrender.com\nTLS + Room Routing (Blind E2E Relay)"]
        DB["Neon Postgres\nCommunity Playlists & Per-Device Likes"]
        RELAY --- DB
    end

    subgraph ROOM["Single Synchronized Room (5-Digit Code · E2E Encrypted)"]
        HOST["HOST (Any Capable OS)\nmacOS 14.2+ | Windows | Linux | Android | iOS (File/In-App)"]
        CORE["Shared Rust Core Engine\nprotocol · sync · audio DSP · network · engine"]
        HOST --- CORE

        MAC["macOS Speaker\n(Approved v0.2.0)"]
        WIN["Windows 10/11\nSpeaker / Host"]
        LIN["Linux (PipeWire/Pulse)\nSpeaker / Host"]
        IOS["iOS (iPhone / iPad)\nSpeaker · Remote · Queue"]
        AND["Android\nSpeaker · Remote · Host*"]

        CORE <-->|"Direct LAN TCP\n(mDNS / Subnet Scan)"| MAC
        CORE <-->|"Direct LAN TCP"| WIN
        CORE <-->|"Direct LAN TCP"| LIN
        CORE <-->|"Direct LAN TCP\nor WSS Relay"| IOS
        CORE <-->|"Direct LAN TCP\nor WSS Relay"| AND
    end

    HOST <-->|"WSS Port 443\n(Cross-Network / Isolated Wi-Fi)"| RELAY
    IOS -.->|"WSS Port 443\n(Wi-Fi / 4G / 5G)"| RELAY
    AND -.->|"WSS Port 443\n(Wi-Fi / 4G / 5G)"| RELAY
    WIN -.->|"WSS Port 443"| RELAY
    LIN -.->|"WSS Port 443"| RELAY
```

**Any-to-Any Guarantee:**
- macOS hosts → iOS, Android, Windows, Linux, and other Macs all play in sync.
- Windows or Linux hosts → iOS, Android, macOS, Windows, and Linux all play in sync.
- iOS hosts (local audio files / in-app music) → macOS, Windows, Linux, Android, and iOS all play in sync.
- Android hosts (local files or Android 10+ `AudioPlaybackCapture`) → entire ecosystem plays in sync.

---

## 3. Clean Layered Architecture (Protecting Approved macOS Code)

Right now, the Rust workspace already has clean shared crates (`protocol`, `sync`, `network`, `discovery`, `audio`, `engine`, `relay`), while `src-tauri/` holds desktop-only glue (`osascript`, `tray.rs`, `bore-cli`, `yt_embed.rs`, `~/.config/unison`).

To scale cleanly to **5 OSes without touching approved macOS code**:

```mermaid
flowchart LR
    subgraph APPS["Platform Shells (Thin UI + OS Glue)"]
        A1["macOS Desktop\n(src-tauri — FROZEN v0.2.0)"]
        A2["Windows & Linux Desktop\n(src-tauri, cfg-gated OS modules)"]
        A3["iOS App\n(SwiftUI or Tauri v2 Mobile)"]
        A4["Android App\n(Kotlin/Compose or Tauri v2 Mobile)"]
    end

    subgraph BRIDGE["New Thin Cross-Platform Facade (Additive Crate)"]
        B1["crates/unison-core\n(Zero Tauri, Zero osascript, Zero tray)\nExposes clean async API + C/UniFFI bindings"]
    end

    subgraph EXISTING["Existing Pure-Rust Crates (Reused 100%)"]
        E1["syncspeaker-engine\n(HostPipeline · ClientPipeline · Queue · FFT)"]
        E2["syncspeaker-network\n(TCP / WSS · E2E Frames · Reconnect)"]
        E3["syncspeaker-sync\n(4-Timestamp NTP · Drift Filter)"]
        E4["syncspeaker-audio\n(Packetizer · Symphonia · DSP/EQ · Opus)"]
        E5["syncspeaker-protocol\n(Wire Codec · X25519 · ChaCha20-Poly1305)"]
        E6["syncspeaker-discovery\n(mDNS · Subnet Scanner)"]
    end

    A1 -.->|"Unchanged (already uses crates)"| E1
    A2 --> B1
    A3 --> B1
    A4 --> B1
    B1 --> E1
    B1 --> E2
    B1 --> E3
    B1 --> E4
    B1 --> E5
    B1 --> E6
```

> [!TIP]
> **Key Isolation Rule:** Add a **new crate** `crates/unison-core` for mobile/cross-platform bindings (with **UniFFI** for Swift/Kotlin or a thin mobile Tauri plugin), while leaving `src-tauri/` untouched for macOS `v0.2.0`. Once iOS/Android/Windows/Linux are verified, desktop platforms can converge onto `unison-core` voluntarily in a future release.

---

## 4. Platform Adapter Traits (Zero `#cfg` Spaghetti)

Every OS-specific feature sits behind a clean trait implemented inside its platform adapter crate/module:

```rust
/// 1. Room Capabilities advertised during Hello / Welcome handshake
pub struct DeviceCapabilities {
    pub can_host_system_audio: bool,   // macOS 14.2+, Linux, Windows (early monitor), Android 10+*
    pub can_host_files: bool,          // All 5 OSes
    pub supports_opus: bool,           // Required true on iOS & Android
    pub supports_remote_control: bool, // Play/Pause/Next/Prev/Seek host playback
    pub supports_lan_mdns: bool,       // Bonjour / NSD / mDNS
    pub supports_background_audio: bool,
    pub default_output_latency_ms: f32,
}

/// 2. Audio Capture (Host side)
pub trait AudioCaptureProvider: Send + Sync {
    fn list_sources(&self) -> Vec<AudioSource>;
    fn start_capture(&self, source_id: &str, tx: PacketSender) -> Result<CaptureHandle>;
    fn silences_local_output(&self) -> bool; // true on macOS SystemAudioTap & Linux Pulse sink
}

/// 3. Audio Output (Host monitor & Listener side)
pub trait AudioOutputProvider: Send + Sync {
    fn list_outputs(&self) -> Vec<OutputDevice>;
    fn open_output(&self, device_id: Option<&str>, ring: AudioRing) -> Result<OutputHandle>;
    fn reported_latency_ms(&self) -> f32; // Hardware/Bluetooth baseline latency
    fn on_route_change(&self, cb: Box<dyn Fn(RouteEvent) + Send + Sync>);
}

/// 4. Now Playing Metadata & Artwork (Host side)
pub trait MediaMetadataProvider: Send + Sync {
    fn current_now_playing(&self, has_live_signal: bool) -> Option<NowPlayingInfo>;
    fn send_command(&self, cmd: RemoteControlCommand) -> Result<()>;
}

/// 5. OS Storage & Secrets (cross-platform replacements for ~/.config/unison)
pub trait AppStorageProvider: Send + Sync {
    fn data_dir(&self) -> PathBuf;          // iOS App Group/Library, Android filesDir, Windows %APPDATA%, Linux XDG
    fn get_secret(&self, key: &str) -> Option<String>; // Keychain / Keystore / Credential Manager / Secret Service
    fn set_secret(&self, key: &str, value: &str) -> Result<()>;
}

/// 6. Background Audio Lifecycle (Critical for Mobile)
pub trait BackgroundLifecycle: Send + Sync {
    fn begin_audio_session(&self) -> Result<()>; // iOS AVAudioSession(.playback) / Android ForegroundService
    fn end_audio_session(&self);
    fn update_os_now_playing(&self, info: &NowPlayingInfo); // iOS MPNowPlayingInfoCenter / Android MediaSession
}
```

### Concrete Implementation Mapping Across All 5 OSes

| Trait | macOS (`v0.2.0` Approved) | Windows 10/11 | Linux (PipeWire/Pulse) | iOS (iPhone / iPad) | Android |
|---|---|---|---|---|---|
| **Audio Capture (Host)** | `SystemAudioTap` (14.2+) / file | WASAPI Loopback (or VB-CABLE for exact sync) | `pulse.rs` private null sink | Local files + in-app player *(optional ReplayKit ext later)* | Local files + Android 10+ `AudioPlaybackCapture` |
| **Audio Output (Listener)** | CoreAudio via `cpal` | WASAPI via `cpal` | ALSA / PipeWire via `cpal` | `AVAudioEngine` / `AVAudioSession` (`.playback`) | `Oboe` / `AAudio` (fallback `AudioTrack`) |
| **Now Playing** | Spotify, Music, VLC, QuickTime, Browsers, `Live System Audio` | `SMTC` (`GlobalSystemMediaTransportControls`) | `MPRIS` over D-Bus | Local queue / in-app player | `MediaSession` / local queue |
| **Remote OS Media UI** | Tray + PlayerBar | System Media Overlay + Tray | MPRIS + Tray | Lock Screen & Dynamic Island (`MPNowPlayingInfoCenter` + `MPRemoteCommandCenter`) | Media Notification & Lock Screen (`MediaSessionCompat`) |
| **LAN Discovery** | `mdns-sd` + subnet scan | `mdns-sd` + Firewall rule + subnet scan | `mdns-sd` / Avahi + subnet scan | `NWBrowser` / Bonjour (`NSBonjourServices`) | `NsdManager` + `MulticastLock` |
| **Secure Storage** | `~/.config/unison` (`0600`) | Windows Credential Manager + `%APPDATA%\Unison` | Secret Service + `$XDG_CONFIG_HOME/unison` | iOS **Keychain** + `Application Support` | Android **EncryptedSharedPreferences / Keystore** |
| **Background Audio** | Always alive | Always alive | Always alive | `UIBackgroundModes: ["audio"]` + interruption handling | Foreground Service (`mediaPlayback`) + Wake/WifiLock |
| **Recommended Codec** | PCM (LAN) / Opus (Relay) | PCM (LAN) / Opus (Relay) | PCM (LAN) / Opus (Relay) | **Opus mandatory** (96–192 kbps) | **Opus mandatory** (96–192 kbps) |

---

## 5. Cross-Platform Wire Protocol Contract (Built on `v3`)

Existing `crates/protocol/src/messages.rs` already defines `Platform` (`MacOS=0x01`, `Windows=0x02`, `Linux=0x03`, `IOS=0x04`, `Android=0x05`) and every core message:

| Range | Message IDs | Purpose | Cross-Platform Compatibility Rule |
|---|---|---|---|
| `0x01–0x04` | `Hello`, `Welcome`, `SyncRequest`, `SyncResponse` | Handshake + 4-timestamp NTP clock sync | Include `Platform` byte; keep `v3` header unchanged |
| `0x10–0x12` | `StreamInfo`, `AudioData` (PCM), `AudioOpus` | Audio metadata & 20 ms frames | **Codec rule:** host auto-selects `Opus` when any joined listener requests mobile/relay bandwidth saving, or encodes dual lanes (PCM for LAN desktops, Opus for mobile/relay) |
| `0x20–0x27` | `Play`, `Pause`, `Stop`, `Seek`, `Volume`, `SpeakerSettings`, `TestTone`, `SpeakerReport` | Transport + per-speaker matrix | `SpeakerReport` lets mobile devices report real Bluetooth/hardware latency & battery/thermal health |
| `0x30–0x31` | `Heartbeat`, `Disconnect` | Keepalive & clean leave | Mobile uses 2 s heartbeat + 8 s grace window for Wi-Fi↔5G handoffs |
| `0x40–0x4A` | `QueueState..RemoteControl` | Unified queue, file upload, `NowPlaying`, guest `RemoteControl` | Shared identically across desktop & mobile; artwork strictly HTTPS URLs (never huge raw bitmaps over cellular) |
| `0x50–0x51` | `KeyExchange`, `EncryptedFrame` | X25519 + ChaCha20-Poly1305 E2E | Pure Rust — identical byte-for-byte on all 5 OSes |
| **`0x60+` (Future, Additive)** | `Capabilities`, `ResumeSession`, `RelayHint`, `AdaptiveBuffer` | Optional upgrades for v3.1+ clients | **Ignored cleanly by `v0.2.0` macOS hosts** so nothing breaks |

### Bandwidth Budget (Critical for Mobile & WSS Relay)

| Codec | Frame Size (20 ms) | Bitrate / Speaker | 5 Speakers on Host Upload | Recommended For |
|---|---|---|---|---|
| **PCM f32 Stereo** (`AudioData 0x11`) | `7,680 bytes` | `~3.07 Mbit/s` | `~15.4 Mbit/s` | Wired/strong 5 GHz LAN desktops only |
| **Opus 192 kbps** (`AudioOpus 0x12`) | `~480 bytes` | `~192 kbit/s` | `~0.96 Mbit/s` | **Default for Relay, Wi-Fi, iOS & Android** (16× less bandwidth, transparent music quality) |
| **Opus 128 kbps** (`AudioOpus 0x12`) | `~320 bytes` | `~128 kbit/s` | `~0.64 Mbit/s` | Cellular 4G/5G / weak Wi-Fi / battery saver |

> [!WARNING]
> **Critical Action Before Mobile Beta:** Today `crates/audio/src/opus_codec.rs` enables Opus conditionally via `cfg(has_opus)`. For iOS & Android builds, **Opus must be statically compiled into the binary** (e.g., `libopus.a` / `libopus.xcframework` for `aarch64-apple-ios` and `arm64-v8a` Android) so every mobile listener can receive low-bandwidth encrypted streams reliably.

---

## 6. Synchronization, Jitter & Hardware Latency Across Mixed OSes

Different operating systems and audio outputs add wildly different hardware delays — even on the exact same Wi-Fi:

| Device / Output Type | Typical Hardware Output Delay | Alignment Mechanism |
|---|---|---|
| MacBook Built-in Speakers | `~10–15 ms` | Baseline |
| Windows WASAPI Shared | `~30–60 ms` | Reported via `SpeakerReport` / Auto-Align |
| Linux PipeWire / Pulse | `~20–50 ms` | Reported via `SpeakerReport` / Auto-Align |
| iPhone / iPad Built-in Speakers | `~15–30 ms` | `AVAudioSession.outputLatency` |
| Android Built-in Speakers (AAudio) | `~25–80 ms` | `AudioTrack` / `AAudio` timestamp delta |
| AirPods / Bluetooth (iOS / macOS) | `~120–180 ms` | Host `Auto-Align` + `-250..+250 ms` trim |
| Android Bluetooth (SBC / AAC) | `~150–350 ms` | Host `Auto-Align` + `-250..+250 ms` trim |

**How Unison Keeps Everyone Physically Locked:**
1. **Adaptive Jitter Buffer per Client:**
   - Wired/5 GHz LAN: `150–300 ms` target
   - Home Wi-Fi / Desktop Relay: `300–500 ms` target (already verified at `0` late drops on two Macs!)
   - Mobile Wi-Fi / 4G / 5G Relay: `500–900 ms` target (auto-grows when RTT jitter spikes, gently contracts when stable)
2. **Route-Change Instant Re-Sync:** When a user puts in AirPods on iOS or connects a Bluetooth speaker on Android mid-song, `on_route_change` immediately updates `reported_latency_ms` and re-aligns playout without dropping from the room.
3. **Host `Auto-Align`:** Takes the slowest reported latency in the room and shifts every faster speaker slightly later so **all rooms hit every beat at the exact same physical millisecond.**
4. **Network Handoff Resilience (Mobile):** When iOS/Android jumps from Wi-Fi to 5G, the client keeps its `session_id` + `ClientPipeline` alive, reconnects to the WSS Relay with exponential backoff (`0.5s → 1s → 2s → 4s`), re-syncs clock in `< 300 ms`, and resumes seamlessly.

---

## 7. Real-Time Visualizers Across All Devices

Because **`ClientPipeline` already computes a real 32-band logarithmic FFT locally** from the decoded incoming audio stream:
- **Zero extra network bandwidth** for visualizers on any OS.
- **Zero Screen Recording permission** on iOS, Android, Windows, Linux, or macOS listeners.
- **Delay-aligned** to each device's own `buffer_ms + output_latency_ms`, so mobile bars pulse at the exact moment sound leaves that phone's speakers.
- **Low-power mode on mobile:** Cap visualizer redraws to `30 fps` when battery saver is active or `0 fps` when screen is locked / app is backgrounded (audio stays locked at full priority!).

---

## 8. Security, Privacy & Community Ecosystem

- **End-to-End Encryption:** Every room generates an ephemeral `X25519` keypair per peer, derives directional `ChaCha20-Poly1305` keys bound to the 5-digit `session_code`, and frames every audio/control/queue message inside `EncryptedFrame (0x51)`. The WSS Relay (`Render`) is **zero-knowledge** — it cannot read audio, track titles, or commands.
- **Community Playlists (`Neon Postgres`):** Identical REST JSON endpoints (`GET/POST /api/playlists`, `POST /api/playlists/:id/like`) work from **macOS, Windows, Linux, iOS, and Android** using the exact same anonymous per-device `voter_id` (stored in Keychain on iOS, Keystore on Android, `~/.config/unison` on desktop).
- **Zero Accounts Required:** Instant room join via 5-digit code **or QR Code scan** (mobile camera scans the host's sidebar QR code to join in 1 tap!).
- **Privacy Guarantee:** Unison never accesses the microphone on any OS.

---

## 9. iOS App Architecture Decision (Next Step)

Before writing a single line of iOS code, pick the UI shell strategy:

| Aspect | **Option A: Native SwiftUI + `unison-core` (UniFFI XCFramework)** *(Recommended for iOS)* | **Option B: Tauri v2 Mobile (Shared React UI)** |
|---|---|---|
| **Audio Sync Reliability** | **Best** — direct `AVAudioEngine` / `AVAudioSession` control, zero WebView background suspension | Good, but WebView lifecycle complicates interruptions & background audio |
| **Lock Screen / Dynamic Island / Control Center** | **Native** (`MPNowPlayingInfoCenter`, `MPRemoteCommandCenter`, Live Activity ready) | Requires writing Swift plugins anyway |
| **Battery & Memory** | Very low (`~25–45 MB` RAM, 60/120 fps ProMotion Canvas) | Higher (WKWebView overhead) |
| **Code Reuse** | **100% Rust engine** (`protocol`, `sync`, `audio`, `network`, `engine`) reused via UniFFI | 100% Rust engine + most React UI reused |
| **UI Consistency** | Rebuild Unison's pure-black wireframe UI natively in SwiftUI (~6 focused views) | Reuses existing React components with mobile responsive layout |
| **App Store Readiness** | **Cleanest path** to Apple review (native media controls, crisp Haptics, Camera QR scanner) | Extra WebView review scrutiny |

> [!NOTE]
> **Recommended Hybrid Choice:** Build **`crates/unison-core`** once with **UniFFI** bindings, then ship **Native SwiftUI on iOS** (and later **Jetpack Compose on Android**) — keeping **React + Tauri v2** on Desktop (`macOS`, `Windows`, `Linux`). That gives every platform native background audio, rock-solid lock-screen controls, tiny memory footprint, and **one single battle-tested Rust sync engine** underneath all 5 OSes.

---

## 10. Phased Cross-Platform Execution Roadmap

| Phase | Target | Key Deliverables | Touches Approved macOS? |
|---|---|---|---|
| **Phase 3 (Done)** | **macOS `v0.2.0`** | Approved, shipped as `Unison.dmg`, live WSS relay + Neon Postgres | **Frozen & Approved** |
| **Phase 4A** | **Shared Core (`crates/unison-core`)** | Extract thin UniFFI facade over `engine`/`network`/`sync`/`protocol`/`discovery`, bundle static `libopus` for iOS, add `Opus` codec negotiation + `BackgroundLifecycle` trait | **No** |
| **Phase 4B** | **iOS App (iPhone & iPad)** | Install `aarch64-apple-ios` & `aarch64-apple-ios-sim` targets; build `Info.plist` (`UIBackgroundModes: audio`, `NSLocalNetworkUsageDescription`, `NSBonjourServices`), SwiftUI wireframe UI matching Unison, QR code scanner, Lock Screen controls, 60 fps Metal/Canvas visualizers, real **iPhone ↔ MacBook** sync test | **No** |
| **Phase 5** | **Windows 10/11 & Linux** | Real-hardware audio tests (WASAPI + VB-CABLE on Windows, PipeWire/Pulse on Linux), SMTC & MPRIS Now Playing providers, signed installers | **No** |
| **Phase 6** | **Android** | Kotlin/Compose app reusing `crates/unison-core` (NDK + static `libopus`), `AAudio`/`Oboe` playout, Foreground Service, Android 10+ `AudioPlaybackCapture` hosting, `NsdManager` + `MulticastLock`, QR scanner | **No** |

---

## 11. Immediate Checklist to Start iOS Development

Already present on this Mac:
- **Xcode 27.3** (`Build 27C47`) installed and ready
- **iOS app icon set** already generated at `src-tauri/icons/ios/` (`AppIcon-20x20` through `AppIcon-512@2x`)
- **Pure-Rust E2E encryption, protocol `v3`, relay, and Community API** already live

One-time toolchain additions needed when you say **Go** on Phase 4A/4B:
```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
# (plus compiling/bundling libopus.xcframework for iOS arm64 + simulator)
```

### Decision Needed Before Writing Any iOS Code
1. **iOS UI approach:** Do you want **Option A (Native SwiftUI + `unison-core` XCFramework)** *(recommended for best background audio, Lock Screen controls & App Store quality)* or **Option B (Tauri v2 Mobile reusing React UI)**?
2. **iOS v1 scope:** Listener + Remote Control + Unified Queue + Community + QR Join first *(fastest to test iPhone ↔ MacBook in sync)*, and add Local-File / ReplayKit hosting right after?
