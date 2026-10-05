# Development Roadmap

## Phase 1: Two-Mac WAV Playback ← CURRENT
**Goal:** MacBook A streams a WAV file to MacBook B over TCP. Both play audio.

- [ ] Project structure (Tauri + React + Rust crates)
- [ ] WAV file decoder in Rust
- [ ] PCM audio output via `cpal` on macOS
- [ ] TCP server (host) streaming raw PCM
- [ ] TCP client (receiver) playing received PCM
- [ ] Verify: audio plays on both machines

**Success criteria:** Two MacBooks play the same WAV file via network streaming.

## Phase 2: Multiple Clients
**Goal:** One host streams to 2+ clients simultaneously.

- [ ] Client manager in host
- [ ] Fan-out TCP connections
- [ ] Client connect/disconnect handling
- [ ] Verify with 3+ machines

## Phase 3: Clock Synchronization
**Goal:** Establish accurate clock offset between host and each client.

- [ ] Four-timestamp exchange protocol
- [ ] RTT and offset calculation
- [ ] Sliding window + outlier rejection
- [ ] EMA smoothing
- [ ] Sync state machine
- [ ] Diagnostic output of offset/RTT/drift

## Phase 4: Timestamped Playback
**Goal:** Audio chunks carry host timestamps; clients schedule playback.

- [ ] AudioPacket with sequence number and timestamp
- [ ] Host timestamps chunks with monotonic clock
- [ ] Client maps host time → local time using offset
- [ ] Playback scheduled by timestamp, not arrival

## Phase 5: Buffering
**Goal:** Jitter buffer absorbs network variance.

- [ ] Jitter buffer implementation
- [ ] Configurable target latency (100–200ms)
- [ ] Underrun/overrun detection and recovery
- [ ] Late packet handling
- [ ] Out-of-order packet handling

## Phase 6: Drift Correction
**Goal:** Continuously compensate for clock drift.

- [ ] Drift rate estimation
- [ ] Sample-level correction (add/drop samples)
- [ ] Gradual adjustment (no audible artifacts)
- [ ] Drift diagnostic display

## Phase 7: mDNS Discovery
**Goal:** Automatic host/client discovery on LAN.

- [ ] mDNS service advertisement (`_syncspeaker._tcp.local`)
- [ ] mDNS service discovery
- [ ] Device list population
- [ ] No manual IP entry required

## Phase 8: Tauri + React UI
**Goal:** Full desktop UI with device management and diagnostics.

- [ ] Host mode / Client mode selection
- [ ] File picker for audio source
- [ ] Connected devices list
- [ ] Playback controls (play, pause, stop, seek)
- [ ] Volume control per device
- [ ] Sync diagnostics panel
- [ ] Dark/light theme

## Phase 9: Opus Compression
**Goal:** Reduce bandwidth with Opus codec.

- [ ] Opus encoder on host
- [ ] Opus decoder on client
- [ ] Codec negotiation in protocol
- [ ] Configurable bitrate

## Phase 10: Windows Support
**Goal:** SyncSpeaker runs on Windows.

- [ ] WASAPI audio backend via `cpal`
- [ ] Windows build and packaging
- [ ] Cross-platform testing (Mac ↔ Windows)

## Phase 11: Linux Support
**Goal:** SyncSpeaker runs on Linux.

- [ ] PipeWire/ALSA audio backend via `cpal`
- [ ] Linux build and packaging
- [ ] Cross-platform testing (Mac ↔ Linux ↔ Windows)

## Phase 12: Multimedia Timeline
**Goal:** Unified media timeline for future video sync.

- [ ] Separate media/audio/network clocks
- [ ] Common timeline abstraction
- [ ] Foundation for video synchronization
