# SyncSpeaker

**Synchronous distributed audio player**

SyncSpeaker turns multiple computers on the same local network — Macs, Windows PCs and Linux machines — into synchronized speakers. All connected devices play the same audio at the same physical time — like Sonos, but using your existing computers. One computer shares its sound and shows a code; the others type the code to join.

```
                 HOST
              MacBook Air
                  │
          ┌───────┼────────┐
          │       │        │
          ▼       ▼        ▼
       MacBook  MacBook  Windows PC
          │       │        │
          ▼       ▼        ▼
       Speaker Speaker Speaker
```

## Quick Start

1. Open SyncSpeaker on both computers, connected to the same Wi-Fi or Ethernet network.
2. On the computer whose sound you want to share, press **Start hosting**. It shows a five-digit **session code**.
3. On the other computer, type that code under **Play on this computer** and press **Join**.

Both computers now play the host's sound together. Any number of further computers can join with the same code, at any time, and leave without disturbing the rest.

Prefer to pick the code yourself? Type it next to **Start hosting**, then type the same code on the other computer.

### Sharing everything the host plays

SyncSpeaker shares only what the host computer plays. It never records the microphone, and it will refuse to host rather than fall back to one.

**macOS 14.2 or later:** nothing to install. With no BlackHole present, SyncSpeaker captures everything the Mac plays itself ("Everything this computer plays" under **Sound to share**). While hosting, the Mac's normal sound is muted and you hear SyncSpeaker's copy, in step with the other computers; it comes back as soon as you stop hosting or quit. The first time, macOS asks to let SyncSpeaker record system audio. If no sound arrives, allow it in **System Settings › Privacy & Security › Screen & System Audio Recording**. When running SyncSpeaker with `npm run tauri dev`, the permission belongs to the terminal app it was started from, so allow that app instead.

**With BlackHole installed (any macOS version):** SyncSpeaker uses it by default, because it is the longer-proven route. Install the free [BlackHole](https://github.com/ExistentialAudio/BlackHole) (2ch), press **Start hosting**, then press **Share this computer's sound** on the hosting screen. That points the Mac's sound output at BlackHole, and switches it back when you stop hosting or quit. If the app is force-quit or crashes while sharing, the output stays on BlackHole and the Mac seems silent: set it back in **System Settings › Sound › Output**.

Either way, the host hears its own sound through SyncSpeaker half a second late, in step with the other computers. Do not use a Multi-Output Device that includes the speakers: the host would play everything twice.

The joining computers need nothing installed besides SyncSpeaker.

### If the code is not found

The code alone should be enough. SyncSpeaker first asks the network who has the code; if nothing answers within about a second (many routers and firewalls drop that kind of question), it tries the code at the nearest 254 addresses on your local network instead.

If you type the code with an address (`48213@192.168.1.20`) and nothing answers there, SyncSpeaker looks for the code instead. The host's address changes whenever it joins another network, so an address that worked yesterday may not work today; the code still does.

If it still does not connect, the error says which of these it is:

- **"No session with code … was found":** check that both computers are on the same network and the host screen still shows that code.
- **"Found … but could not connect to it":** the computers can see each other but not connect. Either the host's firewall is blocking SyncSpeaker (allow it to accept incoming connections), or the network keeps devices apart, which is common on office, campus and hostel Wi‑Fi. For the latter, use the internet relay (below).
- **On a Mac,** allow SyncSpeaker when macOS asks to find devices on your local network. If it was declined, turn it on in **System Settings › Privacy & Security › Local Network**.

**Different networks, or a network that keeps devices apart:** on the host, open **Sound source and options** and tick **Let computers on other networks join too** before hosting, then join with the code it shows. The audio then travels through the public relay `bore.pub`: expect lower reliability, and note that the stream is not encrypted.

### If the two computers sound like an echo

The joining computer has a **Fine-tune timing** slider. Slide it until the two blend into one sound. This is needed when one side plays through something that adds its own delay, such as Bluetooth speakers or a TV.

## How It Works

1. The **Host** captures audio and cuts it into 20 ms chunks.
2. Each chunk is stamped with the moment it must be heard: 500 ms after capture, on the host's clock.
3. Chunks are streamed to all connected **Clients**.
4. Each client continuously measures the difference between its clock and the host's using a four-timestamp exchange (similar to NTP).
5. Received chunks wait in a **jitter buffer**.
6. Every device, the host included, plays each chunk when its timestamp comes due on its own clock.
7. Each player makes tiny speed adjustments to stay locked to that schedule despite sound cards running at slightly different rates.

**Important:** SyncSpeaker does NOT simply play audio when packets arrive. It schedules playback based on timestamps, compensating for network latency, jitter, and clock drift.

## Architecture

```
┌─────────────────────────────────────────┐
│                  Tauri App              │
│  ┌─────────────┐  ┌──────────────────┐  │
│  │  React UI   │  │   Rust Core      │  │
│  │  (Frontend) │◄►│   (Backend)      │  │
│  │             │  │                  │  │
│  │  - Controls │  │  - Audio Engine  │  │
│  │  - Devices  │  │  - Network       │  │
│  │  - Status   │  │  - Clock Sync    │  │
│  │  - Diag.    │  │  - Protocol      │  │
│  └─────────────┘  │  - Discovery     │  │
│                   └──────────────────┘  │
└─────────────────────────────────────────┘
```

## Current Status

Live audio from one Mac plays in sync on other Macs, paired by session code. Tested on a single Mac against simulated second computers (see Testing); not yet measured between two physical machines.

## Supported Platforms

| Platform | Join as a speaker | Host (share its sound) | Status |
|----------|-------------------|------------------------|--------|
| macOS | Yes | Yes: built in on macOS 14.2+, or with BlackHole | Used daily; two Macs tested together |
| Windows 10/11 | Yes | Yes, with VB-CABLE; set the output by hand | Builds and passes tests in CI; not yet run on a real PC |
| Linux | Yes | Yes, with a null sink; set the output by hand | Builds and passes tests in CI; not yet run on a real machine |

Any mix works in one session: a Mac can host for Windows and Linux speakers, and the other way round. Every computer must run the same version of SyncSpeaker.

### Hosting on Windows

1. Install the free [VB-CABLE](https://vb-audio.com/Cable/) driver.
2. In **Settings › System › Sound**, choose **CABLE Input** as the output device.
3. In SyncSpeaker, **Sound to share** is **CABLE Output** and **Play here through** is your speakers, then press **Start hosting**.
4. Allow SyncSpeaker through Windows Firewall when asked, or other computers cannot join.

### Hosting on Linux

With PulseAudio or PipeWire, create a virtual output and make it the default:

```bash
pactl load-module module-null-sink sink_name=syncspeaker sink_properties=device.description=SyncSpeaker
pactl set-default-sink syncspeaker
```

Start hosting, then in `pavucontrol` (Recording tab) set SyncSpeaker's input to **Monitor of SyncSpeaker**, and (Playback tab) set SyncSpeaker's output to your real speakers.

## Prerequisites

- **Rust** (latest stable)
- **Node.js** >= 20
- **macOS:** Xcode Command Line Tools
- **Windows:** Microsoft C++ Build Tools and WebView2 (preinstalled on Windows 11)
- **Linux (Debian/Ubuntu):** `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libxdo-dev libssl-dev build-essential`

Ready-made installers for all three systems can be built on GitHub: open the repository's **Actions** tab, choose **Installers**, and press **Run workflow**. They are not code-signed, so each system asks for confirmation the first time the app is opened.

## Installation

```bash
# Clone the repository
git clone https://github.com/Swapnil2656/syncspeaker.git
cd syncspeaker

# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev
```

## Testing

```bash
# Unit and integration tests, including a host and a client with mismatched clocks
cargo test --workspace

# Tests that use this machine's network and audio devices (they play only silence)
cargo test -p syncspeaker-discovery -- --ignored
cargo test -p syncspeaker-desktop -- --ignored --test-threads=1 --skip internet_option
# (one of these switches the Mac's sound output to BlackHole for a moment and puts it back)
```

To check discovery between two real computers without the app:

```bash
# on one computer
cargo run -p syncspeaker-discovery --example advertise -- 48213 60
# on the other
cargo run -p syncspeaker-discovery --example find -- 48213
```

## Current Limitations

- Windows and Linux builds are verified by automated build and tests only, not yet on real machines
- Hosting on Windows and Linux needs a loopback device (VB-CABLE, or a null sink); macOS 14.2+ needs nothing
- The built-in macOS capture has not yet been heard end to end: on the development machine the system-audio permission was not granted
- Uncompressed audio (about 3 Mbit/s per joined computer); Opus planned
- Audio is not encrypted, and the session code is a convenience, not a password: anyone on the same network who learns it can listen
- A client does not reconnect by itself if the host restarts
- Sound hardware latency is not measured; use the timing slider when devices differ
- WAV file playback is implemented in the audio crate but not exposed in the app

## Development Roadmap

| Phase | Milestone | Status |
|-------|-----------|--------|
| 1 | Two-Mac playback (live capture) | ✅ |
| 2 | Multiple clients | ✅ |
| 3 | Clock synchronization | ✅ |
| 4 | Timestamped playback | ✅ |
| 5 | Buffering | ✅ |
| 6 | Drift correction | ✅ (rate-locked player) |
| 7 | mDNS discovery (by session code) | ✅ |
| 8 | Tauri + React UI | 🔨 |
| 9 | Opus compression | ⬜ |
| 10 | Windows support | 🔨 builds and tests in CI; needs a run on a real PC |
| 11 | Linux support | 🔨 builds and tests in CI; needs a run on a real machine |
| 12 | Multimedia timeline | ⬜ |

## Synchronization Approach

SyncSpeaker uses a four-timestamp clock synchronization protocol:

```
Client sends at T1
Host receives at T2
Host responds at T3
Client receives at T4

RTT    = (T4 - T1) - (T3 - T2)
Offset = ((T2 - T1) + (T3 - T4)) / 2
```

The offset is the host's clock minus the client's, so a chunk stamped `T` by the host is due at `T - Offset` on the client.

Multiple measurements are taken and filtered to reject outliers caused by network jitter. The smoothed offset estimate is used to map host timestamps to local playback times.

Drift correction is applied continuously by adjusting the playback rate by up to ±1% to keep a fixed amount of audio queued.

## License

MIT
