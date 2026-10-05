# SyncSpeaker

**Synchronous distributed audio player**

SyncSpeaker turns multiple computers on the same local network into synchronized speakers. All connected devices play the same audio at the same physical time — like Sonos, but using your existing computers.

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

## How It Works

1. The **Host** loads an audio file and splits it into timestamped PCM chunks.
2. Each chunk is tagged with a playback timestamp on the host's master timeline.
3. Chunks are streamed to all connected **Clients** over the local network.
4. Each client continuously synchronizes its clock with the host using a four-timestamp exchange (similar to NTP).
5. Received chunks are placed in a **jitter buffer**.
6. The client's playback scheduler renders each chunk at exactly the right moment based on the synchronized clock.
7. **Drift correction** continuously adjusts playback rate to maintain sub-millisecond synchronization.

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

**Phase 1: Two-Mac WAV Playback** — In Progress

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
cd apps/desktop
npm install

# Run in development mode
cd ../..
cargo tauri dev
```

## Running

### As Host
```bash
# Launch the application and select "Host" mode
# Load a WAV file
# Connected clients will automatically receive and play audio
```

### As Client
```bash
# Launch the application and select "Client" mode
# The app will discover available hosts via mDNS
# Select a host to connect and synchronize
```

## Current Limitations

- WAV files only (Opus codec planned)
- macOS only (Windows/Linux planned)
- LAN only (no WAN/internet streaming)
- No system audio capture yet

## Development Roadmap

| Phase | Milestone | Status |
|-------|-----------|--------|
| 1 | Two-Mac WAV playback | 🔨 |
| 2 | Multiple clients | ⬜ |
| 3 | Clock synchronization | ⬜ |
| 4 | Timestamped playback | ⬜ |
| 5 | Buffering | ⬜ |
| 6 | Drift correction | ⬜ |
| 7 | mDNS discovery | ⬜ |
| 8 | Tauri + React UI | ⬜ |
| 9 | Opus compression | ⬜ |
| 10 | Windows support | ⬜ |
| 11 | Linux support | ⬜ |
| 12 | Multimedia timeline | ⬜ |

## Synchronization Approach

SyncSpeaker uses a four-timestamp clock synchronization protocol:

```
Host sends at T1
Client receives at T2
Client responds at T3
Host receives at T4

RTT    = (T4 - T1) - (T3 - T2)
Offset = ((T2 - T1) + (T3 - T4)) / 2
```

Multiple measurements are taken and filtered to reject outliers caused by network jitter. The smoothed offset estimate is used to map host timestamps to local playback times.

Drift correction is applied continuously by adjusting the playback rate (adding or removing individual samples at 48kHz, where each sample is ~0.02ms).

## License

MIT
