import React, { useState } from "react";
import {
  ArrowUpRight,
  AudioWaveform,
  ChevronDown,
  FileAudio,
  Globe,
  Laptop,
  Lock,
  Play,
  Radio,
  RefreshCw,
  Sliders,
  Square,
  Upload,
  Wifi,
} from "lucide-react";
import { formatTime, spacedCode, useAppStore } from "../store/useAppStore";

function loopbackHelp(platform: string | undefined) {
  switch (platform) {
    case "windows":
      return "install the free VB-CABLE driver, set Windows' sound output to “CABLE Input”, and share “CABLE Output”";
    case "linux":
      return "create a virtual output (pactl load-module module-null-sink sink_name=syncspeaker), make it the default, and share its monitor";
    default:
      return "update to macOS 14.2 or later, or install the free BlackHole 2ch driver";
  }
}

const GlassSwitch: React.FC<{ checked: boolean; onChange: (v: boolean) => void; id?: string }> = ({
  checked,
  onChange,
  id,
}) => (
  <button
    id={id}
    type="button"
    role="switch"
    aria-checked={checked}
    onClick={() => onChange(!checked)}
    className={`relative w-11 h-6 rounded-full border transition-all duration-200 shrink-0 ${
      checked
        ? "bg-gradient-to-r from-indigo-400/90 to-cyan-400/85 border-white/35 shadow-[0_0_16px_-2px_rgba(108,140,255,0.75),inset_0_1px_0_rgba(255,255,255,0.35)]"
        : "lg-well border-white/15"
    }`}
  >
    <span
      className={`block w-[18px] h-[18px] rounded-full bg-gradient-to-b from-white to-indigo-50 shadow-[0_2px_6px_rgba(0,0,0,0.45),inset_0_1px_0_#fff] transition-transform duration-200 ${
        checked ? "translate-x-[22px]" : "translate-x-[2px]"
      }`}
    />
  </button>
);

export const IdleModeSelector: React.FC = () => {
  const s = useAppStore();
  const [showOptions, setShowOptions] = useState(false);
  const [showAdvancedHost, setShowAdvancedHost] = useState(false);
  const [showAdvancedJoin, setShowAdvancedJoin] = useState(false);
  const busy = s.busy !== null;
  const sources = s.devices?.sources ?? [];
  const activeSource = sources.find((x) => x.id === s.soundSource);

  return (
    <div className="max-w-[1040px] mx-auto px-6 py-5 flex flex-col gap-5">
      {/* Immersive Liquid Glass Hero */}
      <section className="lg-panel rounded-[28px] p-7 overflow-hidden">
        <div
          className="pointer-events-none absolute -right-12 -top-16 w-80 h-80 rounded-full blur-3xl opacity-55"
          style={{
            background: "radial-gradient(circle, rgba(108,140,255,0.6) 0%, rgba(56,220,255,0.26) 55%, transparent 75%)",
          }}
        />
        <div className="flex items-center justify-between gap-6 flex-wrap">
          <div className="flex flex-col gap-2 max-w-[560px]">
            <div className="inline-flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-cyan-200/90">
              <Radio className="w-3.5 h-3.5" />
              Distributed Liquid Audio
            </div>
            <h1 className="text-[32px] font-semibold tracking-[-0.03em] leading-[1.1] text-white">
              Turn every computer into one synchronized speaker.
            </h1>
            <p className="text-[13.5px] text-white/65 leading-relaxed">
              Share this computer&apos;s audio or an audio file with sub-millisecond clock alignment over Wi-Fi.
              Microphones are never accessed.
            </p>
          </div>

          {/* Refractive Glass Audio Orb */}
          <div className="relative w-28 h-28 flex items-center justify-center shrink-0">
            <span className="absolute inset-0 rounded-full border border-white/20 animate-pulse-ring" />
            <span
              className="absolute inset-2 rounded-full border border-cyan-200/25 animate-pulse-ring"
              style={{ animationDelay: "1.1s" }}
            />
            <div className="lg-chrome relative w-20 h-20 rounded-full flex items-center justify-center gap-1">
              <span className="w-1 h-5 rounded-full bg-indigo-200 animate-eq-1 origin-center" />
              <span className="w-1 h-8 rounded-full bg-white animate-eq-2 origin-center" />
              <span className="w-1 h-6 rounded-full bg-cyan-200 animate-eq-3 origin-center" />
              <span className="w-1 h-7 rounded-full bg-white/90 animate-eq-1 origin-center" />
            </div>
          </div>
        </div>
      </section>

      {/* Main Two-Column Glass Cards */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-5 items-stretch">
        {/* HOST */}
        <section className="lg-panel rounded-[28px] p-6 flex flex-col gap-5">
          <div className="flex items-start justify-between gap-3">
            <div className="flex items-center gap-3">
              <div className="lg-card w-11 h-11 rounded-2xl flex items-center justify-center text-indigo-200">
                <AudioWaveform className="w-5 h-5" />
              </div>
              <div>
                <h2 className="text-[16px] font-semibold tracking-tight text-white">Host a Session</h2>
                <p className="text-[12px] text-white/55">Broadcast from this Mac</p>
              </div>
            </div>
            <span className="lg-card px-2.5 py-0.5 rounded-full text-[10.5px] font-medium text-indigo-100">
              Host
            </span>
          </div>

          {/* Liquid Glass Segmented Control */}
          <div role="tablist" className="lg-well grid grid-cols-2 p-1 rounded-full">
            {(["sound", "file"] as const).map((tab) => {
              const active = s.hostTab === tab;
              return (
                <button
                  key={tab}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => s.set({ hostTab: tab })}
                  className={`h-8 rounded-full text-[12px] font-medium flex items-center justify-center gap-1.5 transition-all duration-150 ${
                    active ? "lg-active-pill text-white" : "text-white/58 hover:text-white/90 border border-transparent"
                  }`}
                >
                  {tab === "sound" ? <Laptop className="w-3.5 h-3.5" /> : <FileAudio className="w-3.5 h-3.5" />}
                  {tab === "sound" ? "System Audio" : "Audio File"}
                </button>
              );
            })}
          </div>

          {s.hostTab === "sound" ? (
            <div className="flex flex-col gap-3">
              {sources.length > 0 ? (
                <div className="flex flex-col gap-2">
                  <label htmlFor="source" className="text-[11px] font-medium text-white/60 pl-1">
                    Audio Source
                  </label>
                  <select
                    id="source"
                    className="lg-input w-full h-10 rounded-full px-4 text-[13px] font-medium"
                    value={s.soundSource}
                    onChange={(e) => s.set({ soundSource: e.target.value })}
                  >
                    {sources.map((source) => (
                      <option key={source.id} value={source.id}>
                        {source.label}
                      </option>
                    ))}
                  </select>
                  <p className="text-[12px] text-white/52 leading-relaxed pl-1">
                    {!activeSource?.builtin
                      ? "Shares audio routed through this virtual device. Set your system output to it after starting."
                      : s.appInfo?.platform === "windows"
                        ? "Captures everything this PC plays with nothing to install. Its own speakers play live (~0.5 s ahead); use VB-CABLE for exact sync."
                        : "Captures everything this Mac plays. Local audio is automatically muted while you hear the synced stream."}
                  </p>
                </div>
              ) : s.devices === null ? (
                <div className="lg-card rounded-2xl p-3.5 text-[12.5px] text-white/55 leading-relaxed">
                  Detecting audio sources…
                </div>
              ) : (
                <div className="lg-tint-amber rounded-2xl p-3.5 text-[12.5px] text-amber-50 leading-relaxed">
                  SyncSpeaker never records the microphone. To share system audio, {loopbackHelp(s.appInfo?.platform)}.
                  You can still broadcast an audio file right away.
                </div>
              )}
            </div>
          ) : (
            <div className="flex flex-col gap-3">
              <button
                type="button"
                onClick={s.chooseFile}
                className="lg-well group rounded-[22px] border border-dashed border-white/25 hover:border-indigo-300/70 hover:bg-white/[0.06] px-5 py-6 flex flex-col items-center gap-2.5 text-center transition-all"
              >
                <div className="lg-btn w-11 h-11 rounded-2xl flex items-center justify-center text-white/85 group-hover:text-white">
                  <Upload className="w-5 h-5" />
                </div>
                <div>
                  <div className="text-[13.5px] font-medium text-white/95">Drop an audio file here, or browse</div>
                  <div className="text-[11.5px] text-white/50 mt-0.5">Any sample rate · 8–32 bit or float · Mono / Stereo</div>
                </div>
              </button>

              {s.file && (
                <div className="lg-card rounded-2xl p-3 flex items-center justify-between gap-3">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="lg-well w-9 h-9 rounded-xl flex items-center justify-center text-indigo-200 shrink-0">
                      <FileAudio className="w-4 h-4" />
                    </div>
                    <div className="min-w-0">
                      <div className="text-[12.5px] font-medium text-white truncate selectable">{s.file.name}</div>
                      <div className="text-[11px] text-white/55 font-mono tabular truncate">
                        {formatTime(s.file.duration_ms)} · {(s.file.sample_rate / 1000).toFixed(1)} kHz · {s.file.bit_depth}-bit ·{" "}
                        {(s.file.file_size_bytes / (1024 * 1024)).toFixed(1)} MB
                      </div>
                      {s.audition && (
                        <div className="text-[10.5px] text-emerald-200 font-mono tabular mt-0.5">
                          Previewing {formatTime(s.audition.position_ms)} / {formatTime(s.audition.duration_ms)}
                        </div>
                      )}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={s.toggleAudition}
                    className={`h-8 px-3.5 rounded-full text-[11.5px] font-medium flex items-center gap-1.5 shrink-0 ${
                      s.audition ? "lg-btn-accent" : "lg-btn"
                    }`}
                  >
                    {s.audition ? <Square className="w-3 h-3 fill-current" /> : <Play className="w-3 h-3 fill-current" />}
                    {s.audition ? "Stop" : "Preview"}
                  </button>
                </div>
              )}
            </div>
          )}

          {/* Expandable Options Disclosure */}
          <div className="flex flex-col gap-3">
            <button
              type="button"
              aria-expanded={showOptions}
              onClick={() => setShowOptions(!showOptions)}
              className="flex items-center justify-between px-1 py-1 text-[12px] font-medium text-white/62 hover:text-white transition-colors"
            >
              <span className="flex items-center gap-1.5">
                <Sliders className="w-3.5 h-3.5" />
                Audio &amp; network options
              </span>
              <ChevronDown className={`w-3.5 h-3.5 transition-transform duration-200 ${showOptions ? "rotate-180" : ""}`} />
            </button>

            {showOptions && (
              <div className="lg-card animate-view-in rounded-[20px] p-4 flex flex-col gap-4">
                <div className="flex flex-col gap-1.5">
                  <label htmlFor="host-output" className="text-[11px] font-medium text-white/58 pl-1">
                    Monitor on this computer
                  </label>
                  <select
                    id="host-output"
                    className="lg-input w-full h-9 rounded-full px-3.5 text-[12.5px]"
                    value={s.hostOutput}
                    onChange={(e) => s.set({ hostOutput: e.target.value })}
                  >
                    {s.outputDevices.map((d) => (
                      <option key={d.id} value={d.name}>
                        {d.name}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="flex flex-col gap-1.5">
                  <label htmlFor="custom-code" className="text-[11px] font-medium text-white/58 pl-1">
                    Custom 5-digit code (optional)
                  </label>
                  <input
                    id="custom-code"
                    inputMode="numeric"
                    placeholder="Auto-generated"
                    value={s.customCode}
                    onChange={(e) => s.set({ customCode: e.target.value })}
                    className="lg-input w-full h-9 rounded-full px-3.5 text-[13px] font-mono tabular tracking-widest placeholder:font-sans placeholder:tracking-normal placeholder:text-white/35"
                  />
                </div>

                <div className="flex flex-col gap-2 pt-1">
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex flex-col gap-0.5">
                      <label htmlFor="use-opus" className="text-[12.5px] font-medium text-white/92 flex items-center gap-1.5 cursor-pointer">
                        <Wifi className="w-3.5 h-3.5 text-indigo-300" />
                        Opus compression
                      </label>
                      <span className="text-[11px] text-white/50 leading-snug">
                        {s.appInfo?.opus_available
                          ? "Cuts Wi-Fi & relay bandwidth by ~15× (vs raw 48 kHz PCM)."
                          : "Unavailable in this build (libopus not linked)."}
                      </span>
                    </div>
                    <GlassSwitch
                      id="use-opus"
                      checked={Boolean(s.appInfo?.opus_available && s.useOpus)}
                      onChange={(v) => s.set({ useOpus: v })}
                    />
                  </div>
                  {s.appInfo?.opus_available && s.useOpus && (
                    <div className="flex items-center gap-1.5 pl-5">
                      {[128, 192, 256].map((kbps) => (
                        <button
                          key={kbps}
                          type="button"
                          onClick={() => s.set({ opusBitrateKbps: kbps })}
                          className={`h-6 px-2.5 rounded-full text-[10.5px] font-mono font-semibold transition-all ${
                            s.opusBitrateKbps === kbps ? "lg-active-pill text-white" : "lg-btn text-white/65"
                          }`}
                        >
                          {kbps} kbps
                        </button>
                      ))}
                    </div>
                  )}
                </div>

                <div className="flex items-start justify-between gap-3 pt-1">
                  <div className="flex flex-col gap-0.5">
                    <label htmlFor="encrypt-session" className="text-[12.5px] font-medium text-white/92 flex items-center gap-1.5 cursor-pointer">
                      <Lock className="w-3.5 h-3.5 text-emerald-300" />
                      Encrypt session audio
                    </label>
                    <span className="text-[11px] text-white/50 leading-snug">
                      X25519 + ChaCha20-Poly1305 authenticated encryption for audio &amp; controls.
                    </span>
                  </div>
                  <GlassSwitch id="encrypt-session" checked={s.encrypted} onChange={(v) => s.set({ encrypted: v })} />
                </div>

                <div className="flex items-start justify-between gap-3 pt-1">
                  <div className="flex flex-col gap-0.5">
                    <label htmlFor="internet-relay" className="text-[12.5px] font-medium text-white/92 flex items-center gap-1.5 cursor-pointer">
                      <Globe className="w-3.5 h-3.5 text-cyan-200" />
                      Allow remote networks (relay)
                    </label>
                    <span className="text-[11px] text-white/50 leading-snug">
                      Auto-enables encrypted Opus over built-in HTTPS/443 relay (~58 MB/hr/listener). Just share your 5-digit code.
                    </span>
                  </div>
                  <GlassSwitch id="internet-relay" checked={s.internet} onChange={(v) => s.set({ internet: v })} />
                </div>

                <div className="flex flex-col gap-1.5 pt-1 border-t border-white/[0.08]">
                  <button
                    type="button"
                    onClick={() => setShowAdvancedHost(!showAdvancedHost)}
                    className="flex items-center justify-between text-[11px] font-medium text-white/52 hover:text-white/80 transition-colors pt-1"
                  >
                    <span>Advanced relay override</span>
                    <ChevronDown className={`w-3.5 h-3.5 transition-transform ${showAdvancedHost ? "rotate-180" : ""}`} />
                  </button>
                  {showAdvancedHost && (
                    <>
                      <input
                        id="wss-relay-url"
                        type="text"
                        placeholder="Default: wss://syncspeaker-relay.onrender.com"
                        value={s.relayUrl}
                        onChange={(e) => s.set({ relayUrl: e.target.value })}
                        className="lg-input w-full h-9 rounded-full px-3.5 text-[12px] font-mono placeholder:font-sans placeholder:text-white/35"
                      />
                      <span className="text-[10.5px] text-white/42 pl-1 leading-snug">
                        Leave blank to use the built-in relay. Self-host anytime with <code className="font-mono text-white/65">crates/relay</code>.
                      </span>
                    </>
                  )}
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={s.startHosting}
            disabled={busy || (s.hostTab === "sound" && sources.length === 0) || (s.hostTab === "file" && !s.file)}
            className="lg-btn-accent mt-auto h-11 rounded-full text-[13.5px] font-semibold flex items-center justify-center gap-2"
          >
            {s.busy === "host" ? "Starting Session…" : "Start Hosting"}
          </button>
        </section>

        {/* JOIN */}
        <section className="lg-panel rounded-[28px] p-6 flex flex-col gap-5 overflow-hidden">
          <div
            className="pointer-events-none absolute -right-14 -bottom-16 w-64 h-64 rounded-full blur-3xl opacity-35"
            style={{ background: "radial-gradient(circle, rgba(56,229,167,0.65) 0%, transparent 70%)" }}
          />
          <div className="flex items-start justify-between gap-3">
            <div className="flex items-center gap-3">
              <div className="lg-card w-11 h-11 rounded-2xl flex items-center justify-center text-emerald-200">
                <Wifi className="w-5 h-5" />
              </div>
              <div>
                <h2 className="text-[16px] font-semibold tracking-tight text-white">Join as Speaker</h2>
                <p className="text-[12px] text-white/55">Play a host&apos;s session on this Mac</p>
              </div>
            </div>
            <span className="lg-tint-emerald px-2.5 py-0.5 rounded-full text-[10.5px] font-medium text-emerald-100">
              Receiver
            </span>
          </div>

          <div className="flex flex-col gap-1.5">
            <label htmlFor="join-code" className="text-[11px] font-medium text-white/60 pl-1">
              Session Code
            </label>
            <input
              id="join-code"
              inputMode="numeric"
              placeholder="48213"
              value={s.joinInput}
              onChange={(e) => s.set({ joinInput: e.target.value })}
              onKeyDown={(e) => e.key === "Enter" && !busy && s.join()}
              className="lg-input w-full h-14 rounded-[20px] px-4 text-center font-mono text-[26px] font-semibold tracking-[0.28em] tabular placeholder:text-white/25 placeholder:tracking-[0.28em]"
            />
            <span className="text-[11.5px] text-white/48 pl-1">
              Enter the 5-digit code shown on the host, or <span className="font-mono text-white/75">CODE@IP</span>.
            </span>
          </div>

          <div className="flex flex-col gap-1.5">
            <label htmlFor="join-output" className="text-[11px] font-medium text-white/60 pl-1">
              Output Device
            </label>
            <select
              id="join-output"
              className="lg-input w-full h-10 rounded-full px-4 text-[13px] font-medium"
              value={s.joinOutput}
              onChange={(e) => s.set({ joinOutput: e.target.value })}
            >
              {s.outputDevices.map((d) => (
                <option key={d.id} value={d.name}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>

          <div className="flex flex-col gap-1.5">
            <button
              type="button"
              onClick={() => setShowAdvancedJoin(!showAdvancedJoin)}
              className="flex items-center justify-between text-[11px] font-medium text-white/50 hover:text-white/78 transition-colors px-1"
            >
              <span>Advanced (custom relay URL)</span>
              <ChevronDown className={`w-3.5 h-3.5 transition-transform ${showAdvancedJoin ? "rotate-180" : ""}`} />
            </button>
            {showAdvancedJoin && (
              <input
                id="join-relay-url"
                type="text"
                placeholder="Default: wss://syncspeaker-relay.onrender.com"
                value={s.relayUrl}
                onChange={(e) => s.set({ relayUrl: e.target.value })}
                className="lg-input w-full h-9 rounded-full px-3.5 text-[12px] font-mono placeholder:font-sans placeholder:text-white/35"
              />
            )}
          </div>

          <button
            type="button"
            onClick={() => s.join()}
            disabled={busy}
            className="lg-btn-emerald h-11 rounded-full text-[13.5px] font-semibold flex items-center justify-center gap-1.5"
          >
            {s.busy === "join" ? "Searching for Session…" : "Join Session"}
            {s.busy !== "join" && <ArrowUpRight className="w-4 h-4" />}
          </button>

          {/* Discovered Sessions List */}
          <div className="flex flex-col gap-2.5 pt-1 flex-1">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-semibold uppercase tracking-wider text-white/50">
                Nearby on Network
              </span>
              <button
                type="button"
                onClick={s.scan}
                disabled={s.scanning}
                className="lg-btn h-6 px-2.5 rounded-full text-[10.5px] font-medium flex items-center gap-1.5"
              >
                <RefreshCw className={`w-3 h-3 ${s.scanning ? "animate-spin text-emerald-200" : ""}`} />
                {s.scanning ? "Scanning…" : `${s.discovered.length} found`}
              </button>
            </div>

            <div className="flex flex-col gap-2 max-h-40 overflow-y-auto pr-0.5">
              {s.discovered.length === 0 && !s.scanning && (
                <div className="lg-well rounded-2xl px-3.5 py-3 text-[12px] text-white/48 text-center">
                  No hosts discovered yet. You can always type a session code above.
                </div>
              )}
              {s.discovered.map((host) => (
                <div
                  key={host.code}
                  className="lg-card rounded-2xl px-3.5 py-2.5 flex items-center justify-between gap-3 hover:bg-white/[0.1] transition-colors"
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span className="w-2 h-2 rounded-full bg-emerald-300 shrink-0 shadow-[0_0_8px_rgba(56,229,167,0.9)]" />
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium text-white truncate">{host.name}</div>
                      <div className="text-[11px] text-white/52 font-mono tabular truncate selectable">
                        {spacedCode(host.code)} · {host.address}
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={busy || !host.compatible}
                    onClick={() => s.join(host.code)}
                    title={host.compatible ? "" : "This computer runs a different version of SyncSpeaker"}
                    className={`h-7 px-3.5 rounded-full text-[11.5px] font-semibold shrink-0 ${
                      host.compatible ? "lg-btn-emerald" : "lg-btn"
                    }`}
                  >
                    {host.compatible ? "Join" : "Update"}
                  </button>
                </div>
              ))}
            </div>
          </div>
        </section>
      </div>
    </div>
  );
};
