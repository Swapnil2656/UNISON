# SyncSpeaker Architecture

## Overview

SyncSpeaker is a client-server distributed audio system. A single **Host** captures audio, timestamps it, and streams it to one or more **Clients** over the local network. The two sides are paired with a short **session code**: the host shows it, the client types it. Clients synchronize their clocks with the host and schedule audio playback based on timestamps — not packet arrival time.

## High-Level Architecture

```
┌──────────────────────────────────────────────────────┐
│                    Tauri Application                  │
│                                                      │
│  ┌────────────────────┐  ┌─────────────────────────┐ │
│  │    React Frontend   │  │     Rust Backend        │ │
│  │                    │  │                         │ │
│  │  Pages:            │  │  Crates:                │ │
│  │  - Host View       │  │  - syncspeaker-audio    │ │
│  │  - Client View     │  │  - syncspeaker-sync     │ │
│  │  - Diagnostics     │  │  - syncspeaker-network  │ │
│  │  - Settings        │  │  - syncspeaker-protocol │ │
│  │                    │  │  - syncspeaker-discovery │ │
│  │                    │  │  - syncspeaker-engine   │ │
│  │  Communication:    │  │                         │ │
│  │  Tauri Commands    │◄►│  Tauri Command Handlers │ │
│  │  Tauri Events      │  │  Tauri Event Emitters   │ │
│  └────────────────────┘  └─────────────────────────┘ │
└──────────────────────────────────────────────────────┘
```

## Crate Architecture

### `syncspeaker-protocol` (crates/protocol/)
The binary wire protocol. Defines all message types, serialization, deserialization, and versioning. Zero dependencies on audio or networking — pure data structures.

**Types:**
- `AudioPacket` — timestamped audio chunk
- `SyncRequest` / `SyncResponse` — clock synchronization
- `ControlMessage` — play, pause, stop, seek, volume
- `HelloMessage` — initial handshake
- `HeartbeatMessage` — keepalive

### `syncspeaker-audio` (crates/audio/)
Audio decoding, encoding, and platform-native playback. Wraps `cpal` for cross-platform audio output and provides the `AudioBackend` trait.

**Responsibilities:**
- Live capture from any input device, converted to 48 kHz stereo and cut into evenly timestamped 20 ms packets (`capture.rs`)
- Jitter buffer (`buffer.rs`)
- Releasing packets to the player when they come due (`scheduler.rs`)
- Audio output via native APIs (Core Audio on macOS), resampling to hold a fixed queue depth (`player.rs`)
- WAV decoding and chunking (`decoder.rs`, `chunker.rs`; not used by the app yet)

### `syncspeaker-sync` (crates/sync/)
Clock synchronization engine. Implements the four-timestamp exchange, RTT estimation, offset smoothing, drift detection, and outlier rejection.

**Algorithm:**
1. Exchange timestamps with host
2. Calculate RTT and offset
3. Maintain rolling window of measurements
4. Apply median filter to reject outliers
5. Exponential moving average for smooth offset
6. Monitor drift rate

### `syncspeaker-network` (crates/network/)
TCP server/client for audio streaming and clock-sync messages. Handles the handshake (including the session code check), multi-client fanout, and noticing when either side goes away.

### `syncspeaker-discovery` (crates/discovery/)
Session codes and how they turn into an address. Generates and validates codes, advertises a hosted session over mDNS/Bonjour (`_syncspeaker._tcp.local`, tagged with the code), and finds the host for a given code.

### `syncspeaker-engine` (crates/engine/)
The two session pipelines, wired from the crates above with no audio hardware involved: `HostPipeline` (packets → network + local playout) and `ClientPipeline` (network → clock sync → playout). Its tests run a full host and client with deliberately mismatched clocks.

### Platforms

Everything except two small pieces is the same code on macOS, Windows and Linux (`cpal` for audio, `mdns-sd` for discovery, Tauri for the window):

- **Switching the system's sound output** (`audio/system_output.rs`) is implemented for macOS only. Elsewhere the UI tells the user which device to select.
- **Timer resolution** (`engine`): Windows wakes sleeping threads only every ~15.6 ms by default, which would let each device release audio late by a different amount. The pipelines request 1 ms resolution on Windows.

The player and the capture path both use the sound card's own sample rate, channel count and sample type, and convert to and from the 48 kHz stereo float stream.

### `syncspeaker-desktop` (src-tauri/)
The Tauri app. Owns the audio device threads and the single current session (idle, hosting, or joined), and exposes it to the UI as commands: `start_host`, `join_session`, `stop_session`, `set_sync_trim`, `get_status`.

## Pairing

```
Host                                         Client
 │ start_host → code 48213                    │
 │ listen on TCP 4953                         │
 │ advertise SyncSpeaker-48213 over mDNS      │
 │                                            │ user types 48213
 │◄──────────── mDNS browse: who has 48213? ──│
 │──────────── address + port ───────────────►│
 │◄──────────── TCP connect, Hello(48213) ────│
 │──────────── StreamInfo, then audio ───────►│
```

If mDNS gets no answer (multicast is often dropped by routers and firewalls), the client tries the code at every address on its local subnet over plain TCP, so the code alone still works. As a last resort the user can type `48213@192.168.1.20` to connect by address; the code is checked in every case. If the host enabled the internet option, the same code is also reachable at `bore.pub:48213` and the client tries that when nothing answers locally.

Bluetooth is not used. It cannot carry this: a computer cannot act as a Bluetooth speaker for another computer on every platform, Bluetooth audio adds 100–300 ms of delay that varies and cannot be measured, and Bluetooth data links are too slow for uncompressed audio. Wi-Fi/Ethernet carries the audio; the code replaces typing an address.

## Data Flow

### Host Pipeline

```
Input device (BlackHole for system audio, or a microphone)
        │
        ▼
   Convert to 48kHz, stereo, f32
        │
        ▼
   Packetizer (20ms chunks = 960 frames)
        │  timestamp = capture time + 500 ms, on the host clock
        ├──────────────► TCP Server → Fan out to all clients
        ▼
   Jitter Buffer
        │
        ▼
   Scheduler: release when the timestamp comes due
        │
        ▼
   Local Playback (the host plays on the same schedule as the clients)
```

The 500 ms is the budget for the network and for buffering. It is why the host's own sound output goes to the loopback device and the host hears the delayed copy from SyncSpeaker: played directly, the host would be half a second ahead of everyone else.

### Client Pipeline

```
   TCP Connection to Host
        │
        ▼
   Protocol Deserializer
        │
        ▼
   Jitter Buffer (sorted by timestamp)
        │
        ▼
   Clock Synchronization (continuous)
        │
        ▼
   Scheduler
        │  maps host timestamp → local time (local = host − offset)
        │  plus the user's manual timing adjustment
        │  releases each chunk when it comes due; drops it if > 60 ms late
        ▼
   Player ring buffer (held at 40 ms by fine resampling)
        ▼
   Native Audio Output (Core Audio callback)
        ▼
   Physical Speaker
```

## Timing Model

```
Host Timeline:    0.000  0.020  0.040  0.060  0.080  ...
                    │      │      │      │      │
                    ▼      ▼      ▼      ▼      ▼
Chunk:             C0     C1     C2     C3     C4

Client receives C2:
  host_time    = 0.040            (when C2 must be heard, on the host clock)
  clock_offset = +3.2ms           (host clock − client clock)
  local_play_time = host_time − clock_offset + manual_adjustment

  Wait until local_play_time, then hand C2 to the player.
```

## Audio Format (MVP)

| Parameter | Value |
|-----------|-------|
| Sample Rate | 48000 Hz |
| Channels | 2 (stereo) |
| Sample Format | f32 (32-bit float) |
| Chunk Duration | 20 ms |
| Chunk Size | 960 frames × 2 channels × 4 bytes = 7680 bytes |
| Codec | PCM (uncompressed) |

## Network Protocol

See [protocol.md](protocol.md) for the full specification.

## Clock Synchronization

See [synchronization.md](synchronization.md) for the algorithm details.

## Error Recovery

| Failure | Response |
|---------|----------|
| Host stops or connection drops | Client shows "Disconnected"; the user leaves and joins again |
| Wrong session code | Host answers with an error and closes; client reports the code was not accepted |
| Packet loss | Jitter buffer absorbs gaps; silence inserted for missing chunks |
| Clock not yet measured | Audio is buffered, not played, until 5 measurements are in (about half a second) |
| Audio device cannot be opened | Starting or joining fails with the reason shown |
| Late packet | Dropped if more than 60 ms past its play time; counted in diagnostics |
| Buffer underrun | Silence until audio is due again; timing is restored exactly, not shifted |
| Buffer overrun | Drop oldest unplayed chunks |
