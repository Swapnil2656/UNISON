# SyncSpeaker — UI Design Specification for Stitch

> **Aesthetic Direction:** Modern Industrial Brutalism & Translucent Hi-Fi Audio (Teenage Engineering meets Nothing OS / Dieter Rams).  
> **Colors:** Matte Deep Black (`#0A0A0A`), Industrial Mustard Yellow (`#E5A910` / `#FFC000`), Charcoal Surface (`#141414`), Border Grays (`#262626`), Crisp Off-White Text (`#EDEDED`).  
> **Strict Rule:** Absolutely NO generic AI purple, violet, or cyan-blue gradients.

---

## 1. Design Language & Tokens

### Palette
| Role | Hex Code | Description |
|---|---|---|
| **Background (Base)** | `#080808` / `#0A0A0A` | Deep matte carbon black |
| **Card Surface (Translucent)** | `rgba(18, 18, 18, 0.78)` | Frosted glass with `backdrop-filter: blur(16px)` |
| **Borders** | `#262626` / `#333333` | Crisp, sharp 1px–1.5px industrial dividers |
| **Primary Accent** | `#E5A910` / `#FFC000` | Industrial Mustard Yellow |
| **Accent Glow / Fill** | `rgba(229, 169, 16, 0.15)` | Subtle translucent mustard tint |
| **Text Primary** | `#F5F5F0` | High-contrast clean off-white |
| **Text Secondary** | `#888888` | Muted neutral mid-gray |
| **Alert / Drop** | `#E63946` | Sharp matte crimson |

### Typography & Geometry
- **Headings & Badges:** Bold uppercase sans-serif (`Space Grotesk`, `Syne`, or `Archivo Black`).
- **Telemetry & Numbers:** Technical monospace (`JetBrains Mono`, `IBM Plex Mono`).
- **Corners:** Razor-sharp or minimal brutalist radius (`2px` to `4px`).
- **Texture:** Technical gridlines, dot-matrix patterns, tactile toggle switches, chunky faders, and mechanical VU meter bars.

---

## 2. App Structure & Screens

### A. Navigation & Status Header
- **Hardware Badge:** `SYNCSPEAKER // REV 0.1` in mustard yellow border tag.
- **Master Engine Indicator:** Blinking amber dot with system uptime / protocol version.
- **Mode Toggle / Breadcrumb:** `[ IDLE ]` | `[ HOST MODE ]` | `[ CLIENT MODE ]`.

### B. Screen 1: Mode Selection (Idle State)
- **Host Station Card:**
  - Label: `// TRANSMITTER (HOST)`
  - Big tactile button: `[ INITIATE HOST STREAM ]`
  - Audio file dropzone with mustard dashed border: `DRAG & DROP MASTER WAV FILE` or `BROWSE LOCAL DISK`.
  - Specs pill: `48,000 HZ · 32-BIT FLOAT · UNCOMPRESSED PCM`.
- **Client Station Card:**
  - Label: `// RECEIVER (CLIENT)`
  - Input field: Monospace IP address field (`192.168.1.XXX:9875`) with mustard focus border.
  - Action button: Solid mustard `[ CONNECT AS SPEAKER ]`.
  - **Local LAN Scanner:** List of discovered nodes via mDNS with signal ping and one-click `[ SYNC ]`.

### C. Screen 2: Host Command Center
- **Audio Deck / Transport:**
  - Track Title, duration counter `02:41 // 05:00` in heavy monospace.
  - **Industrial Waveform / VU Meter:** Chunky vertical segmented bars jumping to the audio amplitude, illuminated in mustard yellow.
  - **Transport Buttons:** Brutalist square buttons: `[ ▶ PLAY ]`, `[ ⏸ PAUSE ]`, `[ ⏹ STOP ]`, `[ 🔁 LOOP ]`.
  - Master Gain Fader: Vertical or horizontal thick mustard slider track with dB marks (`-∞` to `+6 dB`).
- **Speaker Matrix (Connected Devices Grid):**
  - Modular cards for each synchronized laptop/speaker:
    - Device Name (e.g. `VISHAL-AIR-M2`, `STUDIO-PC`)
    - Network Latency: Monospace tag `RTT: 1.8 ms` with green/mustard beacon
    - Individual Speaker Volume Fader & Mute toggle (`[ MUTE ]`)
- **System Telemetry Strip:**
  - Packets broadcast, TCP buffer health, active client sockets.
  - Destructive Action: `[ TERMINATE HOST SESSION ]` with red/mustard outline.

### D. Screen 3: Client Receiver Station
- **Hardware Sync Lock HUD:**
  - Large brutalist status tile: `LOCKED // SUB-MS SYNC`
  - 4 Monospace Telemetry Gauges with segmented bar meters:
    1. `CLOCK OFFSET`: `±0.24 ms`
    2. `ROUND-TRIP (RTT)`: `2.40 ms`
    3. `DRIFT RATE`: `0.01 ms/s`
    4. `JITTER BUFFER`: `120 ms [████████░░] 80%`
- **Output Control Panel:**
  - Master hardware volume slider with tactile mustard grip.
  - Audio output device selector (`MacBook Air Speakers`, `Headphones`).
  - Action: `[ DISCONNECT NODE ]`.

---

## 3. Tauri v2 Integration Code (React + TypeScript)

```typescript
import { invoke } from "@tauri-apps/api/core";

// IPC Command Types
export interface AppInfo {
  version: string;
  platform: string;
  protocol_version: number;
}

export interface AppStatus {
  mode: "idle" | "host" | "client";
  is_playing: boolean;
  connected_clients: number;
  message: string;
}

// Host Invocation
export async function startHost(filePath: string): Promise<string> {
  return await invoke<string>("start_host", { filePath });
}

export async function stopHost(): Promise<string> {
  return await invoke<string>("stop_host");
}

// Client Invocation
export async function connectClient(host: string, port?: number): Promise<string> {
  return await invoke<string>("connect_client", { host, port: port ?? null });
}

export async function disconnectClient(): Promise<string> {
  return await invoke<string>("disconnect_client");
}
```

---

## 4. Master Prompt for Stitch / AI UI Builder
*(Copy and paste the prompt in section 4 into your AI tool)*
Design and build a desktop UI in React 19 + TypeScript + Tailwind CSS for "SyncSpeaker" — a synchronous distributed audio player built on Tauri v2 that turns multiple computers on the same Wi-Fi into synchronized speakers.

### AESTHETIC GUIDELINES (STRICT):
- STYLE: Modern Industrial Neo-Brutalism & Hi-Fi Audio Hardware (aesthetic inspired by Teenage Engineering, Nothing OS, and Dieter Rams).
- PALETTE (NO AI PURPLE / BLUE / VIOLET):
  * Background: Deep matte carbon black (#080808 / #0A0A0A)
  * Surfaces: Frosted translucent dark glass (rgba(18, 18, 18, 0.78) with backdrop-blur-xl)
  * Primary Accent: Industrial Mustard Yellow (#E5A910 / #FFC000)
  * Borders: Sharp, high-contrast 1px to 1.5px lines (#262626 and #333333)
  * Typography: Crisp off-white (#EDEDED) with monospace (#A3A3A3) for all telemetry and data
- SHAPES: Sharp or micro-rounded corners (2px - 4px border radius). Segmented VU meters, tactile faders, dot-matrix decals, and mechanical toggle buttons.

### APP WINDOW & NAVIGATION:
- Desktop window proportions: 1000px × 700px (desktop app layout).
- Top Header:
  * Brand badge: "SYNCSPEAKER // REV 0.1" in a mustard-yellow bordered pill.
  * System state: Blinking mustard beacon indicating engine status.
  * Mode tabs: [ IDLE ] | [ HOST ] | [ CLIENT ].

### SCREENS / VIEWS (controlled by mode state: 'idle' | 'host' | 'client'):

1. IDLE / MODE SELECTOR:
   - "TRANSMITTER (HOST)" Station Card:
     * Dotted industrial dropzone: "DROP MASTER WAV FILE OR CLICK TO BROWSE".
     * Specifications tag: "48,000 HZ · 32-BIT FLOAT · UNCOMPRESSED PCM".
     * Heavy mustard CTA button: "[ INITIATE HOST STREAM ]".
   - "RECEIVER (CLIENT)" Station Card:
     * Monospace Host IP input field with mustard focus border (e.g., "192.168.1.42:9875").
     * Tactile button: "[ CONNECT AS SPEAKER ]".
     * LAN Node Radar: Table of auto-discovered hosts on the network with latency pings and 1-click "[ SYNC ]" buttons.

2. HOST COMMAND CENTER:
   - Header: Active session status "BROADCASTING LIVE // 48.0 KHZ PCM" with active listening port.
   - Now Playing Audio Deck:
     * Big monospace timestamp: "01:42 // 05:00".
     * Segmented Industrial VU Meter / Waveform: Vertical mustard-colored audio bars reacting dynamically.
     * Chunky transport controls: [ ▶ PLAY ], [ ⏸ PAUSE ], [ ⏹ STOP ], [ 🔁 LOOP ].
     * Master Gain Slider: Thick mustard thumb with dB scale markings (-inf to +6 dB).
   - Connected Speaker Grid:
     * Modular cards for connected computers (e.g. "VISHAL-AIR-M2", "STUDIO-DESK-PC").
     * Latency tag: "RTT: 1.8ms" with solid green/mustard indicator.
     * Per-speaker volume fader and [ MUTE ] switch.
   - Red/Mustard outline button: "[ TERMINATE STREAM ]".

3. CLIENT RECEIVER STATION:
   - Top Status Banner: High-contrast tile "SYNCHRONIZED // SUB-MILLISECOND LOCK".
   - 4-Quadrant HUD Telemetry (Monospace + Segmented Bar Meters):
     * CLOCK OFFSET: "±0.21 ms" (target < 1ms)
     * ROUND-TRIP TIME: "2.4 ms"
     * DRIFT COMPENSATION: "0.01 ms/s"
     * JITTER BUFFER: "120 ms [████████░░]"
   - Tactile hardware volume fader with mustard track fill and mute button.
   - Action: "[ DISCONNECT NODE ]".

### TAURI IPC INTEGRATION:
Include TypeScript interfaces and mock handlers for the Tauri v2 invoke commands:
- `get_app_info()`
- `get_status()`
- `start_host({ filePath })`
- `stop_host()`
- `connect_client({ host, port })`
- `disconnect_client()`
