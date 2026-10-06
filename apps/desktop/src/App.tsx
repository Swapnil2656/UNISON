import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";

interface AppInfo {
  version: string;
  platform: string;
  protocol_version: number;
}

interface AppStatus {
  mode: string;
  is_playing: boolean;
  connected_clients: number;
  message: string;
}

type AppMode = "idle" | "host" | "client";

interface SyncDiagnostics {
  offset_ms: number;
  rtt_ms: number;
  drift_ms_per_sec: number;
  buffer_ms: number;
}

interface AudioDevices {
  input: string[];
  output: string[];
}

function App() {
  const [mode, setMode] = useState<AppMode>("idle");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [syncDiag, setSyncDiag] = useState<SyncDiagnostics | null>(null);
  const [hostAddress, setHostAddress] = useState("");
  const [statusMessage, setStatusMessage] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  
  // Audio device selection
  const [audioDevices, setAudioDevices] = useState<AudioDevices | null>(null);
  const [selectedInput, setSelectedInput] = useState<string>("");
  const [selectedOutput, setSelectedOutput] = useState<string>("");

  useEffect(() => {
    invoke<AppInfo>("get_app_info").then(setAppInfo);
    invoke<AppStatus>("get_status").then(setStatus);
    
    // Fetch available audio devices
    invoke<AudioDevices>("list_audio_devices").then((devices) => {
      setAudioDevices(devices);
      // Auto-select first BlackHole device as input if available
      const blackhole = devices.input.find(d => d.toLowerCase().includes("blackhole"));
      if (blackhole) setSelectedInput(blackhole);
      else if (devices.input.length > 0) setSelectedInput(devices.input[0]);
      
      // Auto-select first non-BlackHole device as output (for monitoring)
      const speakers = devices.output.find(d => !d.toLowerCase().includes("blackhole"));
      if (speakers) setSelectedOutput(speakers);
      else if (devices.output.length > 0) setSelectedOutput(devices.output[0]);
    });

    const interval = setInterval(async () => {
      try {
        const currentStatus = await invoke<AppStatus>("get_status");
        setStatus(currentStatus);
        
        const diag = await invoke<SyncDiagnostics>("get_sync_diagnostics");
        setSyncDiag(diag);
      } catch (e) {
        console.error("Status check failed", e);
      }
    }, 1000);

    return () => clearInterval(interval);
  }, []);

  const handleStartHost = async () => {
    try {
      setIsLoading(true);
      setStatusMessage("");
      
      const result = await invoke<string>("start_host", {
        inputDevice: selectedInput || null,
        outputDevice: selectedOutput || null,
      });
      setMode("host");
      setStatusMessage(result);
    } catch (e) {
      setStatusMessage(`Error: ${e}`);
    }
    setIsLoading(false);
  };

  const handleStopHost = async () => {
    try {
      const result = await invoke<string>("stop_host");
      setMode("idle");
      setStatusMessage(result);
    } catch (e) {
      setStatusMessage(`Error: ${e}`);
    }
  };

  const handleConnect = async () => {
    if (!hostAddress.trim()) {
      setStatusMessage("Please enter a host address");
      return;
    }
    setIsLoading(true);
    setStatusMessage("");
    try {
      const result = await invoke<string>("connect_client", {
        host: hostAddress,
        port: null,
        outputDevice: selectedOutput,
      });
      setMode("client");
      setStatusMessage(result);
    } catch (e) {
      setStatusMessage(`Error: ${e}`);
    }
    setIsLoading(false);
  };

  const handleDisconnect = async () => {
    try {
      const result = await invoke<string>("disconnect_client");
      setMode("idle");
      setStatusMessage(result);
    } catch (e) {
      setStatusMessage(`Error: ${e}`);
    }
  };

  return (
    <div className="app">
      <header className="app-header">
        <div className="logo">
          <svg width="32" height="32" viewBox="0 0 32 32" fill="none">
            <circle cx="16" cy="16" r="14" stroke="currentColor" strokeWidth="2" />
            <circle cx="16" cy="16" r="8" stroke="currentColor" strokeWidth="2" opacity="0.6" />
            <circle cx="16" cy="16" r="3" fill="currentColor" />
          </svg>
          <h1>SyncSpeaker</h1>
        </div>
        {appInfo && (
          <div className="app-meta">
            v{appInfo.version} · {appInfo.platform} · Protocol v{appInfo.protocol_version}
          </div>
        )}
      </header>

      <main className="app-main">
        {mode === "idle" && (
          <div className="mode-selector">
            <h2>Choose Mode</h2>
            <p className="subtitle">
              Select how this device should participate in the network
            </p>

            {/* Audio Device Selection */}
            {audioDevices && (
              <div className="device-selector">
                <div className="device-row">
                  <label>🎤 Audio Input (Capture Source):</label>
                  <select
                    value={selectedInput}
                    onChange={(e) => setSelectedInput(e.target.value)}
                  >
                    {audioDevices.input.map((d) => (
                      <option key={d} value={d}>
                        {d}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="device-row">
                  <label>🔊 Audio Output (Monitor/Speakers):</label>
                  <select
                    value={selectedOutput}
                    onChange={(e) => setSelectedOutput(e.target.value)}
                  >
                    {audioDevices.output.map((d) => (
                      <option key={d} value={d}>
                        {d}
                      </option>
                    ))}
                  </select>
                </div>
                <p className="device-hint">
                  Set Input to <strong>BlackHole</strong> to capture system audio.
                  Set Output to your <strong>Speakers</strong> so you can still hear.
                </p>
              </div>
            )}

            <div className="mode-cards">
              <button
                className="mode-card"
                onClick={handleStartHost}
                disabled={isLoading}
              >
                <div className="mode-icon host-icon">
                  <svg width="48" height="48" viewBox="0 0 48 48" fill="none">
                    <rect x="8" y="8" width="32" height="24" rx="3" stroke="currentColor" strokeWidth="2" />
                    <line x1="24" y1="32" x2="24" y2="38" stroke="currentColor" strokeWidth="2" />
                    <line x1="16" y1="38" x2="32" y2="38" stroke="currentColor" strokeWidth="2" />
                    <circle cx="24" cy="20" r="4" stroke="currentColor" strokeWidth="2" />
                    <path d="M18 26 C18 22, 30 22, 30 26" stroke="currentColor" strokeWidth="1.5" opacity="0.5" />
                  </svg>
                </div>
                <h3>Host</h3>
                <p>Stream audio to other devices</p>
              </button>

              <div className="mode-divider">
                <span>or</span>
              </div>

              <div className="mode-card client-card">
                <div className="mode-icon client-icon">
                  <svg width="48" height="48" viewBox="0 0 48 48" fill="none">
                    <rect x="12" y="6" width="24" height="36" rx="3" stroke="currentColor" strokeWidth="2" />
                    <circle cx="24" cy="36" r="2" stroke="currentColor" strokeWidth="1.5" />
                    <path d="M20 20 L24 16 L28 20" stroke="currentColor" strokeWidth="2" />
                    <line x1="24" y1="16" x2="24" y2="28" stroke="currentColor" strokeWidth="2" />
                  </svg>
                </div>
                <h3>Client</h3>
                <p>Receive and play synchronized audio</p>
                <div className="client-connect">
                  <input
                    type="text"
                    placeholder="Join Code or Host IP (e.g. 12345)"
                    value={hostAddress}
                    onChange={(e) => setHostAddress(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && handleConnect()}
                  />
                  <button
                    onClick={handleConnect}
                    disabled={isLoading}
                    className="connect-btn"
                  >
                    {isLoading ? "Connecting..." : "Connect"}
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}

        {mode === "host" && (
          <div className="active-mode">
            <div className="mode-badge host-badge">HOST</div>
            <h2>Streaming Audio</h2>

            <div className="status-panel">
              <div className="status-row">
                <span className="status-label">Status</span>
                <span className="status-value active">Active</span>
              </div>
              <div className="status-row">
                <span className="status-label">Connected Speakers</span>
                <span className="status-value">{status?.connected_clients ?? 0}</span>
              </div>
            </div>

            <div className="connection-info">
              <h3>Connection Info</h3>
              <pre className="connection-code">{statusMessage.replace("Host started!\n", "").replace(/Streaming.*\)/s, "").trim()}</pre>
            </div>

            <div className="diagnostics">
              <h3>Diagnostics</h3>
              <div className="diag-grid">
                <div className="diag-item">
                  <span className="diag-label">Mode</span>
                  <span className="diag-value">Host</span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Sample Rate</span>
                  <span className="diag-value">48000 Hz</span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Channels</span>
                  <span className="diag-value">2 (Stereo)</span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Codec</span>
                  <span className="diag-value">PCM f32</span>
                </div>
              </div>
            </div>

            <button className="stop-btn" onClick={handleStopHost}>
              Stop Hosting
            </button>
          </div>
        )}

        {mode === "client" && (
          <div className="active-mode">
            <div className="mode-badge client-badge">CLIENT</div>
            <h2>Receiving Audio</h2>

            <div className="status-panel">
              <div className="status-row">
                <span className="status-label">Connected to</span>
                <span className="status-value">{hostAddress}</span>
              </div>
              <div className="status-row">
                <span className="status-label">Status</span>
                <span className="status-value active">Synchronized</span>
              </div>
            </div>

            <div className="diagnostics">
              <h3>Sync Diagnostics</h3>
              <div className="diag-grid">
                <div className="diag-item">
                  <span className="diag-label">Clock Offset</span>
                  <span className="diag-value">
                    {syncDiag ? `${syncDiag.offset_ms.toFixed(2)} ms` : "—"}
                  </span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">RTT</span>
                  <span className="diag-value">
                    {syncDiag ? `${syncDiag.rtt_ms.toFixed(2)} ms` : "—"}
                  </span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Drift</span>
                  <span className="diag-value">
                    {syncDiag ? `${syncDiag.drift_ms_per_sec.toFixed(3)} ms/s` : "—"}
                  </span>
                </div>
                <div className="diag-item">
                  <span className="diag-label">Buffer</span>
                  <span className="diag-value">
                    {syncDiag ? `${syncDiag.buffer_ms.toFixed(1)} ms` : "—"}
                  </span>
                </div>
              </div>
            </div>

            <button className="stop-btn" onClick={handleDisconnect}>
              Disconnect
            </button>
          </div>
        )}

        {statusMessage && (
          <div
            className={`status-message ${
              statusMessage.startsWith("Error") ? "error" : "success"
            }`}
          >
            {statusMessage}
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
