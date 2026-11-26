import React, { useState } from "react";
import { Activity, FileAudio, Laptop, RefreshCw, Settings2 } from "lucide-react";
import { formatTime, spacedCode, useAppStore } from "../store/useAppStore";

/** What a computer needs before it can share everything it plays */
function loopbackHelp(platform: string | undefined) {
  switch (platform) {
    case "windows":
      return "install the free VB-CABLE driver, set Windows' sound output to “CABLE Input”, and share “CABLE Output”";
    case "linux":
      return "create a virtual output (pactl load-module module-null-sink sink_name=syncspeaker), make it the default, and share its monitor";
    default:
      return "update to macOS 14.2 or later, or install the free BlackHole driver";
  }
}

const Label: React.FC<{ htmlFor?: string; children: React.ReactNode }> = ({ htmlFor, children }) => (
  <label htmlFor={htmlFor} className="font-mono text-[11px] uppercase font-bold tracking-wider">
    {children}
  </label>
);

const selectClass =
  "w-full border-2 border-ink px-2 py-2 font-mono text-xs font-bold focus:outline-none focus:bg-acid/30 min-w-0";

export const IdleModeSelector: React.FC = () => {
  const s = useAppStore();
  const [showOptions, setShowOptions] = useState(false);
  const busy = s.busy !== null;
  const sources = s.devices?.sources ?? [];

  return (
    <div className="p-6 flex flex-col gap-6">
      {/* HERO */}
      <section className="relative bg-ink text-paper p-6 overflow-hidden neo-shadow">
        <div className="absolute right-0 top-0 bottom-0 w-1/3 opacity-20 pointer-events-none">
          <svg className="w-full h-full" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
            <defs>
              <pattern id="dots" x="0" y="0" width="12" height="12" patternUnits="userSpaceOnUse">
                <circle cx="2" cy="2" r="1.5" fill="#fafaf5" />
              </pattern>
            </defs>
            <rect width="100%" height="100%" fill="url(#dots)" />
          </svg>
        </div>
        <div className="relative flex flex-col gap-4">
          <div className="flex items-center justify-between border-b border-paper/20 pb-2 gap-4">
            <span className="font-mono text-xs uppercase tracking-widest text-acid">
              Every computer on your network becomes one speaker system
            </span>
            <span className="font-mono text-xs border border-paper/30 px-2 py-0.5 shrink-0">READY</span>
          </div>
          <div className="flex items-end justify-between gap-4 flex-wrap">
            <h1 className="font-display text-4xl uppercase tracking-tighter leading-none m-0">Sync the room.</h1>
            <div className="bg-acid text-acid-ink p-3 border border-ink font-mono text-xs flex flex-col gap-0.5">
              <span className="font-bold">ONE CODE, EVERY SPEAKER</span>
              <span className="opacity-80">Host here, then type the code on the others</span>
            </div>
          </div>
        </div>
      </section>

      <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-stretch">
        {/* HOST */}
        <section className="bg-white border-2 border-ink p-6 flex flex-col gap-4 neo-shadow">
          <div className="flex items-center justify-between border-b-2 border-ink pb-2">
            <span className="bg-ink text-paper px-2 py-1 font-mono text-xs uppercase font-bold">Share this computer</span>
            <span className="font-mono text-xs text-moss">HOST</span>
          </div>

          <div className="grid grid-cols-2 border-2 border-ink" role="tablist">
            {(["sound", "file"] as const).map((tab) => (
              <button
                key={tab}
                type="button"
                role="tab"
                aria-selected={s.hostTab === tab}
                onClick={() => s.set({ hostTab: tab })}
                className={`py-2 font-mono text-xs font-bold uppercase flex items-center justify-center gap-2 ${
                  s.hostTab === tab ? "bg-ink text-acid" : "bg-white hover:bg-haze"
                } ${tab === "file" ? "border-l-2 border-ink" : ""}`}
              >
                {tab === "sound" ? <Laptop className="w-4 h-4" /> : <FileAudio className="w-4 h-4" />}
                {tab === "sound" ? "This computer's sound" : "A WAV file"}
              </button>
            ))}
          </div>

          {s.hostTab === "sound" ? (
            <div className="flex flex-col gap-3">
              {sources.length > 0 ? (
                <div className="flex flex-col gap-1">
                  <Label htmlFor="source">Sound to share</Label>
                  <select
                    id="source"
                    className={selectClass}
                    value={s.soundSource}
                    onChange={(e) => s.set({ soundSource: e.target.value })}
                  >
                    {sources.map((source) => (
                      <option key={source.id} value={source.id}>
                        {source.label}
                      </option>
                    ))}
                  </select>
                  <p className="font-body text-xs text-moss leading-snug">
                    {!sources.find((x) => x.id === s.soundSource)?.builtin
                      ? "Shares what this computer plays through that device. Point the system's sound output at it after you start."
                      : s.appInfo?.platform === "windows"
                        ? "Everything this PC plays is shared, nothing to install. Its own speakers keep playing it live, half a second ahead of the others; install VB-CABLE for exact sync."
                        : "Everything this computer plays is shared. While hosting, its own sound is muted and you hear the copy that is in step with the other speakers."}
                  </p>
                </div>
              ) : (
                <div className="bg-alert-soft border-2 border-ink p-3 font-body text-sm leading-snug">
                  SyncSpeaker shares only what this computer plays, never the microphone. This computer can't capture its
                  own sound yet: {loopbackHelp(s.appInfo?.platform)}. You can still share a WAV file.
                </div>
              )}
            </div>
          ) : (
            <div className="flex flex-col gap-3">
              <button
                type="button"
                onClick={s.chooseFile}
                className="border-2 border-dashed border-ink bg-fog hover:bg-haze p-5 flex flex-col items-center gap-2 text-center"
              >
                <span className="w-11 h-11 bg-ink flex items-center justify-center neo-shadow-sm">
                  <Activity className="w-6 h-6 text-acid" />
                </span>
                <span className="font-display text-sm uppercase tracking-tight">Drop a WAV file here, or click to choose</span>
                <span className="font-mono text-[11px] bg-mist border border-ink px-2 py-0.5">
                  ANY RATE · 8–32 BIT OR FLOAT · MONO OR STEREO
                </span>
              </button>

              {s.file && (
                <div className="bg-mist border-2 border-ink p-3 flex items-center justify-between gap-3 neo-shadow-sm">
                  <div className="flex flex-col min-w-0">
                    <span className="font-mono text-xs font-bold truncate selectable">{s.file.name}</span>
                    <span className="font-mono text-[11px] text-moss">
                      {formatTime(s.file.duration_ms)} · {(s.file.sample_rate / 1000).toFixed(1)} kHz · {s.file.bit_depth}-bit ·{" "}
                      {s.file.channels === 1 ? "mono" : s.file.channels === 2 ? "stereo" : `${s.file.channels} ch`} ·{" "}
                      {(s.file.file_size_bytes / (1024 * 1024)).toFixed(1)} MB
                    </span>
                    {s.audition && (
                      <span className="font-mono text-[11px] text-olive font-bold">
                        PREVIEW {formatTime(s.audition.position_ms)} / {formatTime(s.audition.duration_ms)}
                      </span>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={s.toggleAudition}
                    className={`px-3 py-1 border border-ink font-mono text-xs font-bold uppercase neo-shadow-sm neo-press shrink-0 ${
                      s.audition ? "bg-acid" : "bg-paper hover:bg-acid"
                    }`}
                  >
                    {s.audition ? "Stop" : "Preview"}
                  </button>
                </div>
              )}
            </div>
          )}

          {showOptions && (
            <div className="flex flex-col gap-3 border-2 border-ink bg-fog p-3">
              <div className="flex flex-col gap-1">
                <Label htmlFor="host-output">Play here through</Label>
                <select
                  id="host-output"
                  className={selectClass}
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
              <div className="flex flex-col gap-1">
                <Label htmlFor="custom-code">Your own code (optional)</Label>
                <input
                  id="custom-code"
                  inputMode="numeric"
                  placeholder="Made up for you"
                  value={s.customCode}
                  onChange={(e) => s.set({ customCode: e.target.value })}
                  className="border-2 border-ink px-2 py-2 font-mono text-sm font-bold focus:outline-none focus:bg-acid/30"
                />
              </div>
              <label className="flex items-start gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={s.internet}
                  onChange={(e) => s.set({ internet: e.target.checked })}
                  className="mt-0.5"
                />
                <span className="font-body text-sm leading-snug">
                  Let computers on other networks join too
                  <span className="block text-xs text-moss">
                    Sends the audio through the public relay bore.pub, unencrypted. Leave off on the same Wi-Fi.
                  </span>
                </span>
              </label>
            </div>
          )}

          <div className="mt-auto flex">
            <button
              type="button"
              onClick={s.startHosting}
              disabled={busy || (s.hostTab === "sound" && sources.length === 0) || (s.hostTab === "file" && !s.file)}
              className="flex-1 bg-acid text-acid-ink border-2 border-r-0 border-ink py-3 px-4 font-display text-sm uppercase tracking-wider neo-shadow neo-press hover:bg-acid-dim"
            >
              {s.busy === "host" ? "Starting…" : "[ Start hosting"}
            </button>
            <button
              type="button"
              aria-label="Hosting options"
              aria-expanded={showOptions}
              onClick={() => setShowOptions(!showOptions)}
              className={`w-14 border-2 border-ink flex items-center justify-center neo-shadow neo-press ${
                showOptions ? "bg-ink text-paper" : "bg-white hover:bg-ink hover:text-paper"
              }`}
            >
              <Settings2 className="w-5 h-5" />
            </button>
          </div>
        </section>

        {/* JOIN */}
        <section className="bg-acid text-acid-ink border-2 border-ink p-6 flex flex-col gap-4 neo-shadow">
          <div className="flex items-center justify-between border-b-2 border-ink pb-2">
            <span className="bg-ink text-acid px-2 py-1 font-mono text-xs uppercase font-bold">Play on this computer</span>
            <span className="font-mono text-xs font-bold">SPEAKER</span>
          </div>

          <div className="flex flex-col gap-1">
            <Label htmlFor="join-code">Session code</Label>
            <input
              id="join-code"
              inputMode="numeric"
              placeholder="e.g. 48213"
              value={s.joinInput}
              onChange={(e) => s.set({ joinInput: e.target.value })}
              onKeyDown={(e) => e.key === "Enter" && !busy && s.join()}
              className="w-full bg-paper border-[3px] border-ink py-2.5 px-3 font-mono text-xl tracking-[0.25em] font-bold focus:outline-none focus:bg-white placeholder:text-sm placeholder:tracking-normal"
            />
            <span className="font-body text-xs">Shown on the computer that is hosting. Or type CODE@ADDRESS.</span>
          </div>

          <div className="flex flex-col gap-1">
            <Label htmlFor="join-output">Play through</Label>
            <select
              id="join-output"
              className={`${selectClass} bg-paper`}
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

          <button
            type="button"
            onClick={() => s.join()}
            disabled={busy}
            className="w-full bg-ink text-acid border-2 border-ink py-3 px-4 font-display text-sm uppercase tracking-wider neo-shadow neo-press hover:bg-white hover:text-ink"
          >
            {s.busy === "join" ? "Looking for the session…" : "[ Join as speaker ↗ ]"}
          </button>

          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between pb-1 border-b border-ink/40">
              <span className="font-mono text-xs uppercase font-bold tracking-widest">Sessions on this network</span>
              <button
                type="button"
                onClick={s.scan}
                disabled={s.scanning}
                className="flex items-center gap-1 font-mono text-[11px] bg-ink text-paper px-1.5 py-0.5"
              >
                <RefreshCw className={`w-3 h-3 ${s.scanning ? "animate-spin" : ""}`} />
                {s.scanning ? "SCANNING" : `${s.discovered.length} FOUND`}
              </button>
            </div>
            <div className="flex flex-col gap-2 max-h-44 overflow-y-auto">
              {s.discovered.length === 0 && !s.scanning && (
                <span className="font-body text-xs">
                  None found. Sessions on networks that block discovery won't show here, but their code still works.
                </span>
              )}
              {s.discovered.map((host) => (
                <div key={host.code} className="flex items-center justify-between bg-paper border border-ink p-2 neo-shadow-sm gap-2">
                  <div className="flex flex-col min-w-0">
                    <span className="font-mono text-xs font-bold uppercase truncate">{host.name}</span>
                    <span className="font-mono text-[11px] text-stone selectable">
                      CODE {spacedCode(host.code)} · {host.address}
                    </span>
                  </div>
                  <button
                    type="button"
                    disabled={busy || !host.compatible}
                    onClick={() => s.join(host.code)}
                    title={host.compatible ? "" : "That computer runs a different version of SyncSpeaker"}
                    className="px-2.5 py-1 bg-acid border border-ink font-mono text-xs font-bold hover:bg-ink hover:text-acid neo-shadow-sm neo-press shrink-0"
                  >
                    {host.compatible ? "[ JOIN ↗ ]" : "UPDATE NEEDED"}
                  </button>
                </div>
              ))}
            </div>
          </div>
        </section>
      </div>

      <div className="bg-mist border-2 border-ink p-3 neo-shadow flex flex-wrap items-center gap-3 font-mono text-xs">
        <span className="bg-ink text-paper px-1.5 py-0.5 font-bold">THIS COMPUTER</span>
        <span className="font-bold">{s.appInfo?.device_name ?? "—"}</span>
        <span className="text-stone">/</span>
        <span className="selectable">{s.localAddresses.join(", ") || "no network"}</span>
        <span className="text-stone">/</span>
        <span>TCP 4953</span>
        <span className="text-stone">/</span>
        <span>PROTOCOL v{s.appInfo?.protocol_version ?? "—"}</span>
      </div>
    </div>
  );
};
