import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";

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

export interface AudioFileInfo {
  name: string;
  file_path: string;
  duration_ms: u64Number;
  sample_rate: number;
  channels: number;
  bit_depth: number;
  file_size_bytes: number;
}

export interface ClientSpeakerInfo {
  id: string;
  name: string;
  addr: string;
  rtt_ms: number;
  volume: number;
  muted: boolean;
  channel_mode: string;
  delay_ms: number;
  phase_inverted: boolean;
  balance: number;
  solo: boolean;
  status: string;
}

export interface DiscoveredHostInfo {
  name: string;
  address: string;
  port: number;
  rtt_ms: number;
  channel_info: string;
}

export interface OutputDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export interface HostTelemetry {
  packets_sent: number;
  buffer_health_pct: number;
  active_sockets: number;
  position_ms: number;
  duration_ms: number;
  level_db_per_channel: number[];
  rms_db: number;
  peak_db: number;
  sample_position: number;
  total_samples: number;
  is_playing: boolean;
  uptime_secs: number;
}

export interface ClientTelemetry {
  state: string;
  clock_offset_ms: number;
  rtt_ms: number;
  drift_ms_per_s: number;
  jitter_buffer_ms: number;
  jitter_fill_pct: number;
  packets_received: number;
  packets_dropped: number;
  is_synced: boolean;
}

export interface CalibrationResult {
  success: boolean;
  message: string;
  measured_delays: ClientSpeakerInfo[];
}

type u64Number = number;

export const isTauri = typeof window !== "undefined" && Boolean((window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__);

// -------------------------------------------------------------------------
// Typed Command Wrappers
// -------------------------------------------------------------------------

export async function getAppInfo(): Promise<AppInfo> {
  if (!isTauri) {
    return { version: "0.1.0", platform: "macos", protocol_version: 1 };
  }
  return await invoke<AppInfo>("get_app_info");
}

export async function getStatus(): Promise<AppStatus> {
  if (!isTauri) {
    return { mode: "idle", is_playing: false, connected_clients: 0, message: "Dev Browser Mode" };
  }
  return await invoke<AppStatus>("get_status");
}

export async function pickAudioFile(): Promise<string | null> {
  if (!isTauri) {
    return "/mock/hyper_sync_suite_master.wav";
  }
  const selected = await openDialog({
    multiple: false,
    filters: [
      {
        name: "Audio Files",
        extensions: ["wav", "flac", "aiff"],
      },
    ],
  });
  if (Array.isArray(selected)) {
    return selected[0] || null;
  }
  return selected;
}

export async function getAudioFileInfo(filePath: string): Promise<AudioFileInfo> {
  if (!isTauri) {
    return {
      name: "hyper_sync_suite_master.wav",
      file_path: filePath,
      duration_ms: 300000,
      sample_rate: 48000,
      channels: 2,
      bit_depth: 24,
      file_size_bytes: 42800000,
    };
  }
  return await invoke<AudioFileInfo>("get_audio_file_info", { filePath });
}

export async function auditionAudioFile(filePath: string): Promise<string> {
  if (!isTauri) return "Audition playing";
  return await invoke<string>("audition_audio_file", { filePath });
}

export async function stopAudition(): Promise<void> {
  if (!isTauri) return;
  await invoke("stop_audition");
}

export async function startHost(filePath: string): Promise<string> {
  if (!isTauri) return "Host simulated on 0.0.0.0:9875";
  return await invoke<string>("start_host", { filePath });
}

export async function stopHost(): Promise<string> {
  if (!isTauri) return "Host stopped";
  return await invoke<string>("stop_host");
}

export async function connectClient(host: string, port?: number): Promise<string> {
  if (!isTauri) return `Connected to ${host}`;
  return await invoke<string>("connect_client", { host, port: port ?? null });
}

export async function disconnectClient(): Promise<string> {
  if (!isTauri) return "Disconnected";
  return await invoke<string>("disconnect_client");
}

export async function play(): Promise<void> {
  if (!isTauri) return;
  await invoke("play");
}

export async function pause(): Promise<void> {
  if (!isTauri) return;
  await invoke("pause");
}

export async function stopPlayback(): Promise<void> {
  if (!isTauri) return;
  await invoke("stop_playback");
}

export async function seek(positionMs: number): Promise<void> {
  if (!isTauri) return;
  await invoke("seek", { positionMs });
}

export async function setLoop(enabled: boolean): Promise<void> {
  if (!isTauri) return;
  await invoke("set_loop", { enabled });
}

export async function setMasterGain(db: number): Promise<void> {
  if (!isTauri) return;
  await invoke("set_master_gain", { db });
}

export async function listClients(): Promise<ClientSpeakerInfo[]> {
  if (!isTauri) {
    return [
      {
        id: "node-01",
        name: "VISHAL-AIR-M2",
        addr: "192.168.1.15:9875",
        rtt_ms: 1.8,
        volume: 0.92,
        muted: false,
        channel_mode: "Stereo",
        delay_ms: 0.0,
        phase_inverted: false,
        balance: 0.0,
        solo: false,
        status: "locked",
      },
      {
        id: "node-02",
        name: "STUDIO-DESK-PC",
        addr: "192.168.1.42:9875",
        rtt_ms: 2.1,
        volume: 0.85,
        muted: false,
        channel_mode: "Mono",
        delay_ms: -1.4,
        phase_inverted: false,
        balance: 0.0,
        solo: false,
        status: "locked",
      },
      {
        id: "node-03",
        name: "LIVING-ROOM-MINI",
        addr: "192.168.1.88:9875",
        rtt_ms: 3.4,
        volume: 0.0,
        muted: true,
        channel_mode: "Right",
        delay_ms: 2.8,
        phase_inverted: true,
        balance: 0.5,
        solo: false,
        status: "muted",
      },
    ];
  }
  return await invoke<ClientSpeakerInfo[]>("list_clients");
}

export async function setClientVolume(clientId: string, volume: number): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_volume", { clientId, volume });
}

export async function setClientMute(clientId: string, muted: boolean): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_mute", { clientId, muted });
}

export async function kickClient(clientId: string): Promise<void> {
  if (!isTauri) return;
  await invoke("kick_client", { clientId });
}

export async function setClientDelay(clientId: string, delayMs: number): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_delay", { clientId, delayMs });
}

export async function setClientChannelMode(clientId: string, mode: string): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_channel_mode", { clientId, mode });
}

export async function setClientPhaseInvert(clientId: string, inverted: boolean): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_phase_invert", { clientId, inverted });
}

export async function setClientBalance(clientId: string, balance: number): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_balance", { clientId, balance });
}

export async function setClientSolo(clientId: string, solo: boolean): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_solo", { clientId, solo });
}

export async function sendTestTone(clientId: string): Promise<void> {
  if (!isTauri) return;
  await invoke("send_test_tone", { clientId });
}

export async function runCalibration(): Promise<CalibrationResult> {
  if (!isTauri) {
    return {
      success: true,
      message: "Simulated acoustic alignment complete.",
      measured_delays: await listClients(),
    };
  }
  return await invoke<CalibrationResult>("run_calibration");
}

export async function resetMatrix(): Promise<void> {
  if (!isTauri) return;
  await invoke("reset_matrix");
}

export async function scanLan(): Promise<DiscoveredHostInfo[]> {
  if (!isTauri) {
    return [
      { name: "STUDIO-M3-MAX.local", address: "192.168.1.42", port: 9875, rtt_ms: 1.2, channel_info: "CH 1-2 // 48kHz PCM" },
      { name: "LIVING-ROOM-RIG.local", address: "192.168.1.88", port: 9875, rtt_ms: 2.4, channel_info: "CH 3-4 // 48kHz PCM" },
      { name: "BASEMENT-PA-PC.local", address: "192.168.1.104", port: 9875, rtt_ms: 4.8, channel_info: "SUB // LFE CHANNEL" },
    ];
  }
  return await invoke<DiscoveredHostInfo[]>("scan_lan");
}

export async function getLocalAddresses(): Promise<string[]> {
  if (!isTauri) return ["192.168.1.42"];
  return await invoke<string[]>("get_local_addresses");
}

export async function listOutputDevices(): Promise<OutputDeviceInfo[]> {
  if (!isTauri) {
    return [
      { id: "mac-air", name: "MacBook Air Speakers (Default CoreAudio 48kHz)", is_default: true },
      { id: "ext-dac", name: "External DAC / Headphones (Stereo 96kHz)", is_default: false },
      { id: "aggregate", name: "BlackHole 16ch Virtual Stream Matrix", is_default: false },
    ];
  }
  return await invoke<OutputDeviceInfo[]>("list_output_devices");
}

export async function setOutputDevice(deviceName: string): Promise<void> {
  if (!isTauri) return;
  await invoke("set_output_device", { deviceName });
}

export async function setClientOutputVolume(volume: number): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_output_volume", { volume });
}

export async function setClientOutputMute(muted: boolean): Promise<void> {
  if (!isTauri) return;
  await invoke("set_client_output_mute", { muted });
}

export async function copyToClipboard(text: string): Promise<void> {
  if (isTauri) {
    try {
      await writeText(text);
      return;
    } catch {
      // Fallback below
    }
  }
  await navigator.clipboard.writeText(text);
}

// -------------------------------------------------------------------------
// Window Controls
// -------------------------------------------------------------------------

export async function minimizeWindow(): Promise<void> {
  if (!isTauri) return;
  const win = getCurrentWindow();
  await win.minimize();
}

export async function toggleMaximizeWindow(): Promise<void> {
  if (!isTauri) return;
  const win = getCurrentWindow();
  await win.toggleMaximize();
}

export async function closeWindow(): Promise<void> {
  if (!isTauri) return;
  const win = getCurrentWindow();
  await win.close();
}

// -------------------------------------------------------------------------
// Event Listeners
// -------------------------------------------------------------------------

export function subscribeHostTelemetry(cb: (t: HostTelemetry) => void): Promise<UnlistenFn> {
  if (!isTauri) {
    let tick = 0;
    const interval = setInterval(() => {
      tick++;
      const phase = tick * 0.15;
      const rms = -18.0 + Math.sin(phase) * 6.0;
      cb({
        packets_sent: 12480 + tick * 2,
        buffer_health_pct: 98,
        active_sockets: 3,
        position_ms: (tick * 100) % 300000,
        duration_ms: 300000,
        level_db_per_channel: [rms, rms - 0.5],
        rms_db: rms,
        peak_db: rms + 3.2,
        sample_position: ((tick * 100) % 300000) * 48,
        total_samples: 14400000,
        is_playing: true,
        uptime_secs: Math.floor(tick / 10),
      });
    }, 100);
    return Promise.resolve(() => clearInterval(interval));
  }
  return listen<HostTelemetry>("host_telemetry", (e) => cb(e.payload));
}

export function subscribeClientTelemetry(cb: (t: ClientTelemetry) => void): Promise<UnlistenFn> {
  if (!isTauri) {
    let tick = 0;
    const interval = setInterval(() => {
      tick++;
      cb({
        state: "Synchronized",
        clock_offset_ms: 0.21 + (Math.random() * 0.04 - 0.02),
        rtt_ms: 2.4 + (Math.random() * 0.2 - 0.1),
        drift_ms_per_s: 0.01 + (Math.random() * 0.002 - 0.001),
        jitter_buffer_ms: 120,
        jitter_fill_pct: 80,
        packets_received: 1849204 + tick * 50,
        packets_dropped: 0,
        is_synced: true,
      });
    }, 200);
    return Promise.resolve(() => clearInterval(interval));
  }
  return listen<ClientTelemetry>("client_telemetry", (e) => cb(e.payload));
}

export function subscribeStatus(cb: (s: AppStatus) => void): Promise<UnlistenFn> {
  if (!isTauri) return Promise.resolve(() => {});
  return listen<AppStatus>("status", (e) => cb(e.payload));
}

export function subscribeClients(cb: (c: ClientSpeakerInfo[]) => void): Promise<UnlistenFn> {
  if (!isTauri) return Promise.resolve(() => {});
  return listen<ClientSpeakerInfo[]>("clients", (e) => cb(e.payload));
}

export function subscribeLanHosts(cb: (h: DiscoveredHostInfo) => void): Promise<UnlistenFn> {
  if (!isTauri) return Promise.resolve(() => {});
  return listen<DiscoveredHostInfo>("lan_host", (e) => cb(e.payload));
}

export async function onDragDropFile(cb: (filePath: string) => void): Promise<UnlistenFn> {
  if (!isTauri) return () => {};
  try {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    const webview = getCurrentWebview();
    return await webview.onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0) {
        cb(event.payload.paths[0]);
      }
    });
  } catch {
    return () => {};
  }
}
