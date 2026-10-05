# SyncSpeaker Desktop Player — Implementation Plan

This document details the inventory of all interactive controls across all four Stitch screens ("Hi-Fi Neo-Brutalist Hardware System"), their backend wiring, matrix assumptions, and implementation roadmap.

---

## 1. Interactive Control Inventory Table

| Screen | Label / Element | Intended Behavior | Backend Command / Event | Status | Notes |
|---|---|---|---|---|---|
| **Global / Title Bar** | Window Drag Region | Drag native window on desktop | Native `data-tauri-drag-region` | To Add | Uses frameless window (`decorations: false`) |
| **Global / Title Bar** | Mode Nav: `[ IDLE ]` | Switch view to Idle Mode Selector | `set_view("idle")` / `get_status()` | Exists | Active style: mustard container + on-surface border |
| **Global / Title Bar** | Mode Nav: `[ HOST ]` | Switch view to Host Command Center | `set_view("host")` / `get_status()` | Exists | Accessible when hosting or in preview |
| **Global / Title Bar** | Mode Nav: `[ CLIENT ]` | Switch view to Client Receiver Station | `set_view("client")` / `get_status()` | Exists | Accessible when connected as client |
| **Global / Title Bar** | Minimize button (`remove`) | Minimize application window | `window.minimize()` | To Add | Calls Tauri window API |
| **Global / Title Bar** | Maximize button (`box`) | Toggle maximize application window | `window.toggleMaximize()` | To Add | Calls Tauri window API |
| **Global / Title Bar** | Close button (`close`) | Close app; in-page confirm if active session | `stop_host()` / `disconnect_client()` -> `window.close()` | To Add | Cleans up sockets before exiting |
| **Global / Sidebar** | `AUDIO ENGINE` | Navigate to primary session dashboard | `set_view("engine")` (Host or Client or Idle) | To Add | Left hardware rack nav item |
| **Global / Sidebar** | `ROUTING MATRIX` | Navigate to Precision Audio Matrix view | `set_view("matrix")` | To Add | Opens speaker routing matrix |
| **Global / Sidebar** | `NET TELEMETRY` | Navigate to telemetry & packet stream view | `set_view("telemetry")` | To Add | Opens detailed latency / jitter diagnostics |
| **Global / Sidebar** | `DSP CALIBRATOR` | Trigger auto-align / calibration modal | `run_calibration()` / UI modal | To Add | Computes per-node latency trims |
| **Global / Sidebar** | Master Clock Card | Displays clock lock state & sample rate | `48.0000 kHz`, `DRIFT: ±0.02 μs` | To Add | Live telemetry display |
| **Idle Selector** | Dropzone (`DROP MASTER WAV...`) | Click or drag-and-drop to pick `.wav` file | `@tauri-apps/plugin-dialog` `open()` + `get_audio_file_info()` | To Add | Validates file format, rejects non-.wav |
| **Idle Selector** | `AUDITION` button | Preview local audio file before hosting | `audition_audio_file({ filePath })` | To Add | Plays local test playback through cpal |
| **Idle Selector** | `[ INITIATE HOST STREAM ]` | Starts server on TCP 9875 and streams WAV | `start_host({ filePath })` | Exists / Enhance | Validates file, binds port 9875, starts broadcast |
| **Idle Selector** | Quick launch `[ ↗ ]` | Opens advanced streaming host options | In-page dialog | To Add | Allows configuring buffer / multicast |
| **Idle Selector** | `TARGET IP & PORT` input | Input field for manual host IP:port override | State input (default `192.168.1.42:9875`) | Exists | Validates IP format before connecting |
| **Idle Selector** | `COPY` button | Copies target endpoint to system clipboard | `@tauri-apps/plugin-clipboard-manager` | To Add | Shows brief "COPIED" badge |
| **Idle Selector** | `[ CONNECT AS SPEAKER ↗ ]` | Connect to specified host as client | `connect_client({ host, port })` | Exists / Enhance | Parses host:port, starts clock sync |
| **Idle Selector** | LAN Radar `[ SYNC ↗ ]` (Row 1-3) | 1-click connect to auto-discovered host | `connect_client({ host, port })` | To Add | Discovered via mDNS `_syncspeaker._tcp` |
| **Host Center** | Transport: `[ ▶ PLAY ]` | Resumes or starts live audio stream | `play()` | To Add | Emits Play message to all clients |
| **Host Center** | Transport: `[ ⏸ PAUSE ]` | Pauses playback; keeps timeline position | `pause()` | To Add | Emits Pause message to all clients |
| **Host Center** | Transport: `[ ⏹ STOP ]` | Stops audio playback; resets timeline to 0 | `stop_playback()` | To Add | Emits Stop message to all clients |
| **Host Center** | Transport: `[ 🔁 LOOP (ON/OFF) ]` | Toggles infinite seamless streaming loop | `set_loop({ enabled })` | To Add | Persisted; adjusts packet loop offset |
| **Host Center** | Master Gain Fader | Adjusts master broadcast audio volume | `set_master_gain({ db })` (-inf to +6 dB) | To Add | Modifies stream PCM amplitude |
| **Host Center** | VU Meter (24 segments) | Real-time audio RMS & peak level meter | `host_telemetry` event (10 Hz) | To Add | Real-time audio levels |
| **Host Center** | Client Card: Attenuation Fader | Per-speaker output volume slider (0-100%) | `set_client_volume({ clientId, volume })` | To Add | Applied on client or host fan-out |
| **Host Center** | Client Card: `[ MUTE / UNMUTE ]` | Mutes or unmutes specific client speaker | `set_client_mute({ clientId, muted })` | To Add | Toggles client mute state |
| **Host Center** | Client Card: Channel Mode tag | Shows / toggles channel assignment | `set_client_channel_mode({ clientId, mode })`| To Add | Stereo L+R, Mono Sum, Rear-R, etc. |
| **Host Center** | `[ TERMINATE STREAM ✕ ]` | Stops hosting session; confirms first | `stop_host()` | Exists / Enhance | Prompts in-page confirm; frees port |
| **Client Station**| `[ COPY HOST ]` button | Copies host address to clipboard | `@tauri-apps/plugin-clipboard-manager` | To Add | Shows "COPIED" toast |
| **Client Station**| Clock Offset HUD | Shows real-time clock offset | `client_telemetry` event | To Add | Displays ±0.21 ms & target meter |
| **Client Station**| RTT HUD | Displays round-trip network ping | `client_telemetry` event | To Add | Displays 2.4 ms & ping spectrum |
| **Client Station**| Drift Rate HUD | Displays measured clock drift rate | `client_telemetry` event | To Add | Displays 0.01 ms/s & DSP resampler status|
| **Client Station**| Jitter Buffer HUD | Displays jitter buffer fill and capacity | `client_telemetry` event | To Add | Displays 120 ms / 150 ms committed |
| **Client Station**| Audio Output Device select | Dropdown to choose native output device | `list_output_devices()`, `set_output_device()`| To Add | Enumerates cpal host devices |
| **Client Station**| Client Master Gain Fader | Adjusts local speaker volume (0-100%) | `set_client_output_volume({ volume })` | To Add | Adjusts local AudioPlayer gain |
| **Client Station**| `[ MUTE ]` toggle | Mutes or unmutes local speaker | `set_client_output_mute({ muted })` | To Add | Toggles local AudioPlayer mute |
| **Client Station**| `[ DISCONNECT ⎋ ]` | Disconnects from host and returns to Idle | `disconnect_client()` | Exists / Enhance | Disconnects socket and stops buffer |
| **Precision Matrix**| Preset Buttons (1-4) | Recall matrix routing configurations | `load_matrix_preset({ slot })` | To Add | Stored in local store |
| **Precision Matrix**| `[ SAVE PRESET ]` | Saves current matrix setup to active slot | `save_matrix_preset({ slot })` | To Add | Stored in local store |
| **Precision Matrix**| `[ ⚡ AUTO-ALIGN ]` | Calibrates RTT offsets into delay trims | `run_calibration()` | To Add | Automatically offsets distance delays |
| **Precision Matrix**| `[ ↺ RESET MATRIX ]` | Resets all matrix trims & routings to default| `reset_matrix()` | To Add | Defaults all clients |
| **Precision Matrix**| Channel Mode: L / R / Stereo / Mono | Selects audio channel routing for node | `set_client_channel_mode({ clientId, mode })`| To Add | Direct routing control |
| **Precision Matrix**| Delay Trim Stepper (-50 to +50ms) | Adjusts sub-ms physical acoustic delay | `set_client_delay({ clientId, delay_ms })` | To Add | Compensates for physical speaker distance|
| **Precision Matrix**| Phase Invert: `[ Ø 180° ]` | Flips audio waveform phase by 180 deg | `set_client_phase_invert({ clientId, inverted })`| To Add| Cancels acoustic dead zones |
| **Precision Matrix**| Balance / Pan Slider | Pans audio Left <-> Right (-1.0 to +1.0) | `set_client_balance({ clientId, balance })` | To Add | Controls stereo image |
| **Precision Matrix**| Solo Toggle `[ SOLO ]` | Solos client (mutes all other clients) | `set_client_solo({ clientId, solo })` | To Add | Solo listening mode |
| **Precision Matrix**| Test Tone `[ 🔊 TEST TONE ]` | Plays 440 Hz calibration beep on speaker | `send_test_tone({ clientId })` | To Add | Audibly identifies physical speaker |

---

## 2. Matrix Screen Assumptions

1. **Acoustic Delay Trim (`delay_ms`):** In multi-computer audio setups, laptops placed further away from the listener sound delayed due to the speed of sound (~343 m/s, or ~1 ms per 34 cm). The delay trim control allows fine-tuning each client's playout schedule by `-50.0 ms` to `+50.0 ms` in `0.1 ms` increments, so all speakers reach the listener's ears simultaneously.
2. **Channel Assignment:** Supported modes are:
   - `Stereo`: Receives and outputs interleaved L+R audio.
   - `Left`: Replicates L channel to both output channels (for dedicated Left speaker).
   - `Right`: Replicates R channel to both output channels (for dedicated Right speaker).
   - `MonoSum`: Sums `(L + R) * 0.5` (for center/fill speakers).
3. **Phase Invert (`Ø 180°`):** Inverts sample values `s = -s`. Used when speakers facing each other create bass phase cancellation.
4. **Solo Behavior:** Engaging Solo on any client mutes all other connected clients on the host transmission layer, allowing the engineer to isolate that speaker.
5. **Test Tone:** The host can instruct a specific client to synthesize a 440 Hz sinusoidal beep for 1.5 seconds, enabling quick physical room identification of laptops.
6. **Calibration (Auto-Align):** Performs a burst of 10 ping exchanges to compute the median round-trip time and jitter variance, automatically setting suggested acoustic delay trims.
7. **Persistence:** Matrix configurations are indexed by client hostname (`device_name`) and persisted using `@tauri-apps/plugin-store` so returning laptops automatically retain their calibrated channel, delay, and gain settings.

---

## 3. Protocol & Engine Backward Compatibility

- Existing wire protocol uses message types:
  - `Hello = 0x01`, `Welcome = 0x02`, `SyncRequest = 0x03`, `SyncResponse = 0x04`, `StreamInfo = 0x10`, `AudioData = 0x11`, `Play = 0x20`, `Pause = 0x21`, `Stop = 0x22`, `Seek = 0x23`, `Volume = 0x24`, `Heartbeat = 0x30`, `Disconnect = 0x31`.
- New control messages extend `Message`:
  - `ChannelConfig = 0x25`: Carries `{ channel_mode, delay_ms, phase_invert, balance }`.
  - `TestTone = 0x26`: Informs client to trigger test tone.
- Protocol version remains `1` as new message types do not break existing packet deserialization; clients simply ignore unrecognized message types without crashing.

---

## 4. Implementation Steps

1. **Rust Backend & Tauri Plugins**:
   - Add `tauri-plugin-dialog`, `tauri-plugin-clipboard-manager`, `tauri-plugin-store` to `src-tauri/Cargo.toml` and initialize in `lib.rs`.
   - Update `src-tauri/capabilities/default.json` with all required permissions.
   - Extend `commands.rs` with all new transport, matrix, file info, speaker management, output device, and telemetry emitter commands.
2. **Frontend Dependencies & Tokens**:
   - Install `@fontsource/syne`, `@fontsource/space-grotesk`, `@fontsource/jetbrains-mono`, `zustand`, `@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-clipboard-manager`, `@tauri-apps/plugin-store`, `lucide-react`.
   - Configure Tailwind theme in `apps/desktop` with exact Stitch color tokens (`#0A0A0A`, `#E8FF4A`, `#FAF7F2`, `#1E293B`, etc.) and typography.
3. **Components & Views**:
   - TitleBar & Window Controls (frameless desktop window with custom drag region).
   - Sidebar Hardware Rack & Navigation.
   - Marquee Ticker Banner & Status Footer.
   - Idle Mode Selector View.
   - Host Command Center View.
   - Client Receiver Station View.
   - Precision Audio Matrix View.
   - In-page confirmation modals & alert banners.
4. **Verification**:
   - Test builds with `cargo check` and `tsc --noEmit`.
   - Complete `CHECKLIST.md` walkthrough.
