import React, { useEffect, useState } from "react";
import { Check, Copy, LogOut, Volume2, VolumeX, WifiOff } from "lucide-react";
import { spacedCode, useAppStore } from "../store/useAppStore";

const sliderFill = (pct: number, color = "rgba(56, 229, 167, 0.92)") =>
  ({
    "--slider-bg": `linear-gradient(to right, ${color} 0%, ${color} ${pct}%, rgba(255,255,255,0.14) ${pct}%, rgba(255,255,255,0.14) 100%)`,
  }) as React.CSSProperties;

const MetricCard: React.FC<{
  label: string;
  value: string;
  note: string;
  accent?: "emerald" | "amber" | "rose" | "neutral";
  fillPct?: number;
}> = ({ label, value, note, accent = "neutral", fillPct }) => {
  const valueClass =
    accent === "emerald"
      ? "text-emerald-200"
      : accent === "amber"
        ? "text-amber-200"
        : accent === "rose"
          ? "text-rose-200"
          : "text-white";
  return (
    <div className="lg-card rounded-[22px] p-4 flex flex-col gap-1.5">
      <span className="text-[11px] font-medium text-white/55">{label}</span>
      <span className={`font-mono text-[22px] font-semibold tracking-tight tabular selectable ${valueClass}`}>
        {value}
      </span>
      {fillPct !== undefined && (
        <div className="lg-well h-2 w-full rounded-full overflow-hidden mt-0.5">
          <div
            className={`h-full rounded-full transition-all duration-300 ${
              accent === "rose"
                ? "bg-rose-400"
                : "bg-gradient-to-r from-emerald-500 to-lime-400 shadow-[0_0_10px_rgba(48,209,88,0.65)]"
            }`}
            style={{ width: `${Math.max(0, Math.min(100, fillPct))}%` }}
          />
        </div>
      )}
      <span className="text-[11px] text-white/46 leading-snug">{note}</span>
    </div>
  );
};

export const ClientReceiverStation: React.FC = () => {
  const {
    status,
    clientTelemetry,
    outputDevices,
    setOutput,
    setLocalVolume,
    setLocalMute,
    setTrim,
    copyCode,
    stop,
    ask,
    busy,
  } = useAppStore();
  const client = status?.client;
  const [volume, setVolume] = useState(client?.local_volume ?? 1);
  const [trim, setTrimLocal] = useState(client?.trim_ms ?? 0);
  const [copied, setCopied] = useState(false);

  useEffect(() => setVolume(client?.local_volume ?? 1), [client?.local_volume]);
  useEffect(() => setTrimLocal(client?.trim_ms ?? 0), [client?.trim_ms]);
  if (!client) return null;

  const t = clientTelemetry;
  const host = client.settings;
  const hostChanged =
    host.volume !== 1 ||
    host.muted ||
    host.channel_mode !== "Stereo" ||
    host.delay_ms !== 0 ||
    host.phase_inverted ||
    host.balance !== 0;

  const volPct = Math.round(volume * 100);
  const fillPct = t?.jitter_fill_pct ?? Math.min(100, (client.buffer_ms / 500) * 100);

  const leave = () =>
    ask({
      title: "Leave this session?",
      message: "Audio playback will stop on this computer. You can rejoin anytime using the same session code.",
      confirmLabel: "Leave",
      destructive: true,
      onConfirm: stop,
    });

  const ringColor = !client.connected
    ? "border-rose-300/45"
    : client.ready
      ? "border-emerald-300/45"
      : "border-amber-300/45";

  return (
    <div className="w-full px-6 pt-10 pb-6 bg-transparent flex-1 flex flex-col gap-4">
      {/* Immersive Receiver Glass Hero */}
      <section className="lg-panel rounded-[28px] p-6 overflow-hidden">
        <div
          className="pointer-events-none absolute -top-20 -left-10 w-80 h-80 rounded-full blur-3xl opacity-45"
          style={{
            background: !client.connected
              ? "radial-gradient(circle, rgba(255,90,122,0.65) 0%, transparent 70%)"
              : client.ready
                ? "radial-gradient(circle, rgba(56,229,167,0.65) 0%, transparent 70%)"
                : "radial-gradient(circle, rgba(255,202,85,0.55) 0%, transparent 70%)",
          }}
        />
        <div className="flex items-center justify-between gap-6 flex-wrap">
          <div className="flex items-center gap-5 min-w-0">
            <div className="relative w-20 h-20 flex items-center justify-center shrink-0">
              {client.connected && (
                <>
                  <span className={`absolute inset-0 rounded-full border ${ringColor} animate-pulse-ring`} />
                  <span
                    className={`absolute inset-1 rounded-full border ${ringColor} animate-pulse-ring`}
                    style={{ animationDelay: "1.3s" }}
                  />
                </>
              )}
              <div className="lg-chrome relative w-14 h-14 rounded-full flex items-center justify-center">
                {!client.connected ? (
                  <WifiOff className="w-6 h-6 text-rose-200" />
                ) : (
                  <div className="flex items-center gap-1">
                    <span className="w-1 h-4 rounded-full bg-white/85 animate-eq-1" />
                    <span className="w-1 h-6 rounded-full bg-white animate-eq-2" />
                    <span className="w-1 h-4 rounded-full bg-white/85 animate-eq-3" />
                  </div>
                )}
              </div>
            </div>

            <div className="flex flex-col gap-1 min-w-0">
              <span
                className={`inline-flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider ${
                  !client.connected
                    ? "text-rose-200"
                    : client.ready
                      ? "text-emerald-200"
                      : "text-amber-200"
                }`}
              >
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    !client.connected
                      ? "bg-rose-400"
                      : client.ready
                        ? "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]"
                        : "bg-amber-300 animate-pulse"
                  }`}
                />
                {!client.connected ? "Disconnected" : client.ready ? "Locked in Sync" : "Matching Clocks"}
              </span>
              <h1 className="text-[26px] font-semibold tracking-tight text-white truncate">
                {client.host_name}
              </h1>
              <span className="text-[12px] text-white/55 font-mono tabular">
                Code {spacedCode(client.code)} · {client.route}
              </span>
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={async () => {
                if (await copyCode()) {
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1600);
                }
              }}
              className="lg-btn h-9 px-4 rounded-full flex items-center gap-1.5 text-[12px] font-medium"
            >
              {copied ? <Check className="w-3.5 h-3.5 text-emerald-300" /> : <Copy className="w-3.5 h-3.5" />}
              {copied ? "Copied" : "Copy Code"}
            </button>
            <button
              type="button"
              onClick={leave}
              disabled={busy === "stop"}
              className="lg-btn-danger h-9 px-4 rounded-full flex items-center gap-1.5 text-[12px] font-semibold"
            >
              <LogOut className="w-3.5 h-3.5" />
              {busy === "stop" ? "Leaving…" : "Leave"}
            </button>
          </div>
        </div>
      </section>

      {!client.connected && (
        <div className="lg-tint-rose rounded-[22px] p-4 text-[13px] text-rose-50 leading-relaxed">
          <strong className="block font-semibold mb-0.5">Session ended</strong>
          {client.ended_reason ?? "The host stopped broadcasting or the connection was lost."} Leave and rejoin when
          the host is back.
        </div>
      )}

      {/* Telemetry Lens Cards */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
        <MetricCard
          label="Clock Offset"
          value={`${client.offset_ms >= 0 ? "+" : ""}${client.offset_ms.toFixed(2)} ms`}
          note="Corrected continuously"
          accent={client.ready ? "emerald" : "amber"}
        />
        <MetricCard label="Round Trip" value={`${client.rtt_ms.toFixed(1)} ms`} note="Latency to host & back" />
        <MetricCard
          label="Clock Drift"
          value={`${client.drift_ms_per_sec.toFixed(3)} ms/s`}
          note="Compensated via resampling"
        />
        <MetricCard
          label="Jitter Buffer"
          value={`${client.buffer_ms.toFixed(0)} ms`}
          note={`${fillPct.toFixed(0)}% of 500 ms target`}
          accent={client.ready && client.buffer_ms <= 100 ? "rose" : "emerald"}
          fillPct={fillPct}
        />
      </div>

      {/* Controls Grid */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
        {/* This Speaker */}
        <section className="lg-panel rounded-[28px] p-6 flex flex-col gap-5">
          <h2 className="text-[15px] font-semibold text-white">This Speaker</h2>

          <div className="flex flex-col gap-1.5">
            <label htmlFor="client-output" className="text-[11px] font-medium text-white/58 pl-1">
              Output Device
            </label>
            <select
              id="client-output"
              value={client.output_device}
              disabled={busy === "output"}
              onChange={(e) => setOutput(e.target.value)}
              className="lg-input w-full h-10 rounded-full px-4 text-[13px] font-medium"
            >
              {!outputDevices.some((d) => d.name === client.output_device) && <option>{client.output_device}</option>}
              {outputDevices.map((d) => (
                <option key={d.id} value={d.name}>
                  {d.name}
                </option>
              ))}
            </select>
            {client.output_latency_ms !== null && (
              <span className="text-[11px] text-white/48 pl-1 font-mono tabular">
                Hardware latency: {client.output_latency_ms.toFixed(1)} ms
              </span>
            )}
          </div>

          <div className="flex items-center gap-3">
            <button
              type="button"
              aria-label={client.local_muted ? "Unmute this speaker" : "Mute this speaker"}
              onClick={() => setLocalMute(!client.local_muted)}
              className={`w-9 h-9 rounded-full flex items-center justify-center shrink-0 ${
                client.local_muted ? "lg-btn-danger" : "lg-btn"
              }`}
            >
              {client.local_muted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
            </button>
            <input
              type="range"
              min={0}
              max={100}
              value={volPct}
              style={sliderFill(volPct, client.local_muted ? "rgba(255,255,255,0.28)" : "rgba(56, 229, 167, 0.92)")}
              aria-label="Local volume"
              onChange={(e) => setVolume(Number(e.target.value) / 100)}
              onPointerUp={() => setLocalVolume(volume)}
              onKeyUp={() => setLocalVolume(volume)}
              className="lg-slider flex-1"
            />
            <span className="font-mono text-[11.5px] text-white/85 tabular w-10 text-right">{volPct}%</span>
          </div>

          <div className="lg-well rounded-[20px] p-4 flex flex-col gap-2">
            <div className="flex items-center justify-between text-[12px]">
              <label htmlFor="trim" className="font-medium text-white/90">
                Fine-Tune Timing
              </label>
              <span className="font-mono text-[11px] text-emerald-200 tabular">
                {trim === 0 ? "Aligned" : `${Math.abs(trim)} ms ${trim > 0 ? "later" : "earlier"}`}
              </span>
            </div>
            <input
              id="trim"
              type="range"
              min={-250}
              max={250}
              step={5}
              value={trim}
              aria-label="Fine-tune timing"
              onChange={(e) => setTrimLocal(Number(e.target.value))}
              onPointerUp={() => setTrim(trim)}
              onKeyUp={() => setTrim(trim)}
              onDoubleClick={() => {
                setTrimLocal(0);
                setTrim(0);
              }}
              className="lg-slider w-full"
            />
            <div className="flex justify-between text-[10px] font-mono text-white/42">
              <span>Earlier (−250 ms)</span>
              <span>Double-click to reset</span>
              <span>Later (+250 ms)</span>
            </div>
            <p className="text-[11.5px] text-white/52 leading-relaxed pt-0.5">
              Use this if Bluetooth speakers or a TV introduce an echo — slide left (“earlier”) until the room blends
              into one sound.
            </p>
          </div>
        </section>

        {/* Host Mix & Stream Stats */}
        <section className="lg-panel rounded-[28px] p-6 flex flex-col gap-4">
          <h2 className="text-[15px] font-semibold text-white">Host Mix &amp; Stream</h2>
          {hostChanged ? (
            <div className="grid grid-cols-2 gap-2.5 text-[12px]">
              <SettingItem label="Volume" value={host.muted ? "Muted" : `${Math.round(host.volume * 100)}%`} />
              <SettingItem label="Channels" value={host.channel_mode} />
              <SettingItem
                label="Delay"
                value={host.delay_ms === 0 ? "None" : `${host.delay_ms > 0 ? "+" : ""}${host.delay_ms.toFixed(1)} ms`}
              />
              <SettingItem
                label="Balance"
                value={
                  host.balance === 0
                    ? "Center"
                    : `${Math.round(Math.abs(host.balance) * 100)}% ${host.balance > 0 ? "Right" : "Left"}`
                }
              />
              <SettingItem label="Phase" value={host.phase_inverted ? "Inverted 180°" : "Normal"} />
            </div>
          ) : (
            <div className="lg-well rounded-[20px] p-4 text-[12.5px] text-white/58 leading-relaxed">
              Playing the unmodified master mix. Any volume, channel, balance, or delay adjustments made by the host
              appear here live.
            </div>
          )}

          <div className="lg-well mt-auto rounded-[20px] p-4 flex flex-col gap-2 text-[12px]">
            <div className="flex items-center justify-between">
              <span className="text-white/52">Packets Received</span>
              <span className="font-mono text-white/95 tabular">{client.packets_received.toLocaleString()}</span>
            </div>
            <div className="h-[1px] bg-white/[0.08]" />
            <div className="flex items-center justify-between">
              <span className="text-white/52">Late Packets Skipped</span>
              <span className={`font-mono tabular ${client.late_drops > 0 ? "text-amber-200" : "text-white/95"}`}>
                {client.late_drops.toLocaleString()}
              </span>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
};

const SettingItem: React.FC<{ label: string; value: string }> = ({ label, value }) => (
  <div className="lg-well rounded-2xl px-3.5 py-2.5 flex flex-col gap-0.5">
    <span className="text-[10.5px] text-white/48">{label}</span>
    <span className="font-mono text-[12.5px] font-medium text-white tabular">{value}</span>
  </div>
);
