import { create } from "zustand";
import * as api from "../lib/api";
import type {
  AppInfo,
  AppStatus,
  AudioDevices,
  AudioFileInfo,
  ChannelMode,
  ClientSpeakerInfo,
  ClientTelemetry,
  DiscoveredHostInfo,
  EqSettings,
  HostTelemetry,
  MusicAppState,
  OutputDeviceInfo,
  QueueSnapshot,
  SpeakerSettings,
  Transport,
} from "../lib/api";

export type View = "engine" | "dj" | "matrix" | "queue" | "community" | "telemetry";
export type HostTab = "sound" | "file";

export interface Notice {
  kind: "error" | "info";
  text: string;
  action?: {
    label: string;
    onClick: () => void | Promise<void>;
  };
}

export interface Confirm {
  title: string;
  message: string;
  confirmLabel: string;
  destructive?: boolean;
  onConfirm: () => void | Promise<void>;
}

/** Devices that carry a computer's own sound back in; never play into them */
export const isLoopback = (name: string) =>
  /blackhole|loopback|soundflower|vb-audio|vb-cable|cable (in|out)put|voicemeeter|monitor of|unison system audio|syncspeaker system audio/i.test(
    name,
  );

// ── Speaker settings remembered across sessions, by speaker name ─────────

type Remembered = Omit<SpeakerSettings, "muted"> & { muted: boolean };
const SPEAKERS_KEY = "unison.speakers";
const presetKey = (slot: number) => `unison.preset.${slot}`;

function readJson<T>(key: string): T | null {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

function writeJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage full or unavailable: remembering is a convenience only
  }
}

const settingsOf = (c: ClientSpeakerInfo): Remembered => ({
  volume: c.volume,
  muted: c.muted,
  channel_mode: c.channel_mode,
  delay_ms: c.delay_ms,
  phase_inverted: c.phase_inverted,
  balance: c.balance,
});

function remember(client: ClientSpeakerInfo) {
  const all = readJson<Record<string, Remembered>>(SPEAKERS_KEY) ?? {};
  all[client.name] = settingsOf(client);
  writeJson(SPEAKERS_KEY, all);
}

/** Send whatever differs between `want` and what the speaker has now */
async function applySettings(client: ClientSpeakerInfo, want: Remembered) {
  const jobs: Promise<void>[] = [];
  if (want.volume !== client.volume) jobs.push(api.setClientVolume(client.id, want.volume));
  if (want.muted !== client.muted) jobs.push(api.setClientMute(client.id, want.muted));
  if (want.channel_mode !== client.channel_mode) jobs.push(api.setClientChannelMode(client.id, want.channel_mode));
  if (want.delay_ms !== client.delay_ms) jobs.push(api.setClientDelay(client.id, want.delay_ms));
  if (want.phase_inverted !== client.phase_inverted) jobs.push(api.setClientPhaseInvert(client.id, want.phase_inverted));
  if (want.balance !== client.balance) jobs.push(api.setClientBalance(client.id, want.balance));
  await Promise.all(jobs);
}

// ── Store ────────────────────────────────────────────────────────────────

export interface AppState {
  appInfo: AppInfo | null;
  status: AppStatus | null;
  devices: AudioDevices | null;
  outputDevices: OutputDeviceInfo[];
  localAddresses: string[];
  view: View;

  // Hosting form
  hostTab: HostTab;
  soundSource: string;
  customCode: string;
  internet: boolean;
  encrypted: boolean;
  useOpus: boolean;
  opusBitrateKbps: number;
  relayUrl: string;
  hostOutput: string;
  file: AudioFileInfo | null;
  audition: Transport | null;

  // Joining form
  joinInput: string;
  joinOutput: string;
  discovered: DiscoveredHostInfo[];
  scanning: boolean;

  // Live session data
  clients: ClientSpeakerInfo[];
  hostTelemetry: HostTelemetry | null;
  clientTelemetry: ClientTelemetry | null;
  queue: QueueSnapshot;
  hostNowPlaying: api.NowPlayingInfo | null;
  musicApps: MusicAppState[];
  speakerZones: Record<string, string>;

  busy: string | null;
  notice: Notice | null;
  confirm: Confirm | null;
  restored: string[];
  activePreset: number | null;
  showOnboarding: boolean;

  // Audio & EQ
  eqSettings: EqSettings;
  localMonitor: boolean;
  systemVolume: number;
  systemMuted: boolean;

  // Embedded YouTube player state
  ytPlayer: {
    active: boolean;
    videoId: string;
    title: string;
    fallbackUrl: string;
    playing: boolean;
    positionMs: number;
    durationMs: number;
    embedError: string | null;
  };

  init: () => Promise<void>;
  setView: (view: View) => void;
  set: (patch: Partial<AppState>) => void;
  setNotice: (notice: Notice | null) => void;
  fail: (error: unknown) => void;
  ask: (confirm: Confirm) => void;
  closeConfirm: () => void;

  refreshDevices: () => Promise<void>;
  scan: () => Promise<void>;
  chooseFile: () => Promise<void>;
  useFile: (path: string) => Promise<void>;
  toggleAudition: () => Promise<void>;
  startHosting: () => Promise<void>;
  join: (input?: string) => Promise<void>;
  stop: () => Promise<void>;
  copyCode: () => Promise<boolean>;

  togglePlay: () => Promise<void>;
  stopPlayback: () => Promise<void>;
  seek: (ms: number) => Promise<void>;
  setLoop: (on: boolean) => Promise<void>;
  setGain: (db: number) => Promise<void>;
  routeSound: () => Promise<void>;
  restoreSound: () => Promise<void>;

  speaker: (id: string, change: Partial<Remembered> & { solo?: boolean }) => Promise<void>;
  removeSpeaker: (id: string) => Promise<void>;
  testTone: (id: string) => Promise<void>;
  autoAlign: () => Promise<void>;
  resetMatrix: () => Promise<void>;
  savePreset: (slot: number) => void;
  loadPreset: (slot: number) => Promise<void>;
  hasPreset: (slot: number) => boolean;

  setLocalVolume: (volume: number) => Promise<void>;
  setLocalMute: (muted: boolean) => Promise<void>;
  setTrim: (ms: number) => Promise<void>;
  setOutput: (device: string) => Promise<void>;

  addToQueue: (filePath?: string) => Promise<void>;
  addMusicTrackToQueue: (track: api.MusicTrackInfo) => Promise<boolean>;
  removeFromQueue: (id: string) => Promise<void>;
  moveInQueue: (fromIndex: number, toIndex: number) => Promise<void>;
  queueNext: () => Promise<void>;
  queuePrev: () => Promise<void>;
  queueJump: (id: string) => Promise<void>;
  queueClear: () => Promise<void>;
  remoteControl: (action: api.RemoteControlCommand) => Promise<void>;
  refreshMusicApps: () => Promise<void>;
  controlMusicApp: (appName: string, action: "play_pause" | "next" | "prev") => Promise<void>;
  seekMusicApp: (appName: string, positionMs: number) => Promise<void>;
  setSpeakerZone: (speakerName: string, zone: string) => void;
  setZoneMute: (zone: string, muted: boolean) => Promise<void>;
  setZoneVolume: (zone: string, volume: number) => Promise<void>;
  setShowOnboarding: (open: boolean) => void;
  setEqSettings: (next: EqSettings) => Promise<void>;
  toggleLocalMonitor: () => Promise<void>;
  refreshSystemVolume: () => Promise<void>;
  setSystemVolume: (volume: number) => Promise<void>;
  setSystemMuted: (muted: boolean) => Promise<void>;
  setYtPlayer: (patch: Partial<AppState["ytPlayer"]>) => void;
  clearYtPlayer: () => void;
}

let auditionTimer: ReturnType<typeof setInterval> | null = null;
let unlistenFns: Array<() => void> = [];
let listenersBound = false;

const ONBOARDED_KEY = "unison.onboarded";
const RELAY_URL_KEY = "unison.relayUrl";
const ZONES_KEY = "unison.zones";
const EQ_KEY = "unison.eq";

const DEFAULT_EQ: EqSettings = { low_db: 0, mid_db: 0, high_db: 0, limiter_enabled: false };
const savedEq = readJson<EqSettings>(EQ_KEY);

export const useAppStore = create<AppState>((set, get) => ({
  appInfo: null,
  status: null,
  devices: null,
  outputDevices: [],
  localAddresses: [],
  view: "engine",

  hostTab: "sound",
  soundSource: "",
  customCode: "",
  internet: false,
  encrypted: true,
  useOpus: true,
  opusBitrateKbps: 128,
  relayUrl: typeof localStorage !== "undefined" ? localStorage.getItem(RELAY_URL_KEY) ?? "" : "",
  hostOutput: "",
  file: null,
  audition: null,

  joinInput: "",
  joinOutput: "",
  discovered: [],
  scanning: false,

  clients: [],
  hostTelemetry: null,
  clientTelemetry: null,
  queue: { items: [], current_id: null },
  hostNowPlaying: null,
  musicApps: [],
  speakerZones: readJson<Record<string, string>>(ZONES_KEY) ?? {},

  busy: null,
  notice: null,
  confirm: null,
  restored: [],
  activePreset: null,
  showOnboarding: typeof localStorage !== "undefined" ? localStorage.getItem(ONBOARDED_KEY) !== "1" : false,

  eqSettings: savedEq ?? DEFAULT_EQ,
  localMonitor: false,
  systemVolume: 70,
  systemMuted: false,

  ytPlayer: {
    active: false,
    videoId: "",
    title: "",
    fallbackUrl: "",
    playing: false,
    positionMs: 0,
    durationMs: 0,
    embedError: null,
  },

  init: async () => {
    try {
      const [appInfo, status, addresses] = await Promise.all([
        api.getAppInfo(),
        api.getStatus(),
        api.getLocalAddresses(),
      ]);
      set({ appInfo, status, localAddresses: addresses });
    } catch (e) {
      get().fail(e);
    }
    await get().refreshDevices();

    if (!listenersBound) {
      listenersBound = true;
      try {
        const registered = await Promise.all([
          api.onStatus((status) => {
            const was = get().status?.mode;
            set({ status });
            if (status.mode === "idle" && was && was !== "idle" && was !== "starting") {
              // The session ended (stopped here, host gone, or removed)
              set({
                clients: [],
                hostTelemetry: null,
                clientTelemetry: null,
                queue: { items: [], current_id: null },
                hostNowPlaying: null,
              });
            }
          }),
          api.onQueue((queue) => set({ queue })),
          api.onNowPlaying((hostNowPlaying) => set({ hostNowPlaying })),
          api.onLocalMonitor((localMonitor) => set({ localMonitor })),
          api.onClients((clients) => {
            set({ clients });
            // Speakers that come back get the settings they had last time
            const remembered = readJson<Record<string, Remembered>>(SPEAKERS_KEY) ?? {};
            for (const client of clients) {
              if (get().restored.includes(client.id)) continue;
              set({ restored: [...get().restored, client.id] });
              const want = remembered[client.name];
              if (want) applySettings(client, want).catch(get().fail);
            }
          }),
          api.onHostTelemetry((hostTelemetry) => set({ hostTelemetry })),
          api.onClientTelemetry((clientTelemetry) => set({ clientTelemetry })),
          api.onLanHost((host) => {
            const others = get().discovered.filter((h) => h.code !== host.code);
            set({ discovered: [...others, host] });
          }),
        ]);
        unlistenFns.forEach((fn) => fn());
        unlistenFns = registered;
      } catch (e) {
        listenersBound = false;
        get().fail(e);
      }
    }

    get().scan();
  },

  setView: (view) => set({ view }),
  set: (patch) => set(patch),
  setNotice: (notice) => set({ notice }),
  fail: (error) => set({ notice: { kind: "error", text: api.errorText(error) } }),
  ask: (confirm) => set({ confirm }),
  closeConfirm: () => set({ confirm: null }),

  refreshDevices: async () => {
    try {
      const [devices, outputDevices] = await Promise.all([api.listAudioDevices(), api.listOutputDevices()]);
      // Play through real speakers, never back into a loopback device
      const speakers =
        outputDevices.find((d) => d.is_default && !isLoopback(d.name) && !/multi-output/i.test(d.name))?.name ??
        outputDevices.find((d) => !isLoopback(d.name) && !/multi-output/i.test(d.name))?.name ??
        outputDevices[0]?.name ??
        "";
      set({
        devices,
        outputDevices,
        soundSource: get().soundSource || devices.recommended_source || "",
        hostOutput: get().hostOutput || speakers,
        joinOutput: get().joinOutput || speakers,
      });
    } catch (e) {
      get().fail(e);
    }
  },

  scan: async () => {
    if (get().scanning) return;
    set({ scanning: true, discovered: [] });
    try {
      const found = await api.scanLan();
      set({ discovered: found });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ scanning: false });
    }
  },

  chooseFile: async () => {
    try {
      const path = await api.pickAudioFile();
      if (path) await get().useFile(path);
    } catch (e) {
      get().fail(e);
    }
  },

  useFile: async (path) => {
    try {
      const file = await api.getAudioFileInfo(path);
      set({ file, hostTab: "file", notice: null });
    } catch (e) {
      get().fail(e);
    }
  },

  toggleAudition: async () => {
    const { audition, file, hostOutput } = get();
    if (auditionTimer) clearInterval(auditionTimer);
    auditionTimer = null;
    if (audition) {
      await api.stopAudition().catch(get().fail);
      set({ audition: null });
      return;
    }
    if (!file) return;
    try {
      await api.auditionAudioFile(file.file_path, hostOutput || null);
      set({ audition: await api.getAudition() });
      auditionTimer = setInterval(async () => {
        const now = await api.getAudition().catch(() => null);
        set({ audition: now });
        if (!now?.playing && auditionTimer) {
          clearInterval(auditionTimer);
          auditionTimer = null;
          set({ audition: null });
        }
      }, 400);
    } catch (e) {
      get().fail(e);
    }
  },

  startHosting: async () => {
    const { hostTab, soundSource, file, customCode, internet, encrypted, useOpus, opusBitrateKbps, relayUrl, hostOutput } = get();
    if (hostTab === "file" && !file) {
      set({ notice: { kind: "error", text: "Choose an audio file to share first." } });
      return;
    }
    if (relayUrl.trim()) localStorage.setItem(RELAY_URL_KEY, relayUrl.trim());
    else localStorage.removeItem(RELAY_URL_KEY);
    if (auditionTimer) clearInterval(auditionTimer);
    set({ busy: "host", notice: null, audition: null, restored: [] });
    try {
      await api.startHost({
        code: customCode.trim() || null,
        inputDevice: hostTab === "sound" ? soundSource || null : null,
        filePath: hostTab === "file" ? file!.file_path : null,
        outputDevice: hostOutput || null,
        internet,
        encrypted,
        useOpus,
        opusBitrateKbps,
        relayUrl: relayUrl.trim() || null,
      });
      const currentEq = get().eqSettings;
      api.setEqSettings(currentEq).catch(() => {});
      set({ status: await api.getStatus(), view: "engine" });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },

  join: async (input) => {
    const text = (input ?? get().joinInput).trim();
    if (!text) {
      set({ notice: { kind: "error", text: "Enter the session code shown on the host computer." } });
      return;
    }
    if (auditionTimer) clearInterval(auditionTimer);
    set({ busy: "join", notice: null, audition: null, joinInput: text });
    const { relayUrl } = get();
    if (relayUrl.trim()) localStorage.setItem(RELAY_URL_KEY, relayUrl.trim());
    else localStorage.removeItem(RELAY_URL_KEY);
    try {
      const summary = await api.joinSession(text, get().joinOutput || null, relayUrl.trim() || null);
      set({ status: await api.getStatus(), view: "engine", notice: { kind: "info", text: summary } });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },

  stop: async () => {
    set({ busy: "stop" });
    try {
      await api.stopSession();
      set({ status: await api.getStatus(), clients: [], hostTelemetry: null, clientTelemetry: null, view: "engine" });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },

  copyCode: async () => {
    const code = get().status?.host?.code ?? get().status?.client?.code;
    if (!code) return false;
    try {
      await api.copyText(code);
      return true;
    } catch (e) {
      get().fail(e);
      return false;
    }
  },

  togglePlay: async () => {
    const playing = get().status?.host?.transport?.playing;
    try {
      await (playing ? api.pause() : api.play());
      set({ status: await api.getStatus() });
    } catch (e) {
      get().fail(e);
    }
  },
  stopPlayback: async () => {
    try {
      await api.stopPlayback();
      set({ status: await api.getStatus() });
    } catch (e) {
      get().fail(e);
    }
  },
  seek: async (ms) => {
    try {
      await api.seek(ms);
    } catch (e) {
      get().fail(e);
    }
  },
  setLoop: async (on) => {
    try {
      await api.setLoop(on);
      set({ status: await api.getStatus() });
    } catch (e) {
      get().fail(e);
    }
  },
  setGain: async (db) => {
    try {
      await api.setMasterGain(db);
    } catch (e) {
      get().fail(e);
    }
  },
  routeSound: async () => {
    set({ busy: "route" });
    try {
      await api.routeSystemSound();
      set({ status: await api.getStatus() });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },
  restoreSound: async () => {
    set({ busy: "route" });
    try {
      await api.restoreSystemSound();
      set({ status: await api.getStatus() });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },

  speaker: async (id, change) => {
    const client = get().clients.find((c) => c.id === id);
    if (!client) return;
    // Show the change at once; the next update from the host confirms it
    const updated: ClientSpeakerInfo = { ...client, ...change } as ClientSpeakerInfo;
    set({ clients: get().clients.map((c) => (c.id === id ? updated : c)), activePreset: null });
    try {
      const jobs: Promise<void>[] = [];
      if (change.volume !== undefined) jobs.push(api.setClientVolume(id, change.volume));
      if (change.muted !== undefined) jobs.push(api.setClientMute(id, change.muted));
      if (change.channel_mode !== undefined) jobs.push(api.setClientChannelMode(id, change.channel_mode as ChannelMode));
      if (change.delay_ms !== undefined) jobs.push(api.setClientDelay(id, change.delay_ms));
      if (change.phase_inverted !== undefined) jobs.push(api.setClientPhaseInvert(id, change.phase_inverted));
      if (change.balance !== undefined) jobs.push(api.setClientBalance(id, change.balance));
      if (change.solo !== undefined) jobs.push(api.setClientSolo(id, change.solo));
      await Promise.all(jobs);
      remember(updated);
    } catch (e) {
      get().fail(e);
    }
  },
  removeSpeaker: async (id) => {
    try {
      await api.kickClient(id);
      set({ clients: get().clients.filter((c) => c.id !== id) });
    } catch (e) {
      get().fail(e);
    }
  },
  testTone: async (id) => {
    try {
      await api.sendTestTone(id);
    } catch (e) {
      get().fail(e);
    }
  },
  autoAlign: async () => {
    if (get().status?.mode !== "host") {
      set({ notice: { kind: "error", text: "Auto-align works while hosting, with speakers joined." } });
      return;
    }
    set({ busy: "align" });
    try {
      const result = await api.runCalibration();
      set({
        clients: result.measured_delays,
        notice: { kind: result.success ? "info" : "error", text: result.message },
      });
      result.measured_delays.forEach(remember);
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },
  resetMatrix: async () => {
    try {
      await api.resetMatrix();
      const clients = await api.listClients();
      set({ clients, activePreset: null });
      clients.forEach(remember);
    } catch (e) {
      get().fail(e);
    }
  },
  savePreset: (slot) => {
    const snapshot: Record<string, Remembered> = {};
    for (const c of get().clients) snapshot[c.name] = settingsOf(c);
    writeJson(presetKey(slot), snapshot);
    set({ activePreset: slot, notice: { kind: "info", text: `Saved preset ${slot} for ${get().clients.length} speakers.` } });
  },
  loadPreset: async (slot) => {
    const preset = readJson<Record<string, Remembered>>(presetKey(slot));
    if (!preset) {
      set({ notice: { kind: "error", text: `Preset ${slot} is empty. Save one first.` } });
      return;
    }
    const matched = get().clients.filter((c) => preset[c.name]);
    try {
      await Promise.all(matched.map((c) => applySettings(c, preset[c.name])));
      set({
        activePreset: slot,
        notice: { kind: "info", text: `Loaded preset ${slot} for ${matched.length} of ${get().clients.length} speakers.` },
      });
    } catch (e) {
      get().fail(e);
    }
  },
  hasPreset: (slot) => readJson(presetKey(slot)) !== null,

  setLocalVolume: async (volume) => {
    try {
      await api.setClientOutputVolume(volume);
    } catch (e) {
      get().fail(e);
    }
  },
  setLocalMute: async (muted) => {
    try {
      await api.setClientOutputMute(muted);
    } catch (e) {
      get().fail(e);
    }
  },
  setTrim: async (ms) => {
    try {
      await api.setSyncTrim(Math.round(ms));
    } catch (e) {
      get().fail(e);
    }
  },
  setOutput: async (device) => {
    set({ busy: "output" });
    try {
      await api.setOutputDevice(device);
      const match = get().outputDevices.find((d) => d.name === device);
      set({
        status: await api.getStatus(),
        notice: match?.is_bluetooth
          ? {
              kind: "info",
              text: `Switched output to Bluetooth speaker "${device}". If it trails other speakers, try ~${match.suggested_delay_ms ?? 150} ms delay alignment.`,
            }
          : null,
      });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },

  addToQueue: async (filePath) => {
    try {
      const path = filePath ?? (await api.pickAudioFile());
      if (!path) return;
      set({ busy: "queue" });
      const queue = await api.queueAddFile(path);
      set({ queue, notice: null });
    } catch (e) {
      get().fail(e);
    } finally {
      set({ busy: null });
    }
  },
  addMusicTrackToQueue: async (track) => {
    set({ busy: "queue" });
    try {
      const queue = await api.queueAddMusicTrack(track);
      set({ queue, notice: null });
      return true;
    } catch (e) {
      get().fail(e);
      return false;
    } finally {
      set({ busy: null });
    }
  },
  removeFromQueue: async (id) => {
    try {
      await api.queueRemove(id);
    } catch (e) {
      get().fail(e);
    }
  },
  moveInQueue: async (fromIndex, toIndex) => {
    try {
      await api.queueMove(fromIndex, toIndex);
    } catch (e) {
      get().fail(e);
    }
  },
  queueNext: async () => {
    try {
      await api.queueAction({ action: "next" });
      set({ queue: await api.getQueue() });
      setTimeout(() => get().refreshMusicApps(), 350);
    } catch (e) {
      get().fail(e);
    }
  },
  queuePrev: async () => {
    try {
      await api.queueAction({ action: "prev" });
      set({ queue: await api.getQueue() });
      setTimeout(() => get().refreshMusicApps(), 350);
    } catch (e) {
      get().fail(e);
    }
  },
  queueJump: async (id) => {
    try {
      await api.queueAction({ action: "jump", id });
      set({ queue: await api.getQueue() });
      setTimeout(() => get().refreshMusicApps(), 350);
    } catch (e) {
      get().fail(e);
    }
  },
  queueClear: async () => {
    try {
      await api.queueAction({ action: "clear" });
    } catch (e) {
      get().fail(e);
    }
  },
  remoteControl: async (action) => {
    try {
      await api.remoteControl(action);
    } catch (e) {
      get().fail(e);
    }
  },
  refreshMusicApps: async () => {
    try {
      const musicApps = await api.getMusicAppsState();
      set({ musicApps });
    } catch {
      // Ignore outside macOS / permission denied
    }
  },
  controlMusicApp: async (appName, action) => {
    try {
      await api.controlMusicApp(appName, action);
      setTimeout(() => get().refreshMusicApps(), 300);
    } catch (e) {
      get().fail(e);
    }
  },
  seekMusicApp: async (appName, positionMs) => {
    try {
      await api.seekMusicApp(appName, positionMs);
      setTimeout(() => get().refreshMusicApps(), 250);
    } catch (e) {
      get().fail(e);
    }
  },
  setSpeakerZone: (speakerName, zone) => {
    const next = { ...get().speakerZones };
    if (zone.trim()) next[speakerName] = zone.trim();
    else delete next[speakerName];
    writeJson(ZONES_KEY, next);
    set({ speakerZones: next });
  },
  setZoneMute: async (zone, muted) => {
    const members = get().clients.filter((c) => (get().speakerZones[c.name] || "Unassigned") === zone);
    try {
      await Promise.all(members.map((c) => get().speaker(c.id, { muted })));
    } catch (e) {
      get().fail(e);
    }
  },
  setZoneVolume: async (zone, volume) => {
    const members = get().clients.filter((c) => (get().speakerZones[c.name] || "Unassigned") === zone);
    try {
      await Promise.all(members.map((c) => get().speaker(c.id, { volume })));
    } catch (e) {
      get().fail(e);
    }
  },
  setShowOnboarding: (open) => {
    if (!open && typeof localStorage !== "undefined") {
      localStorage.setItem(ONBOARDED_KEY, "1");
    }
    set({ showOnboarding: open });
  },
  setEqSettings: async (next) => {
    writeJson(EQ_KEY, next);
    set({ eqSettings: next });
    try {
      const applied = await api.setEqSettings(next);
      set({ eqSettings: applied });
    } catch (e) {
      get().fail(e);
    }
  },
  toggleLocalMonitor: async () => {
    const active = get().localMonitor;
    if (get().busy === "local_monitor") return;
    set({ busy: "local_monitor" });
    try {
      if (active) {
        await api.stopLocalMonitor();
        set({ localMonitor: false, hostTelemetry: null });
      } else {
        await api.startLocalMonitor(get().hostOutput || null);
        set({ localMonitor: true, notice: null });
      }
    } catch (e) {
      const text = api.errorText(e);
      const isPermissionError = /System Audio Recording/i.test(text);
      set({
        localMonitor: false,
        notice: {
          kind: "error",
          text,
          action: isPermissionError
            ? {
                label: "Open System Settings",
                onClick: () => {
                  api.openAudioPrivacySettings().catch(() => {});
                },
              }
            : undefined,
        },
      });
    } finally {
      if (get().busy === "local_monitor") set({ busy: null });
    }
  },
  refreshSystemVolume: async () => {
    try {
      const res = await api.getSystemVolume();
      if (res) set({ systemVolume: res[0], systemMuted: res[1] });
    } catch {
      // Ignore outside macOS
    }
  },
  setSystemVolume: async (volume) => {
    const v = Math.max(0, Math.min(100, Math.round(volume)));
    set({ systemVolume: v, systemMuted: v === 0 ? get().systemMuted : false });
    try {
      await api.setSystemVolume(v);
    } catch (e) {
      get().fail(e);
    }
  },
  setSystemMuted: async (muted) => {
    set({ systemMuted: muted });
    try {
      await api.setSystemMuted(muted);
    } catch (e) {
      get().fail(e);
    }
  },
  setYtPlayer: (patch) => set((s) => ({ ytPlayer: { ...s.ytPlayer, ...patch } })),
  clearYtPlayer: () =>
    set({
      ytPlayer: {
        active: false,
        videoId: "",
        title: "",
        fallbackUrl: "",
        playing: false,
        positionMs: 0,
        durationMs: 0,
        embedError: null,
      },
    }),
}));

// ── Small helpers shared by the screens ──────────────────────────────────

export const formatTime = (ms: number) => {
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
};

export const formatUptime = (secs: number) => {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  return [h, m, s].map((n) => String(n).padStart(2, "0")).join(":");
};

/** "48213" → "482 13", easier to read out and type */
export const spacedCode = (code: string) => {
  const split = Math.ceil(code.length / 2);
  return `${code.slice(0, split)} ${code.slice(split)}`;
};

export const dbLabel = (db: number) => (db <= -59.5 ? "-∞ dB" : `${db > 0 ? "+" : ""}${db.toFixed(1)} dB`);

export const musicSourceLabel = (src: string) => {
  if (src === "spotify") return "Spotify";
  if (src === "apple_music") return "Apple Music";
  if (src === "youtube_music") return "YT Music";
  if (src === "youtube_embed") return "YouTube Music";
  if (src === "youtube") return "YouTube";
  if (src === "soundcloud") return "SoundCloud";
  if (src === "vlc") return "VLC";
  if (src === "quicktime") return "QuickTime";
  if (src === "system_audio") return "System Audio";
  if (src === "file") return "Local File";
  if (src === "upload") return "Shared";
  if (src === "link") return "Link";
  return src;
};

/**
 * Pick the active macOS music app respecting the current Unison queue item so
 * pausing Apple Music or selecting a YT Music track never snaps back to Spotify.
 */
export const pickActiveMusicApp = (
  musicApps: MusicAppState[],
  currentQueueSource?: string | null,
): MusicAppState | null => {
  const preferred =
    currentQueueSource === "spotify"
      ? "Spotify"
      : currentQueueSource === "apple_music"
        ? "Music"
        : null;
  return (
    (preferred ? musicApps.find((a) => a.playing && a.app_name === preferred) : undefined) ??
    musicApps.find((a) => a.playing) ??
    (preferred ? musicApps.find((a) => a.running && a.app_name === preferred) : undefined) ??
    (currentQueueSource && !preferred ? null : musicApps.find((a) => a.running) ?? null)
  );
};
