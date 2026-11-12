# Development Roadmap

## Phase 1: Two-Mac Playback ← CURRENT
**Goal:** MacBook A streams its sound to MacBook B over TCP. Both play audio.

- [x] Project structure (Tauri + React + Rust crates)
- [x] WAV file decoder in Rust (not yet exposed in the app)
- [x] Live capture from an input device (system audio via BlackHole)
- [x] PCM audio output via `cpal` on macOS
- [x] TCP server (host) streaming raw PCM
- [x] TCP client (receiver) playing received PCM
- [x] Pairing by session code
- [ ] Verify by ear and by measurement: audio plays in sync on two physical machines

**Success criteria:** Two MacBooks play the same audio via network streaming with no audible echo.

## Phase 2: Multiple Clients
**Goal:** One host streams to 2+ clients simultaneously.

- [x] Client manager in host
- [x] Fan-out TCP connections
- [x] Client connect/disconnect handling
- [x] Verified with five simulated machines with different clocks (`crates/engine/tests/sync.rs`)
- [ ] Verify with 3+ physical machines

## Phase 3: Clock Synchronization
**Goal:** Establish accurate clock offset between host and each client.

- [x] Four-timestamp exchange protocol
- [x] RTT and offset calculation
- [x] Sliding window + outlier rejection
- [x] EMA smoothing
- [x] Sync state machine
- [x] Diagnostic output of offset/RTT/drift

## Phase 4: Timestamped Playback
**Goal:** Audio chunks carry host timestamps; clients schedule playback.

- [x] AudioPacket with sequence number and timestamp
- [x] Host timestamps chunks with monotonic clock
- [x] Client maps host time → local time using offset
- [x] Playback scheduled by timestamp, not arrival

## Phase 5: Buffering
**Goal:** Jitter buffer absorbs network variance.

- [x] Jitter buffer implementation
- [x] Configurable target latency (100–200ms)
- [x] Underrun/overrun detection and recovery
- [x] Late packet handling
- [x] Out-of-order packet handling

## Phase 6: Drift Correction
**Goal:** Continuously compensate for clock drift.

- [x] Drift rate estimation
- [x] Rate correction (player resamples by up to ±1% to hold its queue depth)
- [x] Gradual adjustment (no audible artifacts)
- [ ] Measure and compensate output device latency automatically (manual slider for now)

## Phase 7: mDNS Discovery
**Goal:** Automatic host/client discovery on LAN.

- [x] mDNS service advertisement (`_syncspeaker._tcp.local`), tagged with the session code
- [x] mDNS service discovery by code
- [ ] Device list population (browse hosts without a code)
- [x] No manual IP entry required

## Phase 8: Tauri + React UI
**Goal:** Full desktop UI with device management and diagnostics.

- [x] Host mode / Client mode selection (session code)
- [ ] File picker for audio source
- [ ] Connected devices list
- [ ] Playback controls (play, pause, stop, seek)
- [ ] Volume control per device
- [x] Sync diagnostics panel
- [ ] Dark/light theme

## Phase 9: Opus Compression
**Goal:** Reduce bandwidth with Opus codec.

- [ ] Opus encoder on host
- [ ] Opus decoder on client
- [ ] Codec negotiation in protocol
- [ ] Configurable bitrate

## Phase 10: Windows Support
**Goal:** SyncSpeaker runs on Windows.

- [x] WASAPI audio backend via `cpal` (any device sample format)
- [x] 1 ms timer resolution for the playout schedulers
- [x] Windows build and tests in CI; installers via the Installers workflow
- [ ] Run on a real PC; cross-platform listening test (Mac ↔ Windows)
- [ ] Switch the Windows sound output from the app
- [ ] Capture system sound without a virtual cable (WASAPI loopback)

## Phase 11: Linux Support
**Goal:** SyncSpeaker runs on Linux.

- [x] ALSA audio backend via `cpal` (any device sample format)
- [x] Linux build and tests in CI; installers via the Installers workflow
- [ ] Run on a real machine; cross-platform listening test (Mac ↔ Linux ↔ Windows)
- [ ] Pick PulseAudio/PipeWire monitor sources from the app

## Phase 12: Multimedia Timeline
**Goal:** Unified media timeline for future video sync.

- [ ] Separate media/audio/network clocks
- [ ] Common timeline abstraction
- [ ] Foundation for video synchronization
