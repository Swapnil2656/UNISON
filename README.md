# SyncSpeaker

**Synchronous distributed audio player**

SyncSpeaker turns multiple computers on the same local network into synchronized speakers. All connected devices play the same audio at the same physical time — like Sonos, but using your existing computers. One computer shares its sound and shows a code; the others type the code to join.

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

Both computers now play the host's sound together. More computers can join with the same code.

Prefer to pick the code yourself? Type it next to **Start hosting**, then type the same code on the other computer.

### Sharing everything the host plays

macOS has no built-in way for an app to hear the system's own sound, so the host needs a loopback audio driver. The free [BlackHole](https://github.com/ExistentialAudio/BlackHole) (2ch) works:

1. Install BlackHole 2ch on the host.
2. Press **Start hosting**. **Sound to share** is BlackHole 2ch and **Play here through** is your speakers (both are picked automatically).
3. On the hosting screen, press **Share this computer's sound**.

That button points the Mac's sound output at BlackHole for you, so there is no need to open System Settings. It is switched back when you stop hosting or quit the app, or straight away with **Switch back** on the same screen. If the app is force-quit or crashes while sharing, the output stays on BlackHole and the Mac seems silent: set it back in **System Settings › Sound › Output**.

The host then hears its own sound through SyncSpeaker, half a second late, exactly in step with the other computers. Do not use a Multi-Output Device that includes the speakers: the host would play everything twice, once immediately and once in sync.

The joining computer needs nothing installed besides SyncSpeaker.

### If the code is not found

- Check that both computers are on the same network and that the host screen still shows the code.
- On the host, allow SyncSpeaker to accept incoming connections if macOS asks.
- Some networks (guest Wi-Fi, some campuses and offices) stop devices from finding each other. The host screen shows a fallback such as `48213@192.168.1.20`; type that whole thing on the other computer.
- Not on the same network at all? On the host, open **Sound source and options** and tick **Let computers on other networks join too** before hosting. The audio then travels through the public relay `bore.pub`: expect lower reliability, and note that the stream is not encrypted.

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

| Platform | Status |
|----------|--------|
| macOS (Apple Silicon) | 🔨 In Development |
| macOS (Intel) | Planned |
| Windows | Planned |
| Linux | Planned |

## Prerequisites

- **Rust** (latest stable)
- **Node.js** >= 20
- **Xcode Command Line Tools** (macOS)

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

- macOS only (Windows/Linux planned)
- System audio capture on the host needs a loopback driver (BlackHole)
- Uncompressed audio (about 3 Mbit/s per client); Opus planned
- Audio is not encrypted, and the session code is a convenience, not a password: anyone on the same network who learns it can listen
- A client does not reconnect by itself if the host restarts
- Sound hardware latency is not measured; use the timing slider when devices differ
- WAV file playback is implemented in the audio crate but not exposed in the app

## Development Roadmap

| Phase | Milestone | Status |
|-------|-----------|--------|
| 1 | Two-Mac playback (live capture) | 🔨 needs a two-machine listening test |
| 2 | Multiple clients | ✅ |
| 3 | Clock synchronization | ✅ |
| 4 | Timestamped playback | ✅ |
| 5 | Buffering | ✅ |
| 6 | Drift correction | ✅ (rate-locked player) |
| 7 | mDNS discovery (by session code) | ✅ |
| 8 | Tauri + React UI | 🔨 |
| 9 | Opus compression | ⬜ |
| 10 | Windows support | ⬜ |
| 11 | Linux support | ⬜ |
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
