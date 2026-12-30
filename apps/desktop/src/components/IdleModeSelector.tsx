import React, { useEffect, useState } from "react";
import {
  ArrowUpRight,
  ChevronDown,
  Globe,
  Lock,
  Play,
  RefreshCw,
  Sliders,
  Wifi,
} from "lucide-react";
import { spacedCode, pickActiveMusicApp, useAppStore } from "../store/useAppStore";
import { GlassSelect } from "./GlassSelect";
import { ServerGuideModal } from "./ServerGuideModal";

const Toggle: React.FC<{ checked: boolean; onChange: (v: boolean) => void; id?: string }> = ({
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
    className={`w-12 h-6 border font-mono text-[10px] font-bold uppercase tracking-wider shrink-0 transition-colors ${
      checked
        ? "bg-[#22e58b] border-[#22e58b] text-black"
        : "bg-black/45 border-[#404040] text-white/55 hover:border-white"
    }`}
  >
    {checked ? "ON" : "OFF"}
  </button>
);

/**
 * Home Screen — Exact Wireframe 1:
 *   Top: Full-width horizontal banner box
 *   Middle: 2 equal edgy boxes separated by a 1px vertical line (Share Sound | Join a Room + Near You)
 *   Bottom: 5-cell sharp horizontal RGB scene strip
 */
export const IdleModeSelector: React.FC = () => {
  const s = useAppStore();
  const [showOptions, setShowOptions] = useState(false);
  const [showAdvancedHost, setShowAdvancedHost] = useState(false);
  const [showAdvancedJoin, setShowAdvancedJoin] = useState(false);
  const [showServerGuide, setShowServerGuide] = useState(false);

  const busy = s.busy !== null;
  const sources = s.devices?.sources ?? [];
  const activeSource = sources.find((x) => x.id === s.soundSource);
  const currentQueue = s.queue.items.find((i) => i.id === s.queue.current_id) ?? null;
  const activeApp = pickActiveMusicApp(s.musicApps, currentQueue?.source);

  useEffect(() => {
    if (!s.devices || !s.appInfo) {
      s.init();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="w-full flex-1 min-h-0 flex flex-col overflow-hidden bg-transparent">
      {/* TOP HORIZONTAL BANNER BOX — fixed in place */}
      <section className="relative shrink-0 overflow-hidden border-b border-[#262626] h-[232px] px-7 pt-12 pb-8 flex items-end justify-between gap-6">
        <div className="relative z-10 flex flex-col gap-2.5 max-w-[540px]">
          <div className="font-mono text-[10px] uppercase tracking-[0.18em] text-[#22e58b]">
            {s.ytPlayer.active
              ? `${s.ytPlayer.playing ? "NOW PLAYING" : "PAUSED"} // ${s.ytPlayer.title || "YouTube Music"}`
              : activeApp?.title
                ? `${activeApp.playing ? "NOW PLAYING" : "PAUSED"} // ${activeApp.title}${activeApp.artist ? ` — ${activeApp.artist}` : ""}`
                : "SYNCHRONIZED MULTI-SPEAKER SYSTEM"}
          </div>
          <h1 className="font-bold tracking-[-0.03em] leading-[0.98] text-white uppercase">
            <span className="block text-[32px]">Play every device</span>
            <span className="block text-[32px]">
              in{" "}
              <span
                className="text-[52px] leading-[0.92] tracking-[-0.04em]"
                style={{
                  background: "linear-gradient(90deg, #b8ff00 0%, #22e58b 65%, #10b981 100%)",
                  WebkitBackgroundClip: "text",
                  WebkitTextFillColor: "transparent",
                }}
              >
                unison.
              </span>
            </span>
          </h1>
          <p className="text-[13.5px] text-white/60 max-w-[440px]">
            Share Spotify, Apple Music, or YouTube Music across rooms using a 5-digit code. Zero echo. Zero cables.
          </p>
        </div>
      </section>

      {/* MIDDLE 50/50 SPLIT — scrolls independently below the pinned banner */}
      <div className="flex-1 min-h-0 overflow-y-auto bg-transparent">
        <div className="min-h-full grid grid-cols-1 lg:grid-cols-2 divide-y lg:divide-y-0 lg:divide-x divide-[#262626]">
        {/* LEFT BOX: SHARE SOUND (HOST) */}
        <section className="p-6 flex flex-col gap-5">
          <div className="flex items-center justify-between pb-3 border-b border-[#262626]">
            <div>
              <div className="font-mono text-[10px] uppercase tracking-[0.16em] text-white/45">
                01 // BROADCAST
              </div>
              <h2 className="text-[20px] font-bold text-white uppercase tracking-tight mt-0.5">
                Share Sound
              </h2>
            </div>
            <span className="px-2.5 py-1 border border-[#22e58b] text-[#22e58b] font-mono text-[10px] font-bold uppercase tracking-[0.14em]">
              HOST
            </span>
          </div>

          <div className="flex flex-col gap-2">
            <label htmlFor="sound-source" className="font-mono text-[10.5px] uppercase tracking-[0.12em] text-white/60">
              Audio Source
            </label>
            {sources.length > 0 ? (
              <GlassSelect
                id="sound-source"
                value={s.soundSource}
                onChange={(v) => s.set({ soundSource: v })}
                options={sources.map((src) => ({ value: src.id, label: src.label }))}
                placeholder="Choose audio source"
              />
            ) : (
              <div className="lg-input h-10 px-3 flex items-center font-mono text-[11.5px] text-white/45">
                Detecting audio sources…
              </div>
            )}
            <p className="text-[11.5px] text-white/45">
              {activeSource?.builtin
                ? "Captures Spotify, Apple Music, YouTube Music, or any sound playing on this Mac."
                : "Streams audio routed to the selected device."}
            </p>
          </div>

          {/* Collapsible More Options Box */}
          <div className="border border-[#262626]">
            <button
              type="button"
              onClick={() => setShowOptions(!showOptions)}
              className="w-full h-10 px-4 bg-black/25 hover:bg-black/45 flex items-center justify-between font-mono text-[11px] uppercase tracking-[0.12em] text-white/85 transition-colors"
            >
              <span className="flex items-center gap-2">
                <Sliders className="w-3.5 h-3.5" />
                More Options
              </span>
              <ChevronDown className={`w-4 h-4 transition-transform ${showOptions ? "rotate-180" : ""}`} />
            </button>

            {showOptions && (
              <div className="border-t border-[#262626] divide-y divide-[#262626]">
                <div className="p-4 flex flex-col gap-1.5">
                  <label htmlFor="host-output" className="font-mono text-[10px] uppercase tracking-[0.12em] text-white/55">
                    Play On This Computer Too
                  </label>
                  <GlassSelect
                    id="host-output"
                    value={s.hostOutput}
                    onChange={(v) => s.set({ hostOutput: v })}
                    options={s.outputDevices.map((d) => ({
                      value: d.name,
                      label: d.name,
                      isBluetooth: d.is_bluetooth,
                      isDefault: d.is_default,
                    }))}
                    placeholder="Select speakers"
                  />
                </div>

                <div className="p-4 flex flex-col gap-1.5">
                  <label htmlFor="custom-code" className="font-mono text-[10px] uppercase tracking-[0.12em] text-white/55">
                    Custom 5-Digit Code (Optional)
                  </label>
                  <input
                    id="custom-code"
                    inputMode="numeric"
                    placeholder="AUTO"
                    value={s.customCode}
                    onChange={(e) => s.set({ customCode: e.target.value })}
                    className="lg-input h-9 px-3 font-mono text-[13px] tracking-[0.2em] placeholder:text-white/25"
                  />
                </div>

                <div className="p-4 flex flex-col gap-3">
                  <div className="flex items-center justify-between gap-3">
                    <div>
                      <div className="text-[12.5px] font-semibold text-white flex items-center gap-1.5">
                        <Wifi className="w-3.5 h-3.5 text-[#22e58b]" />
                        Smoother over Wi-Fi
                      </div>
                      <div className="text-[11px] text-white/45">
                        {s.appInfo === null
                          ? "Checking Opus support…"
                          : s.appInfo.opus_available
                            ? "Uses less data so music never skips."
                            : "Unavailable on this build."}
                      </div>
                    </div>
                    <Toggle
                      id="use-opus"
                      checked={Boolean(s.appInfo?.opus_available !== false && s.useOpus)}
                      onChange={(v) => s.set({ useOpus: v })}
                    />
                  </div>
                  {s.appInfo?.opus_available !== false && s.useOpus && (
                    <div className="grid grid-cols-3 border border-[#333333] divide-x divide-[#333333]">
                      {[
                        { kbps: 128, label: "Data Saver" },
                        { kbps: 192, label: "Balanced" },
                        { kbps: 256, label: "Best" },
                      ].map(({ kbps, label }) => (
                        <button
                          key={kbps}
                          type="button"
                          onClick={() => s.set({ opusBitrateKbps: kbps })}
                          className={`h-8 font-mono text-[10px] uppercase tracking-[0.08em] font-bold transition-colors ${
                            s.opusBitrateKbps === kbps
                              ? "bg-[#22e58b] text-black"
                              : "bg-black/45 text-white/60 hover:text-white"
                          }`}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  )}
                </div>

                <div className="p-4 flex items-center justify-between gap-3">
                  <div>
                    <div className="text-[12.5px] font-semibold text-white flex items-center gap-1.5">
                      <Lock className="w-3.5 h-3.5 text-[#22e58b]" />
                      Private Listening
                    </div>
                    <div className="text-[11px] text-white/45">Encrypts sound with your room code.</div>
                  </div>
                  <Toggle id="encrypt-session" checked={s.encrypted} onChange={(v) => s.set({ encrypted: v })} />
                </div>

                <div className="p-4 flex items-center justify-between gap-3">
                  <div>
                    <div className="text-[12.5px] font-semibold text-white flex items-center gap-1.5">
                      <Globe className="w-3.5 h-3.5 text-[#ff9f0a]" />
                      Different Wi-Fi / Hotspot
                    </div>
                    <div className="text-[11px] text-white/45">Works across campus Wi-Fi or mobile data.</div>
                  </div>
                  <Toggle id="internet-relay" checked={s.internet} onChange={(v) => s.set({ internet: v })} />
                </div>

                <div className="p-4 flex flex-col gap-2">
                  <button
                    type="button"
                    onClick={() => setShowAdvancedHost(!showAdvancedHost)}
                    className="flex items-center justify-between font-mono text-[10px] uppercase tracking-[0.12em] text-white/50 hover:text-white"
                  >
                    <span>Custom Relay Server</span>
                    <ChevronDown className={`w-3.5 h-3.5 transition-transform ${showAdvancedHost ? "rotate-180" : ""}`} />
                  </button>
                  {showAdvancedHost && (
                    <>
                      <input
                        type="text"
                        placeholder="Default: built-in Unison server"
                        value={s.relayUrl}
                        onChange={(e) => s.set({ relayUrl: e.target.value })}
                        className="lg-input h-8 px-3 font-mono text-[11px]"
                      />
                      <button
                        type="button"
                        onClick={() => setShowServerGuide(true)}
                        className="self-end font-mono text-[10px] uppercase text-[#22e58b] hover:underline"
                      >
                        Setup Guide →
                      </button>
                    </>
                  )}
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={s.startHosting}
            disabled={busy || sources.length === 0}
            className="lg-btn-accent h-11 font-mono text-[12px] font-bold uppercase tracking-[0.14em] flex items-center justify-center gap-2"
          >
            <Play className="w-3.5 h-3.5 fill-current" />
            {s.busy === "host" ? "Starting…" : "Start Sharing"}
          </button>
        </section>

        {/* RIGHT BOX: JOIN A ROOM + ROOMS NEAR YOU */}
        <section className="p-6 flex flex-col gap-5">
          <div className="flex items-center justify-between pb-3 border-b border-[#262626]">
            <div>
              <div className="font-mono text-[10px] uppercase tracking-[0.16em] text-white/45">
                02 // RECEIVE
              </div>
              <h2 className="text-[20px] font-bold text-white uppercase tracking-tight mt-0.5">
                Join a Room
              </h2>
            </div>
            <span className="px-2.5 py-1 border border-[#404040] text-white/75 font-mono text-[10px] font-bold uppercase tracking-[0.14em]">
              LISTEN
            </span>
          </div>

          <div className="flex flex-col gap-2">
            <label htmlFor="join-code" className="font-mono text-[10.5px] uppercase tracking-[0.12em] text-white/60">
              5-Digit Room Code
            </label>
            <input
              id="join-code"
              inputMode="numeric"
              placeholder="48213"
              value={s.joinInput}
              onChange={(e) => s.set({ joinInput: e.target.value })}
              onKeyDown={(e) => e.key === "Enter" && s.join()}
              className="lg-input h-14 px-4 text-center font-mono text-[28px] font-bold tracking-[0.28em] placeholder:text-white/18"
            />
          </div>

          <div className="flex flex-col gap-2">
            <label htmlFor="join-output" className="font-mono text-[10.5px] uppercase tracking-[0.12em] text-white/60">
              Output Speaker
            </label>
            <GlassSelect
              id="join-output"
              value={s.joinOutput}
              onChange={(v) => s.set({ joinOutput: v })}
              options={s.outputDevices.map((d) => ({
                value: d.name,
                label: d.name,
                isBluetooth: d.is_bluetooth,
                isDefault: d.is_default,
              }))}
              placeholder="Select speakers"
            />
          </div>

          <div className="border-t border-b border-[#262626] py-3">
            <button
              type="button"
              onClick={() => setShowAdvancedJoin(!showAdvancedJoin)}
              className="w-full flex items-center justify-between font-mono text-[10px] uppercase tracking-[0.12em] text-white/50 hover:text-white"
            >
              <span>Custom Relay Server</span>
              <ChevronDown className={`w-3.5 h-3.5 transition-transform ${showAdvancedJoin ? "rotate-180" : ""}`} />
            </button>
            {showAdvancedJoin && (
              <div className="mt-2 flex flex-col gap-1.5">
                <input
                  type="text"
                  placeholder="Default: built-in Unison server"
                  value={s.relayUrl}
                  onChange={(e) => s.set({ relayUrl: e.target.value })}
                  className="lg-input h-8 px-3 font-mono text-[11px]"
                />
                <button
                  type="button"
                  onClick={() => setShowServerGuide(true)}
                  className="self-end font-mono text-[10px] uppercase text-[#22e58b] hover:underline"
                >
                  Setup Guide →
                </button>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={() => s.join()}
            disabled={busy}
            className="lg-btn-emerald h-11 font-mono text-[12px] font-bold uppercase tracking-[0.14em] flex items-center justify-center gap-2"
          >
            {s.busy === "join" ? "FINDING ROOM…" : "JOIN ROOM"}
            {s.busy !== "join" && <ArrowUpRight className="w-4 h-4" />}
          </button>

          {/* Rooms Near You Table */}
          <div className="border border-[#262626] flex flex-col">
            <div className="h-9 px-3 bg-black/25 border-b border-[#262626] flex items-center justify-between">
              <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-white/55">
                Rooms Near You ({s.discovered.length})
              </span>
              <button
                type="button"
                onClick={s.scan}
                disabled={s.scanning}
                className="font-mono text-[10px] uppercase text-white/70 hover:text-white flex items-center gap-1"
              >
                <RefreshCw className={`w-3 h-3 ${s.scanning ? "animate-spin text-[#22e58b]" : ""}`} />
                SCAN
              </button>
            </div>
            <div className="divide-y divide-[#262626] max-h-36 overflow-y-auto">
              {s.discovered.length === 0 && !s.scanning && (
                <div className="px-3 py-4 text-center font-mono text-[10.5px] text-white/38 uppercase tracking-wider">
                  No rooms found on LAN
                </div>
              )}
              {s.discovered.map((host) => (
                <div key={host.code} className="px-3 py-2 flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-[12px] font-semibold text-white truncate">{host.name}</div>
                    <div className="font-mono text-[10px] text-white/45 truncate">
                      {spacedCode(host.code)} // {host.address}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={busy || !host.compatible}
                    onClick={() => s.join(host.code)}
                    className="h-7 px-3 bg-[#22e58b] text-black font-mono text-[10px] font-bold uppercase shrink-0"
                  >
                    {host.compatible ? "JOIN" : "UPD"}
                  </button>
                </div>
              ))}
            </div>
          </div>
        </section>
        </div>
      </div>

      {showServerGuide && <ServerGuideModal onClose={() => setShowServerGuide(false)} />}
    </div>
  );
};
