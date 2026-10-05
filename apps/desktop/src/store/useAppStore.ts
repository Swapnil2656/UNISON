import { create } from "zustand";
import * as api from "../lib/tauri";

export type AppMode = "idle" | "host" | "client";
export type AppView = "idle" | "host" | "client" | "matrix" | "telemetry";

export interface ConfirmDialog {
  title: string;
  message: string;
  confirmLabel: string;
  isDestructive?: boolean;
  onConfirm: () => void;
}

export interface ConfirmModalState {
  isOpen: boolean;
  title: string;
  message: string;
  confirmLabel: string;
  isDestructive?: boolean;
  onConfirm: () => void;
}

export interface ClientMatrixSetting {
  delay_ms: number;
  channel_mode: "Stereo" | "Left" | "Right" | "MonoSum";
  phase_invert: boolean;
  balance: number;
  solo: boolean;
  mute: boolean;
}

export interface AppStoreState {
  mode: AppMode;
  view: AppView;
  appInfo: api.AppInfo | null;
  status: api.AppStatus | null;
  selectedFile: api.AudioFileInfo | null;
  audioFile: api.AudioFileInfo | null;
  isAuditioning: boolean;
  targetAddress: string;
  targetHostAddress: string;
  masterGain: number;
  masterGainDb: number;
  loopEnabled: boolean;
  isLooping: boolean;
  playbackState: "playing" | "paused" | "stopped";
  isPlaying: boolean;
  hostUptimeSeconds: number;
  clients: api.ClientSpeakerInfo[];
  discoveredHosts: api.DiscoveredHostInfo[];
  outputDevices: api.OutputDeviceInfo[];
  audioDevices: string[];
  selectedOutputDevice: string;
  selectedAudioDevice: string;
  clientVolume: number;
  clientMuted: boolean;
  hostTelemetry: api.HostTelemetry;
  clientTelemetry: api.ClientTelemetry;
  localAddresses: string[];
  errorBanner: string | null;
  confirmDialog: ConfirmDialog | null;
  activeMatrixPreset: number;
  matrixSettings: Record<string, ClientMatrixSetting>;

  // Actions
  init: () => Promise<void>;
  setView: (view: AppView) => void;
  pickFile: () => Promise<void>;
  auditionToggle: () => Promise<void>;
  setTargetAddress: (addr: string) => void;
  setTargetHostAddress: (addr: string) => void;
  startHosting: () => Promise<void>;
  stopHosting: () => Promise<void>;
  connectClient: (addr?: string) => Promise<void>;
  disconnectClient: () => Promise<void>;
  togglePlay: () => Promise<void>;
  stopPlayback: () => Promise<void>;
  toggleLoop: () => Promise<void>;
  setLoop: (enabled: boolean) => Promise<void>;
  setMasterGain: (db: number) => Promise<void>;
  setClientVolume: (clientIdOrVol: string | number, vol?: number) => Promise<void>;
  setClientMute: (clientId: string, muted: boolean) => Promise<void>;
  setClientMuted: (muted: boolean) => Promise<void>;
  kickClient: (clientId: string) => Promise<void>;
  setClientDelay: (clientId: string, delayMs: number) => Promise<void>;
  setClientChannelMode: (clientId: string, mode: string) => Promise<void>;
  setClientPhaseInvert: (clientId: string, inverted: boolean) => Promise<void>;
  setClientBalance: (clientId: string, balance: number) => Promise<void>;
  setClientSolo: (clientId: string, solo: boolean) => Promise<void>;
  sendTestTone: (clientId: string) => Promise<void>;
  runCalibration: () => Promise<void>;
  resetMatrix: () => Promise<void>;
  saveMatrixPreset: (slot: number) => void;
  loadMatrixPreset: (slot: number) => void;
  refreshHosts: () => Promise<void>;
  setClientOutputVolume: (vol: number) => Promise<void>;
  setClientOutputMute: (muted: boolean) => Promise<void>;
  setOutputDevice: (dev: string) => Promise<void>;
  setSelectedAudioDevice: (dev: string) => Promise<void>;
  updateClientMatrix: (clientId: string, setting: Partial<ClientMatrixSetting>) => void;
  setAllMatrixSettings: (settings: Record<string, ClientMatrixSetting>) => void;
  showConfirm: (dialog: ConfirmDialog) => void;
  hideConfirm: () => void;
  setConfirmModal: (modal: ConfirmModalState | null) => void;
  setError: (msg: string | null) => void;
}

const defaultHostTelemetry: api.HostTelemetry = {
  packets_sent: 12480,
  buffer_health_pct: 98,
  active_sockets: 3,
  position_ms: 102000,
  duration_ms: 300000,
  level_db_per_channel: [-5.8, -3.2],
  rms_db: -5.8,
  peak_db: -3.2,
  sample_position: 4896000,
  total_samples: 14400000,
  is_playing: true,
  uptime_secs: 2899,
};

const defaultClientTelemetry: api.ClientTelemetry = {
  state: "Synchronized",
  clock_offset_ms: 0.21,
  rtt_ms: 2.4,
  drift_ms_per_s: 0.01,
  jitter_buffer_ms: 120,
  jitter_fill_pct: 80,
  packets_received: 1849204,
  packets_dropped: 0,
  is_synced: true,
};

export const useAppStore = create<AppStoreState>((set, get) => ({
  mode: "idle",
  view: "idle",
  appInfo: null,
  status: null,
  selectedFile: {
    name: "hyper_sync_suite_master.wav",
    file_path: "/tmp/hyper_sync_suite_master.wav",
    duration_ms: 300000,
    sample_rate: 48000,
    channels: 2,
    bit_depth: 24,
    file_size_bytes: 42800000,
  },
  audioFile: {
    name: "hyper_sync_suite_master.wav",
    file_path: "/tmp/hyper_sync_suite_master.wav",
    duration_ms: 300000,
    sample_rate: 48000,
    channels: 2,
    bit_depth: 24,
    file_size_bytes: 42800000,
  },
  isAuditioning: false,
  targetAddress: "192.168.1.42:9875",
  targetHostAddress: "192.168.1.42:9875",
  masterGain: 0.0,
  masterGainDb: 0.0,
  loopEnabled: true,
  isLooping: true,
  playbackState: "playing",
  isPlaying: true,
  hostUptimeSeconds: 2899,
  clients: [],
  discoveredHosts: [],
  outputDevices: [],
  audioDevices: [
    "MacBook Air Speakers (Default CoreAudio 48kHz)",
    "External DAC / Headphones (Stereo 96kHz)",
    "BlackHole 16ch Virtual Stream Matrix",
  ],
  selectedOutputDevice: "MacBook Air Speakers (Default CoreAudio 48kHz)",
  selectedAudioDevice: "MacBook Air Speakers (Default CoreAudio 48kHz)",
  clientVolume: 82,
  clientMuted: false,
  hostTelemetry: defaultHostTelemetry,
  clientTelemetry: defaultClientTelemetry,
  localAddresses: ["192.168.1.42"],
  errorBanner: null,
  confirmDialog: null,
  activeMatrixPreset: 1,
  matrixSettings: {
    "node-01": {
      delay_ms: 0.0,
      channel_mode: "Stereo",
      phase_invert: false,
      balance: 0,
      solo: false,
      mute: false,
    },
    "node-02": {
      delay_ms: -1.4,
      channel_mode: "MonoSum",
      phase_invert: false,
      balance: 0,
      solo: false,
      mute: false,
    },
    "node-03": {
      delay_ms: 2.8,
      channel_mode: "Right",
      phase_invert: true,
      balance: 50,
      solo: false,
      mute: true,
    },
  },

  init: async () => {
    try {
      const [appInfo, status, clients, hosts, devs, addrs] = await Promise.all([
        api.getAppInfo(),
        api.getStatus(),
        api.listClients(),
        api.scanLan(),
        api.listOutputDevices(),
        api.getLocalAddresses(),
      ]);

      const devNames = devs.map((d) => d.name);
      const defaultDev = devs.find((d) => d.is_default)?.name || devNames[0] || "";

      set({
        appInfo,
        status,
        mode: status.mode,
        view: status.mode === "idle" ? "idle" : status.mode,
        isPlaying: status.is_playing,
        playbackState: status.is_playing ? "playing" : "stopped",
        clients,
        discoveredHosts: hosts,
        outputDevices: devs,
        audioDevices: devNames.length > 0 ? devNames : get().audioDevices,
        selectedOutputDevice: defaultDev,
        selectedAudioDevice: defaultDev,
        localAddresses: addrs,
      });

      // Subscriptions
      api.subscribeStatus((st) => {
        set({
          status: st,
          mode: st.mode,
          isPlaying: st.is_playing,
          playbackState: st.is_playing ? "playing" : "stopped",
          view: st.mode === "idle" && get().view !== "idle" && get().view !== "matrix" ? "idle" : get().view,
        });
      });

      api.subscribeClients((clients) => {
        set({ clients });
      });

      api.subscribeHostTelemetry((t) => {
        set({
          hostTelemetry: t,
          isPlaying: t.is_playing,
          playbackState: t.is_playing ? "playing" : "paused",
          hostUptimeSeconds: t.uptime_secs,
        });
      });

      api.subscribeClientTelemetry((t) => {
        set({ clientTelemetry: t });
      });

      api.subscribeLanHosts((h) => {
        const existing = get().discoveredHosts;
        if (!existing.some((x) => x.address === h.address)) {
          set({ discoveredHosts: [...existing, h] });
        }
      });
    } catch (e) {
      set({ errorBanner: `Initialization error: ${e}` });
    }
  },

  setView: (view: AppView) => {
    set({ view });
  },

  pickFile: async () => {
    try {
      const path = await api.pickAudioFile();
      if (!path) return;
      const info = await api.getAudioFileInfo(path);
      set({ selectedFile: info, audioFile: info, errorBanner: null });
    } catch (e) {
      set({ errorBanner: `Error picking file: ${e}` });
    }
  },

  auditionToggle: async () => {
    const { isAuditioning, selectedFile } = get();
    if (!selectedFile) return;
    try {
      if (isAuditioning) {
        await api.stopAudition();
        set({ isAuditioning: false });
      } else {
        await api.auditionAudioFile(selectedFile.file_path);
        set({ isAuditioning: true });
      }
    } catch (e) {
      set({ errorBanner: `Audition error: ${e}` });
    }
  },

  setTargetAddress: (targetAddress: string) => {
    set({ targetAddress, targetHostAddress: targetAddress });
  },

  setTargetHostAddress: (targetHostAddress: string) => {
    set({ targetAddress: targetHostAddress, targetHostAddress });
  },

  startHosting: async () => {
    const file = get().selectedFile;
    if (!file) {
      set({ errorBanner: "Please select a WAV file first" });
      return;
    }
    try {
      await api.startHost(file.file_path);
      set({ mode: "host", view: "host", isPlaying: true, playbackState: "playing", errorBanner: null });
    } catch (e) {
      set({ errorBanner: `Host Start Error: ${e}` });
    }
  },

  stopHosting: async () => {
    try {
      await api.stopHost();
      set({ mode: "idle", view: "idle", isPlaying: false, playbackState: "stopped", errorBanner: null });
    } catch (e) {
      set({ errorBanner: `Stop Host Error: ${e}` });
    }
  },

  connectClient: async (addr?: string) => {
    const hostStr = addr || get().targetAddress;
    if (!hostStr.trim()) {
      set({ errorBanner: "Please specify target host address" });
      return;
    }
    try {
      await api.connectClient(hostStr);
      set({
        mode: "client",
        view: "client",
        targetAddress: hostStr,
        targetHostAddress: hostStr,
        errorBanner: null,
      });
    } catch (e) {
      set({ errorBanner: `Connection Error: ${e}` });
    }
  },

  disconnectClient: async () => {
    try {
      await api.disconnectClient();
      set({ mode: "idle", view: "idle", errorBanner: null });
    } catch (e) {
      set({ errorBanner: `Disconnect Error: ${e}` });
    }
  },

  togglePlay: async () => {
    const isPlaying = get().isPlaying;
    try {
      if (isPlaying) {
        await api.pause();
        set({ isPlaying: false, playbackState: "paused" });
      } else {
        await api.play();
        set({ isPlaying: true, playbackState: "playing" });
      }
    } catch (e) {
      set({ errorBanner: `Transport Error: ${e}` });
    }
  },

  stopPlayback: async () => {
    try {
      await api.stopPlayback();
      set({ isPlaying: false, playbackState: "stopped" });
    } catch (e) {
      set({ errorBanner: `Stop Error: ${e}` });
    }
  },

  toggleLoop: async () => {
    const next = !get().isLooping;
    try {
      await api.setLoop(next);
      set({ isLooping: next, loopEnabled: next });
    } catch (e) {
      set({ errorBanner: `Loop Error: ${e}` });
    }
  },

  setLoop: async (enabled: boolean) => {
    try {
      await api.setLoop(enabled);
      set({ isLooping: enabled, loopEnabled: enabled });
    } catch (e) {
      set({ errorBanner: `Loop Error: ${e}` });
    }
  },

  setMasterGain: async (db: number) => {
    try {
      await api.setMasterGain(db);
      set({ masterGainDb: db, masterGain: db });
    } catch (e) {
      set({ errorBanner: `Master Gain Error: ${e}` });
    }
  },

  setClientVolume: async (clientIdOrVol: string | number, vol?: number) => {
    if (typeof clientIdOrVol === "string" && typeof vol === "number") {
      try {
        await api.setClientVolume(clientIdOrVol, vol);
        const updated = get().clients.map((c) =>
          c.id === clientIdOrVol ? { ...c, volume: vol, muted: vol === 0 ? true : c.muted } : c
        );
        set({ clients: updated });
      } catch (e) {
        set({ errorBanner: `Client Volume Error: ${e}` });
      }
    } else if (typeof clientIdOrVol === "number") {
      try {
        await api.setClientOutputVolume(clientIdOrVol);
        set({ clientVolume: clientIdOrVol, clientMuted: clientIdOrVol === 0 });
      } catch (e) {
        set({ errorBanner: `Client Volume Error: ${e}` });
      }
    }
  },

  setClientMute: async (clientId: string, muted: boolean) => {
    try {
      await api.setClientMute(clientId, muted);
      const updated = get().clients.map((c) =>
        c.id === clientId ? { ...c, muted, status: muted ? "muted" : "locked" } : c
      );
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Client Mute Error: ${e}` });
    }
  },

  setClientMuted: async (muted: boolean) => {
    try {
      await api.setClientOutputMute(muted);
      set({ clientMuted: muted });
    } catch (e) {
      set({ errorBanner: `Client Mute Error: ${e}` });
    }
  },

  kickClient: async (clientId: string) => {
    try {
      await api.kickClient(clientId);
      set({ clients: get().clients.filter((c) => c.id !== clientId) });
    } catch (e) {
      set({ errorBanner: `Kick Error: ${e}` });
    }
  },

  setClientDelay: async (clientId: string, delayMs: number) => {
    try {
      await api.setClientDelay(clientId, delayMs);
      const updated = get().clients.map((c) => (c.id === clientId ? { ...c, delay_ms: delayMs } : c));
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Delay Trim Error: ${e}` });
    }
  },

  setClientChannelMode: async (clientId: string, mode: string) => {
    try {
      await api.setClientChannelMode(clientId, mode);
      const updated = get().clients.map((c) => (c.id === clientId ? { ...c, channel_mode: mode } : c));
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Channel Mode Error: ${e}` });
    }
  },

  setClientPhaseInvert: async (clientId: string, inverted: boolean) => {
    try {
      await api.setClientPhaseInvert(clientId, inverted);
      const updated = get().clients.map((c) => (c.id === clientId ? { ...c, phase_inverted: inverted } : c));
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Phase Invert Error: ${e}` });
    }
  },

  setClientBalance: async (clientId: string, balance: number) => {
    try {
      await api.setClientBalance(clientId, balance);
      const updated = get().clients.map((c) => (c.id === clientId ? { ...c, balance } : c));
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Balance Error: ${e}` });
    }
  },

  setClientSolo: async (clientId: string, solo: boolean) => {
    try {
      await api.setClientSolo(clientId, solo);
      const updated = get().clients.map((c) =>
        c.id === clientId ? { ...c, solo, muted: false } : { ...c, muted: solo ? true : c.muted }
      );
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Solo Error: ${e}` });
    }
  },

  sendTestTone: async (clientId: string) => {
    try {
      await api.sendTestTone(clientId);
    } catch (e) {
      set({ errorBanner: `Test Tone Error: ${e}` });
    }
  },

  runCalibration: async () => {
    try {
      const res = await api.runCalibration();
      set({ clients: res.measured_delays });
    } catch (e) {
      set({ errorBanner: `Calibration Error: ${e}` });
    }
  },

  resetMatrix: async () => {
    try {
      await api.resetMatrix();
      const updated = await api.listClients();
      set({ clients: updated });
    } catch (e) {
      set({ errorBanner: `Reset Error: ${e}` });
    }
  },

  saveMatrixPreset: (slot: number) => {
    set({ activeMatrixPreset: slot });
    try {
      localStorage.setItem(`syncspeaker_matrix_preset_${slot}`, JSON.stringify(get().matrixSettings));
    } catch {
      // ignore
    }
  },

  loadMatrixPreset: (slot: number) => {
    set({ activeMatrixPreset: slot });
    try {
      const saved = localStorage.getItem(`syncspeaker_matrix_preset_${slot}`);
      if (saved) {
        const parsed = JSON.parse(saved);
        set({ matrixSettings: parsed });
      }
    } catch {
      // ignore
    }
  },

  refreshHosts: async () => {
    try {
      const hosts = await api.scanLan();
      set({ discoveredHosts: hosts });
    } catch (e) {
      set({ errorBanner: `LAN Scan Error: ${e}` });
    }
  },

  setClientOutputVolume: async (vol: number) => {
    try {
      await api.setClientOutputVolume(vol);
      set({ clientVolume: vol, clientMuted: vol === 0 });
    } catch (e) {
      set({ errorBanner: `Client Volume Error: ${e}` });
    }
  },

  setClientOutputMute: async (muted: boolean) => {
    try {
      await api.setClientOutputMute(muted);
      set({ clientMuted: muted });
    } catch (e) {
      set({ errorBanner: `Client Mute Error: ${e}` });
    }
  },

  setOutputDevice: async (dev: string) => {
    try {
      await api.setOutputDevice(dev);
      set({ selectedOutputDevice: dev, selectedAudioDevice: dev });
    } catch (e) {
      set({ errorBanner: `Output Device Error: ${e}` });
    }
  },

  setSelectedAudioDevice: async (dev: string) => {
    try {
      await api.setOutputDevice(dev);
      set({ selectedOutputDevice: dev, selectedAudioDevice: dev });
    } catch (e) {
      set({ errorBanner: `Output Device Error: ${e}` });
    }
  },

  updateClientMatrix: (clientId: string, setting: Partial<ClientMatrixSetting>) => {
    const current = get().matrixSettings[clientId] || {
      delay_ms: 0.0,
      channel_mode: "Stereo",
      phase_invert: false,
      balance: 0,
      solo: false,
      mute: false,
    };
    set({
      matrixSettings: {
        ...get().matrixSettings,
        [clientId]: { ...current, ...setting },
      },
    });
  },

  setAllMatrixSettings: (settings: Record<string, ClientMatrixSetting>) => {
    set({ matrixSettings: settings });
  },

  showConfirm: (dialog: ConfirmDialog) => {
    set({ confirmDialog: dialog });
  },

  hideConfirm: () => {
    set({ confirmDialog: null });
  },

  setConfirmModal: (modal: ConfirmModalState | null) => {
    if (modal && modal.isOpen) {
      set({
        confirmDialog: {
          title: modal.title,
          message: modal.message,
          confirmLabel: modal.confirmLabel,
          isDestructive: modal.isDestructive,
          onConfirm: modal.onConfirm,
        },
      });
    } else {
      set({ confirmDialog: null });
    }
  },

  setError: (msg: string | null) => {
    set({ errorBanner: msg });
  },
}));
