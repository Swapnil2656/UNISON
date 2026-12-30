<div align="center">

<img src="docs/assets/unison-banner.svg" alt="UNISON — Synchronized Multi-Speaker Audio" width="100%" />

<br />

[![Version](https://img.shields.io/badge/VERSION-0.2.0-000000?style=flat-square&labelColor=000000&color=22e58b)](Unison.dmg)
[![Platform](https://img.shields.io/badge/MACOS-ARM64%20(14.2%2B%20NO%20DRIVER)-000000?style=flat-square&labelColor=000000&color=b8ff00)](Unison.dmg)
[![Engine](https://img.shields.io/badge/ENGINE-RUST%20%2B%20TAURI%20V2-000000?style=flat-square&labelColor=000000&color=262626)](Cargo.toml)
[![Relay](https://img.shields.io/badge/RELAY-WSS%20%2B%20NEON%20POSTGRES-000000?style=flat-square&labelColor=000000&color=22e58b)](https://syncspeaker-relay.onrender.com/api/playlists)
[![License](https://img.shields.io/badge/LICENSE-MIT-000000?style=flat-square&labelColor=000000&color=404040)](LICENSE)

<br />

**Turn multiple laptops and computers into one tightly synchronized speaker system.**  
*Zero virtual audio drivers required on macOS 14.2+ · LAN + Encrypted Internet Relay · Unified Cross-Platform Queue · Live 60 fps FFT Visualizers · Community Playlists*

<br />

### [`⬇ DOWNLOAD UNISON.DMG (4.8 MB · MACOS APPLE SILICON)`](https://github.com/Swapnil2656/SyncSpeaker/raw/main/Unison.dmg)

*Direct repo download: [`Unison.dmg`](Unison.dmg) · Installed bundle size: `10.24 MiB`*

</div>

---

## `00 // OVERVIEW`

**Unison** *(formerly SyncSpeaker)* turns any group of computers into a single, physically aligned speaker system — like Sonos, using the machines you already own. One computer hosts and broadcasts its audio with a **5-digit room code**; every other computer enters that code to lock onto the exact same clock and play in step.

It works over **local Wi-Fi / Ethernet** for lowest latency, and seamlessly over the built-in **HTTPS/WSS Internet Relay** (`wss://syncspeaker-relay.onrender.com`) when devices are on different networks or on campus/hostel/corporate Wi-Fi that isolates clients.

```text
                             ┌────────────────────────────┐
                             │       HOST COMPUTER        │
                             │  Spotify / Music / YT /    │
                             │  Browser / VLC / File      │
                             └─────────────┬──────────────┘
                                           │
                      ┌────────────────────┴────────────────────┐
                      │         ENCRYPTED AUDIO STREAM          │
                      │    20 ms frames · NTP-style clock sync  │
                      │        LAN (TCP)  or  WSS Relay         │
                      └──────┬─────────────┬─────────────┬──────┘
                             │             │             │
                             ▼             ▼             ▼
                       ┌──────────┐  ┌──────────┐  ┌──────────┐
                       │ MacBook  │  │ MacBook  │  │ Desktop  │
                       │ Speaker  │  │ Speaker  │  │ Speaker  │
                       └──────────┘  └──────────┘  └──────────┘
                         t = T₀         t = T₀        t = T₀
```

---

## `01 // QUICK START — INSTALL FROM DMG`

The compiled macOS Apple Silicon (`arm64`) disk image is included right inside this repository at [`Unison.dmg`](Unison.dmg).

### Step 1 · Download & Install
1. Click **[Download `Unison.dmg`](https://github.com/Swapnil2656/SyncSpeaker/raw/main/Unison.dmg)** (or locate `Unison.dmg` in the repo root after cloning).
2. Double-click `Unison.dmg` to mount it.
3. Drag **`Unison.app`** into the **`Applications`** folder shortcut inside the window.
4. Eject the mounted `Unison` volume.

### Step 2 · First Launch on macOS *(ad-hoc signed build)*
Because this build is not yet Apple-notarized, macOS Gatekeeper asks for confirmation the first time:
- **Right-click** `Unison.app` in Applications → **Open** → **Open**
- *(or go to **System Settings › Privacy & Security** → scroll down → click **Open Anyway**)*
- Or via Terminal:
  ```bash
  xattr -dr com.apple.quarantine /Applications/Unison.app
  open -a /Applications/Unison.app
  ```

### Step 3 · Grant macOS Permissions *(Host Only)*
When prompted the first time you host or view live system visualizers:

| Permission | Where to Enable | Why Unison Needs It |
|---|---|---|
| **Screen & System Audio Recording** | System Settings › Privacy & Security › Screen & System Audio Recording | Captures everything the Mac plays natively on macOS 14.2+ **with zero BlackHole or virtual drivers** |
| **Local Network** | System Settings › Privacy & Security › Local Network | Discovers nearby rooms automatically via mDNS on the same Wi-Fi |
| **Automation** *(optional)* | System Settings › Privacy & Security › Automation | Reads track titles/artwork and lets Unison control Spotify, Apple Music, VLC, QuickTime, or browser tabs |

> [!NOTE]
> **Unison never records your microphone.** It refuses to host rather than fall back to a microphone input. Listening computers need zero audio permissions and zero extra drivers.

### Step 4 · Start a Room
1. **On the Host:** Open Unison → stay on **Home** → choose **Everything this computer plays** (or a local audio file) → press **Start Sharing**. Copy the **5-digit room code** (or click the QR code icon in the sidebar).
2. **On every Listener:** Open Unison → enter the **5-digit room code** under **Join a Room** (or click a room under **Rooms Near You**) → press **Join Room**.
3. Both computers lock onto the same timeline and play together in sync.

---

## `02 // COMPLETE FEATURE BREAKDOWN`

### Navigation & Wireframe Workspace

Unison uses a **pure-black `#000000` sharp wireframe interface** with a **collapsible hover sidebar** (`64px` icon rail → expands to `220px` on hover while cleanly shifting content), translucent glass panels over live visualizers, and keyboard shortcuts:

| View | Shortcut | What It Does |
|---|---|---|
| **Home / Live Room / Listening** | `⌘1` / `Ctrl+1` | Host a room, join by 5-digit code, scan LAN, manage connected speakers, or view live sync metrics |
| **Sound** | `⌘2` / `Ctrl+2` | Unified Sound Deck: master 10-band EQ, presets, live 32-band spectrum analyzer, per-speaker matrix, balance, phase, delay, and Auto-Align |
| **Queue** | `⌘3` / `Ctrl+3` | Collaborative cross-platform track queue mixing Spotify, Apple Music, YouTube Music, and shared audio files |
| **Community** | `⌘4` / `Ctrl+4` | Discover, preview, load, upload, and favourite playlists backed by Neon Postgres (plus local **Saved** playlists) |
| **Health** | `⌘5` / `Ctrl+5` | Deep diagnostics: clock offset, round-trip time, drift rate, jitter buffer fill, packet counts, and late drops |
| **Return to Home** | `Esc` | Closes modals or returns to the main screen |
| **Play / Pause** | `Space` | Toggles playback (outside text inputs) |

---

### `A` · Universal System Audio & Now Playing Detection

Play **literally anything** on the host and Unison captures the audio, detects what is playing, and displays the banner on **both the host and every listening laptop**:

| Priority | Source | What Displays on Host & Listeners | Remote Controls |
|---|---|---|---|
| **1** | **Local Audio File** (`WAV`, `MP3`, `FLAC`, `OGG`, `M4A`, `AAC`) | Filename, live play/pause, exact position & duration | Play/Pause, Seek, Next/Prev (via queue) |
| **2** | **In-App YouTube Player** | Video title, YouTube thumbnail, exact progress & duration | Play/Pause, Seek, Next/Prev (via queue) |
| **3** | **Spotify Desktop** | Track title, artist, album artwork (`scdn.co`), progress | Play/Pause, Seek, Next/Prev (or queue) |
| **4** | **Apple Music (`Music.app`)** | Track title, artist, album artwork (`mzstatic.com`), progress | Play/Pause, Seek, Next/Prev (or queue) |
| **5** | **VLC & QuickTime Player** | Media filename, progress & duration | Play/Pause, Seek, Next/Prev (VLC) |
| **6** | **Browsers** *(Chrome, Brave, Edge, Arc, Safari)* | Active or background tab title for YouTube, YouTube Music, SoundCloud, Spotify Web, Apple Music Web + **YouTube thumbnail artwork** | Safe read-only banner (won't misfire paused Spotify) |
| **7** | **Universal Fallback** *(Zen, Firefox, Discord, Games, Zoom, etc.)* | **`Live System Audio`** + host computer name while audio is flowing | Live visualizers stay active automatically |

> [!TIP]
> **Listener isolation:** When joined to a room, listening laptops **never** fall back to their own paused local Spotify or Apple Music — they always reflect the host's live stream, artwork, and playback state.

---

### `B` · Remote Playback Controls *(Host & Listeners)*

Any joined **listening computer** can directly control the host's playback right from the bottom player bar or the Sound Deck:
- **Play / Pause**
- **Previous / Next Track** (automatically follows Unison's unified queue when non-empty)
- **Seek / Scrub** (when duration is available)

Commands travel inside the existing encrypted host↔client channel (`MessageType::RemoteControl = 0x4A`), so remote controls work over both **LAN** and the **WSS Internet Relay**.

---

### `C` · Live 60 fps FFT Visualizers & Dynamic Album Glow

Unison ships with **three synchronized, delay-aligned visualizers** driven by a real **32-band logarithmic FFT** — with zero BlackHole needed and zero extra Screen Recording permission on listening Macs:

1. **Universal Ribbon Visualizer** (`HeroGraffiti`) — Continuous acid-lime → emerald vector wave strands running across the background of every screen.
   - *Music OFF:* rests cleanly in the rounded-U **Unison** wave logo profile.
   - *Music ON:* morphs smoothly into full-width ribbons driven by live bass, mid, and high frequency energy.
2. **Bottom Player Spectrum Bar** (`PlayerVisualizer`) — 54 rounded-pill FFT spectrum bars inside the global `96px` transport bar, latency-aligned to the moment audio actually leaves the speakers.
3. **Ambient Bottom Glow** (`AmbientBottomGlow`) — Full-width bottom-to-half-screen radial glow that dynamically crossfades to match the **dominant color of the playing track's album artwork** and pulses with the beat.

On **listening computers**, the 32-band FFT is computed locally inside `ClientPipeline` from the decoded incoming stream — **zero extra network bandwidth** and **zero permissions required**.

---

### `D` · Unified Cross-Platform Queue

Mix tracks from **Spotify**, **Apple Music**, **YouTube Music**, and **uploaded local audio files** in a single ordered queue:

- **Search & live suggestions** directly inside the Add Track modal — no link pasting required.
- **Guest-to-host queuing:** Any listener can add tracks straight to the host's room queue (`QueueAddMusic = 0x48`).
- **Silent playback focus protection:** Spotify and Apple Music play without stealing window focus away from Unison (`restore_focus_if_stolen`).
- **Smart cross-platform fallback:** Non-library Apple Music tracks automatically fall back to connected Spotify or the embedded YouTube player so songs keep playing seamlessly.
- **Embedded YouTube loopback proxy:** Runs locally on `http://127.0.0.1:43822/player` with proper referrer headers to eliminate YouTube Error 153 inside WebViews.
- **Automatic queue advance:** Monitors track endings before Spotify/Apple Music roll into their own native queues, advancing to the exact next song in **Unison's** queue.

---

### `E` · Sound Deck, 10-Band EQ & Speaker Matrix

Combined under **Sound** (`⌘2`):
- **Master 10-Band Equalizer** with smooth presets and a real-time 32-band spectrum analyzer pinned at the bottom.
- **Per-Speaker Matrix (Host):**
  - Channel routing: `Stereo`, `Left`, `Right`, or `Mono`
  - Individual speaker volume, balance, phase invert, mute, and solo
  - **Distance / hardware delay slider** (up to max speaker delay)
  - **Test Tone** (`440 Hz`, 1.5 s) to identify any speaker in the room
  - **Auto-Align:** automatically delays every speaker to match the slowest device (e.g., Bluetooth speakers)
  - Per-speaker settings remembered automatically by device name
- **Fine-Tune Timing Slider (Listener):** Slide `-250 ms` *(earlier)* to `+250 ms` *(later)* to eliminate echo when using Bluetooth speakers, soundbars, or TVs. Double-click to reset.

---

### `F` · Saved Playlists & Community Discovery

No user accounts required — simple, private, and instant:

- **Save any queue** as a local playlist (`~/.config/unison/playlists.json`, `0600` permissions) to replay anytime.
- **Upload to Community** so other Unison users can discover and load your playlists straight into their queue.
- **Discover / Saved / Favourites tabs:** Browse community playlists, filter by your **Favourites**, and toggle **Favourite / Unfavourite** on any playlist (enforced per anonymous device ID stored at `~/.config/unison/voter_id`, backed by Neon Postgres `community_playlist_likes`).
- **Live Backend:** [`https://syncspeaker-relay.onrender.com/api/playlists`](https://syncspeaker-relay.onrender.com/api/playlists) (Rust relay + Neon Free Postgres — stores only lightweight JSON metadata/URIs, never audio files or images).

---

### `G` · Optional Music Platform Integrations

Unison works out of the box with zero API keys (system capture, local files, Apple Music library search, public iTunes suggestions, link resolution). For full 1-click search & auto-play across platforms:

| Platform | Setup | Notes |
|---|---|---|
| **Spotify** | Free OAuth PKCE Client ID from the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) — paste once in Unison settings | Full-track search & in-app playback control without leaving Unison |
| **Apple Music** | Zero API keys needed | Reads your local `Music.app` library + public iTunes Search API; smart fallback to Spotify/YouTube for non-library tracks |
| **YouTube Music** | Optional YouTube Data API v3 key (Google Cloud Console) | Enables live search + embedded in-app playback via loopback proxy (`127.0.0.1:43822`) |

---

## `03 // NETWORKING, SYNC & SECURITY`

### Four-Timestamp Clock Synchronization

Unison does **not** play audio the instant packets arrive. Every frame is timestamped `500 ms` ahead on the host clock and scheduled to play at the exact physical moment on every device:

```text
Client sends sync ping   ──► T₁
Host receives ping       ──► T₂
Host sends response      ──► T₃
Client receives response ──► T₄

Round-Trip Time (RTT) = (T₄ - T₁) - (T₃ - T₂)
Clock Offset          = ((T₂ - T₁) + (T₃ - T₄)) / 2
Scheduled Local Time  = HostTimestamp - ClockOffset
```

- Outliers from Wi-Fi jitter are filtered continuously.
- **Drift compensation** gently resamples playback rate (up to ±1%) so devices whose sound card crystals run slightly fast or slow stay locked together indefinitely.
- Real-world two-Mac test over the WSS Internet Relay achieved **`-19.30 ms` offset**, **`295 ms` RTT**, and **`0` late drops across `12,701` packets**.

### Connection Modes

| Mode | When to Use | Transport | Security |
|---|---|---|---|
| **LAN Direct** | Same Wi-Fi / Ethernet network | mDNS discovery + subnet scan + TCP | End-to-end encrypted room session |
| **Built-in WSS Relay** | Different networks, hotspot, campus/hostel/corporate Wi-Fi | `wss://syncspeaker-relay.onrender.com` (port 443) | TLS (HTTPS/WSS) + end-to-end encrypted payload |
| **Custom Relay Server** | Self-hosted relay | Configurable under **Join a Room › Custom Relay Server** | TLS + end-to-end encrypted payload |

> [!IMPORTANT]
> The built-in relay runs on Render's free tier, which may spin down after 15 minutes of inactivity. The very first connection after idle can take ~30–60 seconds to wake up.

---

## `04 // PLATFORM SUPPORT`

| Platform | Join as Speaker | Host (Zero Extra Installs) | Host in Exact Sync | Status |
|---|---|---|---|---|
| **macOS 14.2+ (Apple Silicon)** | ✅ Yes | ✅ Yes (`SystemAudioTap`) | ✅ Yes | **Daily-driven · Tested end-to-end on two Macs · `Unison.dmg` included** |
| **macOS 11 – 14.1** | ✅ Yes | With BlackHole 2ch | With BlackHole 2ch | Builds cleanly |
| **Windows 10 / 11** | ✅ Yes | ✅ Yes *(host plays ~0.5 s early)* | With VB-CABLE | Builds & passes CI *(hardware verification pending)* |
| **Linux (PulseAudio / PipeWire)** | ✅ Yes | ✅ Yes | ✅ Yes | Builds & passes CI *(hardware verification pending)* |

---

## `05 // TROUBLESHOOTING`

| Symptom | Cause & Fix |
|---|---|
| **"Screen & System Audio Recording" silent on host** | Enable **Unison** in **System Settings › Privacy & Security › Screen & System Audio Recording**, then restart Unison. (When running via `npm run tauri dev`, enable your terminal app instead.) |
| **Mac says Unison is "damaged" or unverified** | Ad-hoc signed build. Run `xattr -dr com.apple.quarantine /Applications/Unison.app` or click **Open Anyway** in **Privacy & Security**. |
| **Two speakers sound like an echo** | Use the listener's **Fine-Tune Timing** slider (`-250 ms` to `+250 ms`), or on the host click **Auto-Align** inside **Sound** (`⌘2`). |
| **"No session with code … was found"** | Ensure both devices are on the same Wi-Fi, allow **Local Network** permission on macOS, or switch to the built-in WSS relay when on isolated/campus Wi-Fi. |
| **First WSS relay connection is slow** | Render Free Tier cold start (~30–60 s). Wait once and subsequent connections are instant. |
| **Listener shows `Live System Audio` instead of song title** | The host is playing from an app without AppleScript metadata (e.g., Zen, Firefox, Discord, games). Audio and visualizers still run in full sync. |
| **Browser tab title isn't picked up on host** | Check **System Settings › Privacy & Security › Automation** and allow Unison to read the browser you are using (Chrome, Brave, Edge, Arc, or Safari). |
| **Spotify / Apple Music won't respond to controls** | Allow Unison under **System Settings › Privacy & Security › Automation** for **Spotify** and/or **Music**. |

---

## `06 // ARCHITECTURE & REPOSITORY LAYOUT`

```text
SyncSpeaker/
├── Unison.dmg                      # Pre-built macOS arm64 disk image (4.8 MB)
├── Cargo.toml                      # Rust workspace manifest (v0.2.0)
├── apps/desktop/                   # React + TypeScript + Vite + Tailwind wireframe UI
│   └── src/
│       ├── components/
│       │   ├── HeroGraffiti.tsx        # Universal 60 fps ribbon wave / Unison mark
│       │   ├── PlayerBar.tsx           # Global 96px bar + 54-bar FFT spectrum
│       │   ├── AmbientBottomGlow.tsx   # Artwork-matched beat-reactive glow
│       │   ├── DjModeView.tsx          # Unified Sound Deck, EQ & Speaker Matrix
│       │   ├── QueueView.tsx           # Cross-platform collaborative queue
│       │   ├── CommunityView.tsx       # Discover / Saved / Favourites playlists
│       │   ├── YouTubePlayerHost.tsx   # Embedded YT player via loopback proxy
│       │   └── Sidebar.tsx             # Collapsible hover wireframe rail
│       ├── lib/                        # audioLevels ring buffer, artworkColor, API
│       └── store/useAppStore.ts        # Global Zustand state & Tauri event bindings
├── src-tauri/                      # Tauri v2 desktop shell & macOS integrations
│   └── src/
│       ├── commands.rs                 # Session lifecycle (Host / Client / Relay)
│       ├── controls.rs                 # Audio events, NowPlaying broadcast, 60 fps FFT
│       ├── music_apps.rs               # Spotify, Music, VLC, QuickTime, Browser & fallback
│       ├── queue.rs                    # Collaborative queue & RemoteControl routing
│       ├── spotify.rs                  # Spotify OAuth PKCE search/auth
│       ├── youtube.rs                  # YouTube Data API v3 search
│       ├── yt_embed.rs                 # Local HTTP proxy (127.0.0.1:43822/player)
│       └── playlists.rs                # Local saved playlists & anonymous voter ID
├── crates/
│   ├── protocol/                   # Binary wire protocol (NowPlaying 0x49, RemoteControl 0x4A, QueueAddMusic 0x48)
│   ├── audio/                      # Capture (SystemAudioTap / cpal), DSP, 10-band EQ, Opus codec
│   ├── sync/                       # Four-timestamp NTP clock filter & drift estimator
│   ├── network/                    # Encrypted TCP/WSS transport, server & client
│   ├── discovery/                  # mDNS + LAN subnet scanner
│   ├── engine/                     # HostPipeline, ClientPipeline, jitter buffer, 32-band FFT
│   └── relay/                      # WSS relay server + Community API (Neon Postgres)
├── deploy/hf-space/                # Production Render Docker build (synced with crates/relay)
└── docs/                           # Architecture, protocol, sync & SVG assets
```

### Deep-Dive Docs
- [`docs/architecture.md`](docs/architecture.md) — System design & threading model
- [`docs/audio-pipeline.md`](docs/audio-pipeline.md) — Capture, DSP, EQ, and playout timing
- [`docs/protocol.md`](docs/protocol.md) — Wire frame layout & message IDs
- [`docs/synchronization.md`](docs/synchronization.md) — Clock sync math & drift correction
- [`docs/development-roadmap.md`](docs/development-roadmap.md) — Phase plan & upcoming platforms

---

## `07 // BUILD FROM SOURCE`

### Prerequisites
- **Rust** (stable toolchain)
- **Node.js** `>= 20`
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Windows:** Microsoft C++ Build Tools + WebView2
- **Linux (Debian/Ubuntu):**
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libasound2-dev libxdo-dev libssl-dev build-essential
  ```

### Run & Build Commands

```bash
# 1. Clone repository
git clone https://github.com/Swapnil2656/SyncSpeaker.git
cd SyncSpeaker

# 2. Install frontend dependencies
npm install

# 3. Run in development mode
npm run tauri dev

# 4. Run typecheck and Rust tests
npx tsc --noEmit -p apps/desktop/tsconfig.json --noUnusedLocals --noUnusedParameters
cargo test --workspace

# 5. Build production macOS app bundle
npm run tauri build -- --bundles app
```

### Build a Fresh `Unison.dmg` on macOS

```bash
STAGE="$(mktemp -d /tmp/unison-dmg.XXXXXX)"
ditto target/release/bundle/macos/Unison.app "$STAGE/Unison.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "Unison" -srcfolder "$STAGE" -ov -format UDZO -imagekey zlib-level=9 Unison.dmg
rm -rf "$STAGE"
```

### Self-Hosting the Relay + Community API

The relay server lives in [`crates/relay`](crates/relay) (and production Docker build in [`deploy/hf-space`](deploy/hf-space)). It uses pure-Rust TLS (`rustls` + `webpki-roots`) and automatically creates its Postgres tables (`community_playlists`, `community_playlist_likes`) on startup when given a `DATABASE_URL` environment variable (such as a free **Neon Postgres** database — 512 MB stores 100,000+ playlist records).

> [!WARNING]
> Never commit or hardcode `DATABASE_URL` into the desktop app. Set it strictly as an environment variable on your relay host (e.g., Render Dashboard → Environment Variables).

---

## `08 // ROADMAP`

| Phase | Milestone | Status |
|---|---|---|
| **1** | Two-Mac synchronized audio + clock sync + drift correction | ✅ Complete |
| **2** | Zero-driver macOS 14.2+ capture + E2E encryption + Opus + WSS relay | ✅ Complete |
| **3** | Unified queue, 60 fps FFT visualizers, Community playlists, remote controls, universal Now Playing | ✅ Complete |
| **4** | Native hardware testing & packaging for Windows, Linux, iOS, and Android | ⬜ Planned |

---

## `09 // LICENSE`

Released under the [MIT License](LICENSE) © Swapnil Sen.

<div align="center">
<sub><code>UNISON // V0.2.0 // LOCKED IN SYNC</code></sub>
</div>
