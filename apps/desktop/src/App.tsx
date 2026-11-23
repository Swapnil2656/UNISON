import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

interface AppInfo {
  version: string;
  platform: string;
  protocol_version: number;
  device_name: string;
}

/** A source of this computer's own sound. Microphones are never listed. */
interface SoundSource {
  id: string;
  label: string;
  /** Captured by the operating system itself, no driver needed */
  builtin: boolean;
}

interface AudioDevices {
  sources: SoundSource[];
  recommended_source: string | null;
  output: string[];
  default_output: string | null;
}

type RelayState =
  | { state: "off" }
  | { state: "connecting" }
  | { state: "active" }
  | { state: "failed"; reason: string };

interface HostStatus {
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
  restore_output: string | null;
  level: number;
  silent_ms: number;
  relay: RelayState;
}

interface ClientStatus {
  code: string;
  host_name: string;
  route: string;
  output_device: string;
  connected: boolean;
  sync_state: string;
  ready: boolean;
  offset_ms: number;
  rtt_ms: number;
  drift_ms_per_sec: number;
  buffer_ms: number;
  late_drops: number;
  trim_ms: number;
}

interface AppStatus {
  mode: "idle" | "starting" | "host" | "client";
  host: HostStatus | null;
  client: ClientStatus | null;
}

const IDLE: AppStatus = { mode: "idle", host: null, client: null };

/** "48213" → "48 213", so it is easy to read out and type. */
function spaced(code: string) {
  const split = Math.ceil(code.length / 2);
  return `${code.slice(0, split)} ${code.slice(split)}`;
}

// Virtual "cable" devices that carry a computer's own sound back in as an
// input: BlackHole and Soundflower on macOS, VB-CABLE on Windows, monitor
// sources on Linux.
const isLoopback = (name: string) =>
  /blackhole|loopback|soundflower|vb-audio|vb-cable|cable (in|out)put|monitor of/i.test(name);

/** What a computer needs before it can share everything it plays. */
function loopbackHelp(platform: string | undefined) {
  switch (platform) {
    case "windows":
      return {
        driver: "VB-CABLE",
        pick: "pick “CABLE Output” as the sound to share",
        settings: "Settings › System › Sound",
      };
    case "linux":
      return {
        driver: "a null sink (pactl load-module module-null-sink)",
        pick: "share its monitor source",
        settings: "your sound settings",
      };
    default:
      return {
        driver: "BlackHole",
        pick: "pick it as the sound to share",
        settings: "System Settings › Sound › Output",
      };
  }
}

/** The output device that feeds a loopback input (they are named differently on Windows). */
const outputFor = (input: string) => input.replace(/cable output/i, "CABLE Input");

function App() {
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [status, setStatus] = useState<AppStatus>(IDLE);
  const [devices, setDevices] = useState<AudioDevices | null>(null);

  const [hostCode, setHostCode] = useState("");
  const [joinCode, setJoinCode] = useState("");
  const [input, setInput] = useState("");
  const [hostOutput, setHostOutput] = useState("");
  const [joinOutput, setJoinOutput] = useState("");
  const [internet, setInternet] = useState(false);
  const [showOptions, setShowOptions] = useState(false);

  const [busy, setBusy] = useState<"host" | "join" | "stop" | "route" | null>(null);
  const [error, setError] = useState("");

  const refresh = useCallback(async () => {
    try {
      setStatus(await invoke<AppStatus>("get_status"));
    } catch (e) {
      console.error("Status check failed", e);
    }
  }, []);

  useEffect(() => {
    invoke<AppInfo>("get_app_info").then(setAppInfo).catch(console.error);

    invoke<AudioDevices>("list_audio_devices")
      .then((found) => {
        setDevices(found);
        // Only ever this computer's own sound; the backend picks the best source.
        setInput(found.recommended_source ?? "");
        // Play through real speakers, never back into the loopback device.
        const speakers =
          [found.default_output, ...found.output].find((d) => d && !isLoopback(d) && !/multi-output/i.test(d)) ??
          found.output[0] ??
          "";
        setHostOutput(speakers);
        setJoinOutput(speakers);
      })
      .catch(console.error);

    refresh();
    const timer = setInterval(refresh, 500);
    return () => clearInterval(timer);
  }, [refresh]);

  const run = async (kind: "host" | "join" | "stop" | "route", action: () => Promise<unknown>) => {
    setBusy(kind);
    setError("");
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
    await refresh();
    setBusy(null);
  };

  const startHost = () =>
    run("host", () =>
      invoke("start_host", {
        code: hostCode.trim() || null,
        inputDevice: input || null,
        outputDevice: hostOutput || null,
        internet,
      }),
    );

  const join = () => {
    if (!joinCode.trim()) {
      setError("Enter the session code shown on the host computer.");
      return;
    }
    run("join", () => invoke("join_session", { input: joinCode, outputDevice: joinOutput || null }));
  };

  const stop = () => run("stop", () => invoke("stop_session"));

  // Point this computer's sound at the capture device, or put it back.
  const routeSound = () => run("route", () => invoke("route_system_sound"));
  const restoreSound = () => run("route", () => invoke("restore_system_sound"));

  const setTrim = async (trimMs: number) => {
    try {
      await invoke("set_sync_trim", { trimMs });
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  };

  const { host, client } = status;
  const help = loopbackHelp(appInfo?.platform);
  // True when everything this computer plays is going into the capture device.
  const routed = host !== null && host.system_output === host.input_device;

  return (
    <div className="app">
      <header className="app-header">
        <div className="logo">
          <svg width="32" height="32" viewBox="0 0 32 32" fill="none" aria-hidden="true">
            <circle cx="16" cy="16" r="14" stroke="currentColor" strokeWidth="2" />
            <circle cx="16" cy="16" r="8" stroke="currentColor" strokeWidth="2" opacity="0.6" />
            <circle cx="16" cy="16" r="3" fill="currentColor" />
          </svg>
          <h1>SyncSpeaker</h1>
        </div>
        {appInfo && (
          <div className="app-meta">
            {appInfo.device_name} · v{appInfo.version} · {appInfo.platform}
          </div>
        )}
      </header>

      <main className="app-main">
        {!host && !client && (
          <div className="mode-selector">
            <h2>Play in sync on all your computers</h2>
            <p className="subtitle">
              One computer shares its sound and shows a code. Enter that code on every other computer and they
              all play together.
            </p>

            <div className="mode-cards">
              <section className="mode-card">
                <h3>Share this computer's sound</h3>
                <p>Start a session and get a code for your other computers.</p>

                <div className="code-entry">
                  <input
                    type="text"
                    inputMode="numeric"
                    aria-label="Your own session code (optional)"
                    placeholder="Your own code (optional)"
                    value={hostCode}
                    onChange={(e) => setHostCode(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && !busy && startHost()}
                  />
                  <button className="connect-btn" onClick={startHost} disabled={busy !== null}>
                    {busy === "host" ? "Starting…" : "Start hosting"}
                  </button>
                </div>

                <button className="link-btn" onClick={() => setShowOptions(!showOptions)}>
                  {showOptions ? "Hide options" : "Sound source and options"}
                </button>

                {showOptions && devices && (
                  <div className="options">
                    <label>
                      <span>Sound to share</span>
                      <select value={input} onChange={(e) => setInput(e.target.value)}>
                        {devices.sources.length === 0 && <option value="">Nothing available yet</option>}
                        {devices.sources.map((source) => (
                          <option key={source.id} value={source.id}>
                            {source.label}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label>
                      <span>Play here through</span>
                      <select value={hostOutput} onChange={(e) => setHostOutput(e.target.value)}>
                        {devices.output.map((d) => (
                          <option key={d} value={d}>
                            {d}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label className="check">
                      <input type="checkbox" checked={internet} onChange={(e) => setInternet(e.target.checked)} />
                      <span>
                        Let computers on other networks join too
                        <small>
                          Sends the audio through the public relay bore.pub. Leave off when both computers are
                          on the same Wi-Fi.
                        </small>
                      </span>
                    </label>
                  </div>
                )}

                {devices && devices.sources.length === 0 && (
                  <p className="device-hint">
                    SyncSpeaker shares only what this computer plays, never the microphone. This computer
                    can't capture its own sound yet: set up <strong>{help.driver}</strong> and {help.pick}.
                  </p>
                )}
              </section>

              <section className="mode-card">
                <h3>Play on this computer</h3>
                <p>Enter the code shown on the computer that is sharing.</p>

                <div className="code-entry">
                  <input
                    className="code-input"
                    type="text"
                    inputMode="numeric"
                    aria-label="Session code"
                    placeholder="Session code"
                    value={joinCode}
                    onChange={(e) => setJoinCode(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && !busy && join()}
                  />
                  <button className="connect-btn" onClick={join} disabled={busy !== null}>
                    {busy === "join" ? "Looking…" : "Join"}
                  </button>
                </div>

                {devices && (
                  <div className="options">
                    <label>
                      <span>Play through</span>
                      <select value={joinOutput} onChange={(e) => setJoinOutput(e.target.value)}>
                        {devices.output.map((d) => (
                          <option key={d} value={d}>
                            {d}
                          </option>
                        ))}
                      </select>
                    </label>
                  </div>
                )}
              </section>
            </div>
          </div>
        )}

        {host && (
          <div className="active-mode">
            <div className="mode-badge host-badge">Hosting</div>
            <h2>Sharing this computer's sound</h2>

            <div className="connection-info">
              <h3>Session code</h3>
              <div className="big-code">{spaced(host.code)}</div>
              <p className="code-help">
                On each other computer, open SyncSpeaker, type this code under “Play on this computer” and press
                Join. Any number of computers can join.
              </p>
            </div>

            {host.silent_ms > 3000 && (
              <div className="notice warning">
                <strong>No sound is reaching SyncSpeaker.</strong>{" "}
                {host.builtin_capture ? (
                  <>
                    Play something on this computer — you will hear it here through {host.output_device}, in step
                    with the other computers. If something is already playing, allow{" "}
                    {appInfo?.platform === "macos" ? "SyncSpeaker" : "the app"} to record system audio in System
                    Settings › Privacy & Security › Screen & System Audio Recording (when running it with{" "}
                    <code>npm run tauri dev</code>, allow the terminal app instead), then stop and start hosting.
                  </>
                ) : routed ? (
                  <>
                    This computer's sound is being shared. Play something — you will hear it here through{" "}
                    {host.output_device}.
                  </>
                ) : host.can_route_system_sound ? (
                  <>
                    This computer's sound is going to {host.system_output ?? "another device"}, not to{" "}
                    <strong>{host.input_device}</strong>, so there is nothing to share yet.
                    <span className="notice-action">
                      <button className="connect-btn" onClick={routeSound} disabled={busy !== null}>
                        {busy === "route" ? "Switching…" : "Share this computer's sound"}
                      </button>
                      <small>
                        Switches the sound output to {host.input_device}. You keep hearing it through{" "}
                        {host.output_device}, and it switches back when you stop hosting.
                      </small>
                    </span>
                  </>
                ) : isLoopback(host.input_device) ? (
                  <>
                    Set this computer's sound output to <strong>{outputFor(host.input_device)}</strong> in{" "}
                    {help.settings}, then play something. You will hear it here through {host.output_device}.
                  </>
                ) : (
                  <>Nothing is coming from {host.input_device}. Play something on this computer.</>
                )}
              </div>
            )}

            {!host.discoverable && (
              <div className="notice warning">
                <strong>The code cannot be found automatically on this network.</strong> On the other computer type{" "}
                <code>
                  {host.code}@{host.lan_addresses[0] ?? "this computer's IP address"}
                </code>{" "}
                instead. {host.discovery_error}
              </div>
            )}

            <div className="status-panel">
              <div className="status-row">
                <span className="status-label">
                  Speakers joined{host.speakers.length > 0 && ` (${host.speakers.length})`}
                </span>
                <span className={`status-value ${host.speakers.length ? "active" : ""}`}>
                  {host.speakers.length
                    ? host.speakers.map((s) => s.name).join(", ")
                    : "Waiting for other computers…"}
                </span>
              </div>
              <div className="status-row">
                <span className="status-label">
                  {host.builtin_capture ? "This computer's sound" : `Sound from ${host.input_device}`}
                </span>
                <span
                  className="meter"
                  role="meter"
                  aria-label="Capture level"
                  aria-valuemin={0}
                  aria-valuemax={1}
                  aria-valuenow={host.level}
                >
                  <span style={{ width: `${Math.min(100, Math.sqrt(host.level) * 100)}%` }} />
                </span>
              </div>
              <div className="status-row">
                <span className="status-label">Playing here through</span>
                <span className="status-value">{host.output_device}</span>
              </div>
              {host.can_route_system_sound && (
                <div className="status-row">
                  <span className="status-label">This computer's sound goes to</span>
                  <span className={`status-value ${routed ? "active" : ""}`}>
                    {routed ? "SyncSpeaker" : (host.system_output ?? "unknown")}
                    {routed && host.restore_output && (
                      <button className="row-btn" onClick={restoreSound} disabled={busy !== null}>
                        Switch back to {host.restore_output}
                      </button>
                    )}
                    {!routed && (
                      <button className="row-btn" onClick={routeSound} disabled={busy !== null}>
                        Share it
                      </button>
                    )}
                  </span>
                </div>
              )}
              {host.relay.state !== "off" && (
                <div className="status-row">
                  <span className="status-label">Other networks</span>
                  <span className={`status-value ${host.relay.state === "active" ? "active" : ""}`}>
                    {host.relay.state === "active" && "Same code works over the internet"}
                    {host.relay.state === "connecting" && "Connecting to relay…"}
                    {host.relay.state === "failed" && `Relay unavailable: ${host.relay.reason}`}
                  </span>
                </div>
              )}
              {host.discoverable && host.lan_addresses.length > 0 && (
                <div className="status-row">
                  <span className="status-label">If the code is not found</span>
                  <span className="status-value">
                    {host.code}@{host.lan_addresses[0]}
                  </span>
                </div>
              )}
            </div>

            <button className="stop-btn" onClick={stop} disabled={busy !== null}>
              {busy === "stop" ? "Stopping…" : "Stop hosting"}
            </button>
          </div>
        )}

        {client && (
          <div className="active-mode">
            <div className="mode-badge client-badge">Speaker</div>
            <h2>Playing sound from {client.host_name}</h2>

            {!client.connected && (
              <div className="notice error">
                <strong>The host stopped or the connection was lost.</strong> Leave and join again once the host
                is back.
              </div>
            )}

            <div className="status-panel">
              <div className="status-row">
                <span className="status-label">Status</span>
                <span className={`status-value ${client.ready ? "active" : ""}`}>
                  {!client.connected ? "Disconnected" : client.ready ? "In sync" : "Matching clocks…"}
                </span>
              </div>
              <div className="status-row">
                <span className="status-label">Session code</span>
                <span className="status-value">{spaced(client.code)}</span>
              </div>
              <div className="status-row">
                <span className="status-label">Connected over</span>
                <span className="status-value">{client.route}</span>
              </div>
              <div className="status-row">
                <span className="status-label">Playing through</span>
                <span className="status-value">{client.output_device}</span>
              </div>
            </div>

            <div className="trim">
              <label htmlFor="trim">
                Fine-tune timing
                <span className="status-value">
                  {client.trim_ms === 0
                    ? "no adjustment"
                    : `${Math.abs(client.trim_ms)} ms ${client.trim_ms > 0 ? "later" : "earlier"}`}
                </span>
              </label>
              <input
                id="trim"
                type="range"
                min={-250}
                max={250}
                step={5}
                value={client.trim_ms}
                onChange={(e) => setTrim(Number(e.target.value))}
                onDoubleClick={() => setTrim(0)}
              />
              <p className="device-hint">
                If this computer sounds like an echo of the other, slide until the two blend into one. Speakers
                that add their own delay (Bluetooth, TVs) usually need “earlier”. Double-click to reset.
              </p>
            </div>

            <div className="diagnostics">
              <h3>Sync details</h3>
              <div className="diag-grid">
                <div className="diag-item">
                  <span className="diag-label">Clock difference</span>
                  <span className="diag-value">{client.offset_ms.toFixed(2)} ms</span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Network round trip</span>
                  <span className="diag-value">{client.rtt_ms.toFixed(2)} ms</span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Buffered</span>
                  <span className="diag-value">{client.buffer_ms.toFixed(0)} ms</span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Late packets skipped</span>
                  <span className="diag-value">{client.late_drops}</span>
                </div>
              </div>
            </div>

            <button className="stop-btn" onClick={stop} disabled={busy !== null}>
              {busy === "stop" ? "Leaving…" : "Leave session"}
            </button>
          </div>
        )}

        {error && (
          <div className="status-message error" role="alert">
            {error}
          </div>
        )}
      </main>

      <footer className="app-footer">
        <span>SyncSpeaker — Synchronized Distributed Audio</span>
      </footer>
    </div>
  );
}

export default App;
