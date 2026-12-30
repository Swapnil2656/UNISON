// Typed bridge to the Unison backend: every command and live event the
// interface uses, with the same shapes the Rust side sends.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";

// ── Shapes ───────────────────────────────────────────────────────────────

export interface AppInfo {
  version: string;
  platform: string;
  protocol_version: number;
  device_name: string;
  opus_available: boolean;
}

export interface SoundSource {
  id: string;
  label: string;
  /** Captured by the operating system itself: nothing to install */
  builtin: boolean;
}

export interface AudioDevices {
  /** Sources of this computer's own sound. Microphones are never listed. */
  sources: SoundSource[];
  recommended_source: string | null;
  output: string[];
  default_output: string | null;
}

export type DeviceTransport = "built_in" | "bluetooth" | "usb" | "air_play" | "hdmi" | "virtual" | "other";

export interface OutputDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  transport: DeviceTransport;
  is_bluetooth: boolean;
  suggested_delay_ms: number | null;
}

export interface QueueItem {
  id: string;
  title: string;
  file_name: string;
  duration_ms: number;
  added_by: string;
  added_by_id: string;
  source: string;
}

export interface QueueSnapshot {
  items: QueueItem[];
  current_id: string | null;
}

export type QueueCommand =
  | { action: "next" }
  | { action: "prev" }
  | { action: "jump"; id: string }
  | { action: "clear" };

export interface MusicAppState {
  app_name: string;
  running: boolean;
  playing: boolean;
  title: string | null;
  artist: string | null;
  album: string | null;
  duration_ms: number | null;
  position_ms: number | null;
  artwork_url: string | null;
  track_uri?: string | null;
}

export interface MusicTrackInfo {
  title: string;
  artist?: string | null;
  source: string;
  uri: string;
  duration_ms: number;
}

export interface EqSettings {
  low_db: number;
  mid_db: number;
  high_db: number;
  limiter_enabled: boolean;
}

export interface AcousticAlignResult {
  client_id: string;
  delay_ms: number;
  confidence: number;
  applied: boolean;
  message: string;
}

export type RelayState =
  | { state: "off" }
  | { state: "connecting" }
  | { state: "active" }
  | { state: "failed"; reason: string };

export interface Transport {
  file_name: string;
  playing: boolean;
  looping: boolean;
  position_ms: number;
  duration_ms: number;
}

export interface HostAudioStats {
  packets_sent: number;
  peak_left: number;
  peak_right: number;
  rms: number;
}

export type SourceKind = "system" | "device" | "file";

export interface HostStatus {
  code: string;
  speakers: { name: string; address: string }[];
  lan_addresses: string[];
  discoverable: boolean;
  discovery_error: string | null;
  input_device: string;
  output_device: string;
  system_output: string | null;
  can_route_system_sound: boolean;
  builtin_capture: boolean;
  /** This computer's speakers play the original live, ahead of the others (Windows) */
  original_stays_audible: boolean;
  restore_output: string | null;
  level: number;
  silent_ms: number;
  relay: RelayState;
  source_kind: SourceKind;
  transport: Transport | null;
  gain_db: number;
  monitor_delay_ms: number;
  audio: HostAudioStats;
  encrypted: boolean;
  codec: "opus" | "pcm";
  uptime_secs: number;
}

export type ChannelMode = "Stereo" | "Left" | "Right" | "Mono";

export interface SpeakerSettings {
  volume: number;
  muted: boolean;
  channel_mode: ChannelMode;
  delay_ms: number;
  phase_inverted: boolean;
  balance: number;
}

export interface ClientStatus {
  code: string;
  host_name: string;
  route: string;
  output_device: string;
  encrypted: boolean;
  local_volume: number;
  local_muted: boolean;
  connected: boolean;
  ended_reason: string | null;
  sync_state: string;
  ready: boolean;
  offset_ms: number;
  rtt_ms: number;
  drift_ms_per_sec: number;
  buffer_ms: number;
  packets_received: number;
  late_drops: number;
  trim_ms: number;
  settings: SpeakerSettings;
  output_latency_ms: number | null;
}

export interface AppStatus {
  mode: "idle" | "starting" | "host" | "client";
  host: HostStatus | null;
  client: ClientStatus | null;
}

export interface ClientSpeakerInfo {
  id: string;
  name: string;
  addr: string;
  platform: string;
  rtt_ms: number;
  volume: number;
  muted: boolean;
  channel_mode: ChannelMode;
  delay_ms: number;
  phase_inverted: boolean;
  balance: number;
  solo: boolean;
  status: "syncing" | "locked" | "muted";
  synced: boolean;
  output_latency_ms: number | null;
  buffer_ms: number;
  packets_received: number;
  packets_dropped: number;
}

export interface CalibrationResult {
  success: boolean;
  message: string;
  measured_delays: ClientSpeakerInfo[];
  host_delay_ms: number;
}

export interface DiscoveredHostInfo {
  name: string;
  address: string;
  port: number;
  code: string;
  protocol_version: number | null;
  compatible: boolean;
}

export interface AudioFileInfo {
  name: string;
  file_path: string;
  duration_ms: number;
  sample_rate: number;
  channels: number;
  bit_depth: number;
  file_size_bytes: number;
}

export interface HostTelemetry {
  packets_sent: number;
  buffer_health_pct: number;
  active_sockets: number;
  position_ms: number;
  duration_ms: number;
  level_db_per_channel: [number, number];
  rms_db: number;
  peak_db: number;
  sample_position: number;
  total_samples: number;
  is_playing: boolean;
  uptime_secs: number;
  spectrum: number[];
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
  output_latency_ms: number | null;
}

// ── App and devices ──────────────────────────────────────────────────────

export const getAppInfo = () => invoke<AppInfo>("get_app_info");
export const getStatus = () => invoke<AppStatus>("get_status");
export const listAudioDevices = () => invoke<AudioDevices>("list_audio_devices");
export const listOutputDevices = () => invoke<OutputDeviceInfo[]>("list_output_devices");
export const setOutputDevice = (deviceName: string) => invoke<void>("set_output_device", { deviceName });
export const getLocalAddresses = () => invoke<string[]>("get_local_addresses");

// ── Sessions ─────────────────────────────────────────────────────────────

export interface HostOptions {
  /** Your own code, or null to have one made up */
  code: string | null;
  /** A sound source id from `listAudioDevices`; ignored when `filePath` is set */
  inputDevice: string | null;
  /** Share an audio file (WAV, MP3, FLAC, OGG, M4A, AAC) instead of the computer's sound */
  filePath: string | null;
  outputDevice: string | null;
  /** Also reachable from other networks through the public relay */
  internet: boolean;
  /** Encrypt post-handshake audio & controls (X25519 + ChaCha20-Poly1305) */
  encrypted?: boolean;
  /** Compress audio with Opus for low Wi-Fi / relay bandwidth */
  useOpus?: boolean;
  opusBitrateKbps?: number;
  /** Optional custom WebSocket relay (wss://relay.example.com) for strict firewalls */
  relayUrl?: string | null;
}

/** Start hosting. Resolves to the session code. */
export const startHost = (options: HostOptions) => invoke<string>("start_host", { ...options });

/** Join with a session code, or CODE@ADDRESS */
export const joinSession = (input: string, outputDevice: string | null, relayUrl?: string | null) =>
  invoke<string>("join_session", { input, outputDevice, relayUrl: relayUrl || null });

/** Stop hosting or leave the session */
export const stopSession = () => invoke<void>("stop_session");

export const routeSystemSound = () => invoke<void>("route_system_sound");
export const restoreSystemSound = () => invoke<void>("restore_system_sound");

/** This speaker's own timing adjustment, in ms (positive plays later) */
export const setSyncTrim = (trimMs: number) => invoke<number>("set_sync_trim", { trimMs });
export const setClientOutputVolume = (volume: number) => invoke<void>("set_client_output_volume", { volume });
export const setClientOutputMute = (muted: boolean) => invoke<void>("set_client_output_mute", { muted });

export const scanLan = () => invoke<DiscoveredHostInfo[]>("scan_lan");

// ── File source ──────────────────────────────────────────────────────────

export const getAudioFileInfo = (filePath: string) => invoke<AudioFileInfo>("get_audio_file_info", { filePath });
export const auditionAudioFile = (filePath: string, outputDevice: string | null) =>
  invoke<string>("audition_audio_file", { filePath, outputDevice });
export const stopAudition = () => invoke<void>("stop_audition");
export const getAudition = () => invoke<Transport | null>("get_audition");

export const play = () => invoke<void>("play");
export const pause = () => invoke<void>("pause");
export const stopPlayback = () => invoke<void>("stop_playback");
export const seek = (positionMs: number) => invoke<void>("seek", { positionMs: Math.max(0, Math.round(positionMs)) });
export const setLoop = (enabled: boolean) => invoke<void>("set_loop", { enabled });
export const setMasterGain = (db: number) => invoke<number>("set_master_gain", { db });

// ── Speakers (host) ──────────────────────────────────────────────────────

export const listClients = () => invoke<ClientSpeakerInfo[]>("list_clients");
export const setClientVolume = (clientId: string, volume: number) => invoke<void>("set_client_volume", { clientId, volume });
export const setClientMute = (clientId: string, muted: boolean) => invoke<void>("set_client_mute", { clientId, muted });
export const setClientDelay = (clientId: string, delayMs: number) => invoke<void>("set_client_delay", { clientId, delayMs });
export const setClientChannelMode = (clientId: string, mode: ChannelMode) =>
  invoke<void>("set_client_channel_mode", { clientId, mode });
export const setClientPhaseInvert = (clientId: string, inverted: boolean) =>
  invoke<void>("set_client_phase_invert", { clientId, inverted });
export const setClientBalance = (clientId: string, balance: number) => invoke<void>("set_client_balance", { clientId, balance });
export const setClientSolo = (clientId: string, solo: boolean) => invoke<void>("set_client_solo", { clientId, solo });
export const kickClient = (clientId: string) => invoke<void>("kick_client", { clientId });
export const sendTestTone = (clientId: string) => invoke<void>("send_test_tone", { clientId });
export const runCalibration = () => invoke<CalibrationResult>("run_calibration");
export const resetMatrix = () => invoke<void>("reset_matrix");

// ── Live events ──────────────────────────────────────────────────────────

export const onStatus = (handler: (status: AppStatus) => void) => listen<AppStatus>("status", (e) => handler(e.payload));
export const onClients = (handler: (clients: ClientSpeakerInfo[]) => void) =>
  listen<ClientSpeakerInfo[]>("clients", (e) => handler(e.payload));
export const onHostTelemetry = (handler: (t: HostTelemetry) => void) =>
  listen<HostTelemetry>("host_telemetry", (e) => handler(e.payload));
export const onClientTelemetry = (handler: (t: ClientTelemetry) => void) =>
  listen<ClientTelemetry>("client_telemetry", (e) => handler(e.payload));
export const onLanHost = (handler: (host: DiscoveredHostInfo) => void) =>
  listen<DiscoveredHostInfo>("lan_host", (e) => handler(e.payload));
export interface NowPlayingInfo {
  title: string;
  artist?: string | null;
  source: string;
  playing: boolean;
  position_ms: number;
  duration_ms: number;
  artwork_url?: string | null;
}

export const onQueue = (handler: (queue: QueueSnapshot) => void) =>
  listen<QueueSnapshot>("queue", (e) => handler(e.payload));
export const onNowPlaying = (handler: (np: NowPlayingInfo | null) => void) =>
  listen<NowPlayingInfo | null>("now_playing", (e) => handler(e.payload));
export interface YtPlayPayload {
  video_id: string;
  title: string;
  fallback_url: string;
}

export const onLocalMonitor = (handler: (active: boolean) => void) =>
  listen<boolean>("local_monitor", (e) => handler(e.payload));
export const onYtPlay = (handler: (payload: YtPlayPayload) => void) =>
  listen<YtPlayPayload>("yt_play", (e) => handler(e.payload));
export const onYtStop = (handler: () => void) => listen<void>("yt_stop", () => handler());
export const onYtControl = (
  handler: (payload: { action: string; position_ms?: number | null }) => void,
) => listen<{ action: string; position_ms?: number | null }>("yt_control", (e) => handler(e.payload));

// ── Collaborative queue & music apps ─────────────────────────────────────

export const getQueue = () => invoke<QueueSnapshot>("get_queue");
export const queueAddFile = (filePath: string) => invoke<QueueSnapshot>("queue_add_file", { filePath });
export const queueAddMusicTrack = (track: MusicTrackInfo) =>
  invoke<QueueSnapshot>("queue_add_music_track", {
    title: track.title,
    artist: track.artist ?? null,
    source: track.source,
    uri: track.uri,
    durationMs: track.duration_ms,
  });
export const queueRemove = (id: string) => invoke<void>("queue_remove", { id });
export const queueMove = (fromIndex: number, toIndex: number) =>
  invoke<void>("queue_move", { fromIndex, toIndex });
export type RemoteControlCommand =
  | { action: "play_pause" }
  | { action: "next" }
  | { action: "prev" }
  | { action: "seek"; position_ms: number };

export const queueAction = (action: QueueCommand) => invoke<void>("queue_action", { action });
export const remoteControl = (action: RemoteControlCommand) =>
  invoke<void>("remote_control", { action });

export const getMusicAppsState = () => invoke<MusicAppState[]>("get_music_apps_state");
export const controlMusicApp = (appName: string, action: "play_pause" | "next" | "prev") =>
  invoke<void>("control_music_app", { appName, action });
export const seekMusicApp = (appName: string, positionMs: number) =>
  invoke<void>("seek_music_app", { appName, positionMs: Math.max(0, Math.round(positionMs)) });
export const playMusicTrack = (source: string, uri: string, title?: string) =>
  invoke<void>("play_music_track", { source, uri, title: title ?? null });
export const openMusicUrlBg = (url: string) => invoke<void>("open_music_url_bg", { url });
export const reportYtNowPlaying = (info: NowPlayingInfo | null) =>
  invoke<void>("report_yt_now_playing", { info });
export const searchAppleMusicLibrary = (query: string) =>
  invoke<MusicTrackInfo[]>("search_apple_music_library", { query });
export const resolveMusicLink = (url: string) => invoke<MusicTrackInfo>("resolve_music_link", { url });

export interface SpotifyAuthStatus {
  connected: boolean;
  client_id: string;
  redirect_uri: string;
}

export const spotifyStatus = () => invoke<SpotifyAuthStatus>("spotify_status");
export const spotifyConnect = (clientId: string) =>
  invoke<SpotifyAuthStatus>("spotify_connect", { clientId });
export const spotifyDisconnect = () => invoke<SpotifyAuthStatus>("spotify_disconnect");
export const spotifySearchTracks = (query: string) =>
  invoke<MusicTrackInfo[]>("spotify_search_tracks", { query });

export interface YoutubeAuthStatus {
  configured: boolean;
  key_preview: string;
}

export const youtubeStatus = () => invoke<YoutubeAuthStatus>("youtube_status");
export const youtubeSaveKey = (apiKey: string) =>
  invoke<YoutubeAuthStatus>("youtube_save_key", { apiKey });
export const youtubeClearKey = () => invoke<YoutubeAuthStatus>("youtube_clear_key");
export const youtubeSearchTracks = (query: string) =>
  invoke<MusicTrackInfo[]>("youtube_search_tracks", { query });

// ── Saved Playlists & Community Discovery ────────────────────────────────

export interface PlaylistTrack {
  title: string;
  artist?: string | null;
  source: string;
  uri: string;
  duration_ms: number;
}

export interface SavedPlaylist {
  id: string;
  name: string;
  description: string;
  author: string;
  tags: string[];
  created_at_unix: number;
  tracks: PlaylistTrack[];
  published_id?: string | null;
}

export interface CommunityPlaylist {
  id: string;
  name: string;
  description: string;
  author: string;
  tags: string[];
  likes: number;
  liked_by_me?: boolean;
  created_at_unix: number;
  tracks: PlaylistTrack[];
}

export interface CommunityFeedResponse {
  playlists: CommunityPlaylist[];
  online: boolean;
  endpoint: string;
  note?: string | null;
}

export const listSavedPlaylists = () => invoke<SavedPlaylist[]>("list_saved_playlists");
export const saveQueueAsPlaylist = (payload: {
  name: string;
  description?: string;
  author?: string;
  tags?: string[];
}) => invoke<SavedPlaylist>("save_queue_as_playlist", payload);
export const saveCommunityPlaylistLocally = (playlist: CommunityPlaylist) =>
  invoke<SavedPlaylist>("save_community_playlist_locally", { playlist });
export const deleteSavedPlaylist = (id: string) =>
  invoke<void>("delete_saved_playlist", { id });
export const loadTracksToQueue = (tracks: PlaylistTrack[], replace: boolean, autoPlay: boolean) =>
  invoke<QueueSnapshot>("load_tracks_to_queue", { tracks, replace, autoPlay });
export const loadSavedPlaylistToQueue = (id: string, replace: boolean, autoPlay: boolean) =>
  invoke<QueueSnapshot>("load_saved_playlist_to_queue", { id, replace, autoPlay });

export const communityListPlaylists = (params: {
  relayUrl?: string | null;
  query?: string;
  tag?: string;
  sort?: "new" | "top";
}) =>
  invoke<CommunityFeedResponse>("community_list_playlists", {
    relayUrl: params.relayUrl || null,
    query: params.query ?? "",
    tag: params.tag ?? "",
    sort: params.sort ?? "new",
  });
export const communityPublishPlaylist = (playlistId: string, relayUrl?: string | null) =>
  invoke<SavedPlaylist>("community_publish_playlist", {
    playlistId,
    relayUrl: relayUrl || null,
  });
export const communityLikePlaylist = (id: string, relayUrl?: string | null) =>
  invoke<{ likes: number; liked: boolean }>("community_like_playlist", {
    id,
    relayUrl: relayUrl || null,
  });
export const communityUnpublishPlaylist = (playlistId: string, relayUrl?: string | null) =>
  invoke<SavedPlaylist>("community_unpublish_playlist", {
    playlistId,
    relayUrl: relayUrl || null,
  });
export const getSystemVolume = () => invoke<[number, boolean] | null>("get_system_volume");
export const setSystemVolume = (volume: number) =>
  invoke<void>("set_system_volume", { volume: Math.max(0, Math.min(100, Math.round(volume))) });
export const setSystemMuted = (muted: boolean) => invoke<void>("set_system_muted", { muted });

export const getEqSettings = () => invoke<EqSettings>("get_eq_settings");
export const setEqSettings = (settings: EqSettings) => invoke<EqSettings>("set_eq_settings", { settings });
export const startLocalMonitor = (outputDevice: string | null = null) =>
  invoke<void>("start_local_monitor", { outputDevice });
export const stopLocalMonitor = () => invoke<void>("stop_local_monitor");
export const isLocalMonitorActive = () => invoke<boolean>("is_local_monitor_active");
export const openAudioPrivacySettings = () => invoke<void>("open_audio_privacy_settings");
export const acousticAlignSpeaker = (clientId: string) =>
  invoke<AcousticAlignResult>("acoustic_align_speaker", { clientId });

// ── Window, files, clipboard ─────────────────────────────────────────────

export const minimizeWindow = () => getCurrentWindow().minimize();
export const toggleMaximizeWindow = () => getCurrentWindow().toggleMaximize();
export const closeWindow = () => getCurrentWindow().close();

/** Ask the user for an audio file. Resolves to its path, or null if cancelled. */
export async function pickAudioFile(): Promise<string | null> {
  const selected = await openDialog({
    multiple: false,
    directory: false,
    filters: [{ name: "Audio files", extensions: ["wav", "wave", "mp3", "flac", "ogg", "m4a", "aac"] }],
  });
  return typeof selected === "string" ? selected : null;
}

/** Files dropped onto the window (the browser's own drop gives no path) */
export function onFileDrop(handler: (paths: string[]) => void): Promise<UnlistenFn> {
  return getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "drop") handler(event.payload.paths);
  });
}

export async function copyText(text: string): Promise<void> {
  try {
    await writeText(text);
  } catch {
    await navigator.clipboard.writeText(text);
  }
}

/** Errors from the backend arrive as strings; anything else is made one */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
