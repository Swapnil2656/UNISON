# SyncSpeaker Architecture

## Overview

SyncSpeaker is a client-server distributed audio system. A single **Host** captures or loads audio, timestamps it, and streams it to one or more **Clients** over the local network. Clients synchronize their clocks with the host and schedule audio playback based on timestamps — not packet arrival time.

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
- WAV decoding (Phase 1)
- PCM chunking
- Audio output via native APIs (Core Audio on macOS)
- Playback scheduling
- Sample-level drift correction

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
TCP server/client for audio streaming and control messages. Handles connection management, reconnection, and multi-client fanout.

### `syncspeaker-discovery` (crates/discovery/)
mDNS/Bonjour service advertisement and discovery. Advertises `_syncspeaker._tcp.local` and discovers available hosts.

## Data Flow

### Host Pipeline

```
Audio Source (WAV file)
        │
        ▼
   WAV Decoder
        │
        ▼
   PCM Samples (48kHz, stereo, f32)
        │
        ▼
   Chunker (20ms chunks = 960 frames)
        │
        ▼
   Timestamp Generator (host monotonic clock)
        │
        ▼
   Protocol Serializer
        │
        ▼
   TCP Server → Fan out to all clients
        │
        ▼
   Local Playback (host also plays)
```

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
   Playback Scheduler
        │  maps host timestamp → local time
        │  accounts for clock offset
        │  accounts for audio device latency
        ▼
   Native Audio Output (Core Audio callback)
        │  requests samples at regular intervals
        │  scheduler provides the right samples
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
  host_time = 0.040
  clock_offset = +3.2ms
  local_play_time = local_now + (host_time - host_now) + offset + buffer_target
  
  Wait until local_play_time, then render C2.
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
| Host unreachable | Client retries with backoff, shows "Disconnected" |
| Packet loss | Jitter buffer absorbs gaps; silence inserted for missing chunks |
| Clock sync failure | Fall back to last known offset; flag "Unsynchronized" |
| Audio device disconnect | Pause playback; attempt to reopen device |
| Late packet | Drop if past playback deadline; log warning |
| Buffer underrun | Insert silence; increase buffer target temporarily |
| Buffer overrun | Drop oldest unplayed chunks |
