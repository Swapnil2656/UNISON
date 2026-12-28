import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Globe,
  Pause,
  Play,
  Repeat,
  SlidersHorizontal,
  Square,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import type { ClientSpeakerInfo, HostStatus } from "../lib/api";
import { dbLabel, formatTime, formatUptime, isLoopback, spacedCode, useAppStore } from "../store/useAppStore";

const segmentsFor = (db: number, segments: number) =>
  db <= -60 ? 0 : Math.min(segments, Math.max(0, Math.round(((db + 60) / 63) * segments)));

const sliderFill = (pct: number, color = "rgba(130, 156, 255, 0.95)") =>
  ({
    "--slider-bg": `linear-gradient(to right, ${color} 0%, ${color} ${pct}%, rgba(255,255,255,0.14) ${pct}%, rgba(255,255,255,0.14) 100%)`,
  }) as React.CSSProperties;

const Meter: React.FC<{ label: string; db: number }> = ({ label, db }) => {
  const count = 28;
  const lit = segmentsFor(db, count);
  return (
    <div className="flex items-center gap-2.5">
      <span className="font-mono text-[10.5px] font-semibold text-white/55 w-3">{label}</span>
      <div className="grid grid-cols-28 gap-[3px] h-3.5 flex-1" aria-label={`${label} level ${db.toFixed(1)} dB`}>
        {Array.from({ length: count }).map((_, i) => {
          const on = i < lit;
          let color = "bg-white/[0.1]";
          if (on) {
            if (i >= 26) color = "bg-rose-400 shadow-[0_0_10px_rgba(255,107,139,0.85)]";
            else if (i >= 21) color = "bg-amber-300 shadow-[0_0_8px_rgba(255,202,85,0.65)]";
            else if (i >= 14) color = "bg-cyan-300 shadow-[0_0_6px_rgba(56,220,255,0.45)]";
            else color = "bg-emerald-300 shadow-[0_0_6px_rgba(56,229,167,0.45)]";
          }
          return <div key={i} className={`rounded-full transition-colors duration-75 ${color}`} />;
        })}
      </div>
    </div>
  );
};

const SyncPill: React.FC<{ status: ClientSpeakerInfo["status"] }> = ({ status }) => {
  if (status === "locked") {
    return (
      <span className="lg-tint-emerald inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10.5px] font-medium text-emerald-100 shrink-0">
        <span className="w-1.5 h-1.5 rounded-full bg-emerald-300 shadow-[0_0_6px_rgba(56,229,167,0.9)]" />
        In Sync
      </span>
    );
  }
  if (status === "muted") {
    return (
      <span className="lg-well inline-flex items-center px-2.5 py-0.5 rounded-full text-[10.5px] font-medium text-white/60 shrink-0">
        Muted
      </span>
    );
  }
  return (
    <span className="lg-tint-amber inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10.5px] font-medium text-amber-100 shrink-0">
      <span className="w-1.5 h-1.5 rounded-full bg-amber-300 animate-pulse" />
      Syncing
    </span>
  );
};

const SilenceNotice: React.FC<{ host: HostStatus }> = ({ host }) => {
  const { routeSound, busy, appInfo } = useAppStore();
  if (host.source_kind === "file" || host.silent_ms < 3000) return null;
  const routed = host.system_output === host.input_device;

  return (
    <div className="lg-tint-amber rounded-[22px] p-4 flex items-start gap-3">
      <AlertTriangle className="w-4 h-4 text-amber-200 shrink-0 mt-0.5" />
      <div className="text-[12.5px] text-amber-50 leading-relaxed flex flex-col gap-2">
        <span className="font-semibold">No audio reaching SyncSpeaker</span>
        {host.builtin_capture ? (
          <span>
            Play audio on this computer. If something is already playing, allow{" "}
            {appInfo?.platform === "macos" ? "SyncSpeaker" : "the app"} in System Settings › Privacy &amp; Security ›
            Screen &amp; System Audio Recording, then restart hosting.
          </span>
        ) : routed ? (
          <span>System audio is routed here. Start playing music or video.</span>
        ) : host.can_route_system_sound ? (
          <div className="flex flex-wrap items-center gap-3">
            <span>
              System audio currently outputs to <strong>{host.system_output ?? "another device"}</strong>, not{" "}
              <strong>{host.input_device}</strong>.
            </span>
            <button
              type="button"
              onClick={routeSound}
              disabled={busy !== null}
              className="lg-btn-accent h-7 px-3.5 rounded-full text-[11.5px] font-semibold"
            >
              Share System Sound
            </button>
          </div>
        ) : isLoopback(host.input_device) ? (
          <span>Set your system output device to feed {host.input_device}, then play audio.</span>
        ) : (
          <span>Nothing is arriving from {host.input_device}.</span>
        )}
      </div>
    </div>
  );
};

const SpeakerCard: React.FC<{ client: ClientSpeakerInfo }> = ({ client }) => {
  const { speaker, removeSpeaker, testTone, ask } = useAppStore();
  const [volume, setVolume] = useState(client.volume);
  useEffect(() => setVolume(client.volume), [client.volume]);

  const volPct = Math.round(volume * 100);

  return (
    <div className="lg-card rounded-[22px] p-4 flex flex-col gap-3 hover:border-white/25 transition-colors">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="text-[14px] font-semibold text-white truncate">{client.name}</div>
          <div className="text-[11px] font-mono text-white/52 tabular selectable truncate">
            {client.addr} · {client.rtt_ms.toFixed(1)} ms RTT
            {client.output_latency_ms !== null && ` · ${client.output_latency_ms.toFixed(0)} ms card`}
          </div>
        </div>
        <SyncPill status={client.status} />
      </div>

      <div className="flex items-center gap-2.5">
        <button
          type="button"
          aria-label={client.muted ? `Unmute ${client.name}` : `Mute ${client.name}`}
          onClick={() => speaker(client.id, { muted: !client.muted })}
          className={`w-8 h-8 rounded-full flex items-center justify-center shrink-0 transition-colors ${
            client.muted ? "lg-btn-danger" : "lg-btn"
          }`}
        >
          {client.muted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
        </button>
        <input
          type="range"
          min={0}
          max={100}
          value={volPct}
          style={sliderFill(volPct, client.muted ? "rgba(255,255,255,0.28)" : "rgba(130, 156, 255, 0.95)")}
          aria-label={`${client.name} volume`}
          onChange={(e) => setVolume(Number(e.target.value) / 100)}
          onPointerUp={() => speaker(client.id, { volume })}
          onKeyUp={() => speaker(client.id, { volume })}
          className="lg-slider flex-1"
        />
        <span className="font-mono text-[11px] text-white/78 tabular w-9 text-right">{volPct}%</span>
      </div>

      <div className="flex items-center justify-between gap-2 pt-0.5">
        <span className="text-[11px] text-white/52 font-mono">
          {client.channel_mode}
          {client.delay_ms !== 0 && ` · ${client.delay_ms > 0 ? "+" : ""}${client.delay_ms.toFixed(1)} ms`}
          {client.solo && <span className="text-cyan-200 font-semibold"> · Solo</span>}
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => testTone(client.id)}
            className="lg-btn h-7 px-3 rounded-full text-[11px] font-medium"
          >
            Test Tone
          </button>
          <button
            type="button"
            aria-label={`Remove ${client.name}`}
            onClick={() =>
              ask({
                title: `Remove ${client.name}?`,
                message: "This speaker will stop playing and can rejoin anytime using the session code.",
                confirmLabel: "Remove",
                destructive: true,
                onConfirm: () => removeSpeaker(client.id),
              })
            }
            className="lg-btn-danger w-7 h-7 rounded-full flex items-center justify-center"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};

export const HostCommandCenter: React.FC = () => {
  const {
    status,
    clients,
    hostTelemetry,
    copyCode,
    togglePlay,
    stopPlayback,
    seek,
    setLoop,
    setGain,
    restoreSound,
    stop,
    ask,
    setView,
    busy,
  } = useAppStore();
  const host = status?.host;
  const [copied, setCopied] = useState(false);
  const [gain, setGainLocal] = useState(host?.gain_db ?? 0);
  useEffect(() => setGainLocal(host?.gain_db ?? 0), [host?.gain_db]);
  if (!host) return null;

  const transport = host.transport;
  const [leftDb, rightDb] = hostTelemetry?.level_db_per_channel ?? [-120, -120];
  const rmsDb = hostTelemetry?.rms_db ?? -120;
  const peakDb = hostTelemetry?.peak_db ?? -120;
  const routed = host.restore_output !== null && host.system_output === host.input_device;
  const energy = Math.max(0, Math.min(1, (rmsDb + 55) / 50));
  const gainPct = Math.round(((gain + 60) / 66) * 100);
  const progressPct = transport?.duration_ms ? Math.min(100, (transport.position_ms / transport.duration_ms) * 100) : 0;

  const copy = async () => {
    if (await copyCode()) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };

  const terminate = () =>
    ask({
      title: "Stop hosting?",
      message: `All speakers playing session ${spacedCode(host.code)} will stop and the session code will expire.`,
      confirmLabel: "Stop Hosting",
      destructive: true,
      onConfirm: stop,
    });

  return (
    <div className="max-w-[1040px] mx-auto px-6 py-5 flex flex-col gap-5">
      {/* Live Liquid Glass Hero Card with Digit Tiles */}
      <section className="lg-panel rounded-[28px] p-6 overflow-hidden">
        <div
          className="pointer-events-none absolute -top-24 -left-16 w-80 h-80 rounded-full blur-3xl transition-opacity duration-150"
          style={{
            background: "radial-gradient(circle, rgba(108,140,255,0.65) 0%, transparent 70%)",
            opacity: 0.35 + energy * 0.48,
          }}
        />
        <div className="flex flex-wrap items-center justify-between gap-6">
          <div className="flex flex-col gap-3">
            <div className="flex items-center gap-2.5 flex-wrap">
              <span className="lg-tint-emerald inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] font-semibold text-emerald-100">
                <span className="w-1.5 h-1.5 rounded-full bg-emerald-300 animate-pulse shadow-[0_0_8px_rgba(56,229,167,0.9)]" />
                Broadcasting Live
              </span>
              <span className="font-mono text-[11.5px] text-white/58 tabular">
                {formatUptime(host.uptime_secs)}
              </span>
              {host.relay.state === "active" && (
                <span className="lg-card inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10.5px] font-medium text-cyan-100">
                  <Globe className="w-3 h-3" /> Relay Active
                </span>
              )}
              {host.relay.state === "connecting" && (
                <span className="text-[11px] text-white/60">Connecting relay…</span>
              )}
              {host.relay.state === "failed" && (
                <span className="text-[11px] text-rose-200">Relay unavailable: {host.relay.reason}</span>
              )}
            </div>

            <div className="flex items-center gap-3 flex-wrap">
              <div className="flex items-center gap-1.5" aria-label={`Session code ${host.code}`}>
                {host.code.split("").map((digit, idx) => (
                  <span
                    key={idx}
                    className="lg-chrome w-11 h-12 rounded-[14px] flex items-center justify-center font-mono text-[24px] font-semibold text-white tabular selectable"
                  >
                    {digit}
                  </span>
                ))}
              </div>
              <button
                type="button"
                onClick={copy}
                className="lg-btn h-10 px-4 rounded-full flex items-center gap-1.5 text-[12px] font-medium"
              >
                {copied ? <Check className="w-3.5 h-3.5 text-emerald-300" /> : <Copy className="w-3.5 h-3.5" />}
                {copied ? "Copied" : "Copy"}
              </button>
            </div>

            {host.lan_addresses[0] && (
              <span className="text-[11.5px] text-white/50 selectable">
                Direct fallback:{" "}
                <span className="font-mono text-white/75">{host.code}@{host.lan_addresses[0]}</span>
              </span>
            )}
          </div>

          <button
            type="button"
            onClick={terminate}
            disabled={busy === "stop"}
            className="lg-btn-danger h-10 px-5 rounded-full text-[12.5px] font-semibold"
          >
            {busy === "stop" ? "Stopping…" : "Stop Hosting"}
          </button>
        </div>
      </section>

      <SilenceNotice host={host} />

      {!host.discoverable && (
        <div className="lg-tint-amber rounded-[22px] p-4 text-[12.5px] text-amber-50 leading-relaxed">
          <strong className="block mb-0.5">Local discovery unavailable</strong>
          Other computers can still join with the code; if not found, use{" "}
          <span className="font-mono selectable">{host.code}@{host.lan_addresses[0] ?? "this-mac-ip"}</span>.{" "}
          {host.discovery_error}
        </div>
      )}

      {/* Now Playing Glass Console */}
      <section className="lg-panel rounded-[28px] p-6 flex flex-col gap-5">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div className="flex items-center gap-3 min-w-0">
            <div className="flex items-end gap-[3px] h-5 shrink-0" aria-hidden="true">
              <span
                className="w-[3px] h-5 rounded-full bg-indigo-300 transition-transform duration-100 origin-bottom"
                style={{ transform: `scaleY(${Math.max(0.2, energy * 0.9)})` }}
              />
              <span
                className="w-[3px] h-5 rounded-full bg-cyan-200 transition-transform duration-100 origin-bottom"
                style={{ transform: `scaleY(${Math.max(0.25, energy)})` }}
              />
              <span
                className="w-[3px] h-5 rounded-full bg-emerald-200 transition-transform duration-100 origin-bottom"
                style={{ transform: `scaleY(${Math.max(0.2, energy * 0.75)})` }}
              />
            </div>
            <div className="min-w-0">
              <div className="text-[11px] font-medium uppercase tracking-wider text-white/48">
                {transport ? "Now Playing File" : "Sharing Source"}
              </div>
              <div className="text-[16px] font-semibold text-white truncate">
                {transport ? transport.file_name : host.input_device}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {routed && (
              <button
                type="button"
                onClick={restoreSound}
                disabled={busy !== null}
                className="lg-btn h-7 px-3.5 rounded-full text-[11.5px] font-medium"
              >
                Restore {host.restore_output}
              </button>
            )}
            <span className="lg-well px-3 py-1 rounded-full font-mono text-[10.5px] text-white/68 tabular">
              48 kHz · Stereo · PCM
            </span>
          </div>
        </div>

        {transport ? (
          <div className="flex flex-col gap-3">
            {/* Liquid Progress Rail */}
            <div
              role="slider"
              aria-label="Playback position"
              aria-valuemin={0}
              aria-valuemax={transport.duration_ms}
              aria-valuenow={transport.position_ms}
              tabIndex={0}
              className="group relative h-6 flex items-center cursor-pointer focus:outline-none"
              onClick={(e) => {
                const r = e.currentTarget.getBoundingClientRect();
                seek(((e.clientX - r.left) / r.width) * transport.duration_ms);
              }}
              onKeyDown={(e) => {
                if (e.key === "ArrowRight") seek(transport.position_ms + 5000);
                if (e.key === "ArrowLeft") seek(transport.position_ms - 5000);
              }}
            >
              <div className="lg-well w-full h-2 rounded-full overflow-hidden">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-indigo-400 via-blue-300 to-cyan-300 shadow-[0_0_12px_rgba(108,140,255,0.65)]"
                  style={{ width: `${progressPct}%` }}
                />
              </div>
              <div
                className="absolute w-4 h-4 -ml-[8px] rounded-full bg-white shadow-[0_2px_10px_rgba(0,0,0,0.5)] opacity-0 group-hover:opacity-100 group-focus:opacity-100 transition-opacity"
                style={{ left: `${progressPct}%` }}
              />
            </div>

            <div className="flex items-center justify-between gap-4 flex-wrap">
              <div className="font-mono text-[12px] text-white/65 tabular">
                <span className="text-white font-medium">{formatTime(transport.position_ms)}</span>
                <span className="mx-1.5 text-white/30">/</span>
                <span>{formatTime(transport.duration_ms)}</span>
              </div>

              <div className="flex items-center gap-2.5">
                <button
                  type="button"
                  onClick={stopPlayback}
                  aria-label="Stop playback"
                  className="lg-btn w-9 h-9 rounded-full flex items-center justify-center"
                >
                  <Square className="w-3.5 h-3.5 fill-current" />
                </button>
                <button
                  type="button"
                  onClick={togglePlay}
                  aria-label={transport.playing ? "Pause" : "Play"}
                  className="lg-btn-accent w-12 h-12 rounded-full flex items-center justify-center"
                >
                  {transport.playing ? (
                    <Pause className="w-5 h-5 fill-current" />
                  ) : (
                    <Play className="w-5 h-5 fill-current ml-0.5" />
                  )}
                </button>
                <button
                  type="button"
                  aria-pressed={transport.looping}
                  onClick={() => setLoop(!transport.looping)}
                  aria-label="Toggle loop"
                  className={`w-9 h-9 rounded-full flex items-center justify-center transition-all ${
                    transport.looping ? "lg-active-pill text-cyan-200" : "lg-btn text-white/65"
                  }`}
                >
                  <Repeat className="w-4 h-4" />
                </button>
              </div>

              <span className="text-[11px] text-white/42">Space to {transport.playing ? "pause" : "play"}</span>
            </div>
          </div>
        ) : (
          <p className="text-[13px] text-white/62 leading-relaxed">
            {host.original_stays_audible
              ? "Everything this PC plays is broadcast. Local speakers remain live (~0.5 s ahead); lower them or install VB-CABLE for exact sync."
              : host.builtin_capture
                ? "Everything this Mac plays is broadcast in real time. Local audio is muted so you hear the synchronized copy."
                : `Monitoring through ${host.output_device}, synchronized with all connected speakers.`}
          </p>
        )}

        {/* Stereo Meters Well */}
        <div className="lg-well rounded-[20px] p-4 flex flex-col gap-2.5">
          <div className="flex items-center justify-between text-[11px]">
            <span className="font-medium text-white/62">Output Level</span>
            <span className="font-mono text-white/62 tabular">
              RMS {rmsDb <= -59.5 ? "−∞" : rmsDb.toFixed(1)} dBFS · Peak{" "}
              <span className={peakDb > -1 ? "text-rose-300 font-semibold" : "text-white/90"}>
                {peakDb <= -59.5 ? "−∞" : peakDb.toFixed(1)} dBFS
              </span>
            </span>
          </div>
          <Meter label="L" db={leftDb} />
          <Meter label="R" db={rightDb} />
        </div>

        {/* Master Gain */}
        <div className="flex items-center gap-3">
          <span className="text-[12px] font-medium text-white/68 w-24 shrink-0">Master Gain</span>
          <input
            type="range"
            min={-60}
            max={6}
            step={0.5}
            value={gain}
            style={sliderFill(gainPct)}
            aria-label="Master gain"
            onChange={(e) => setGainLocal(Number(e.target.value))}
            onPointerUp={() => setGain(gain)}
            onKeyUp={() => setGain(gain)}
            onDoubleClick={() => {
              setGainLocal(0);
              setGain(0);
            }}
            className="lg-slider flex-1"
          />
          <span className="font-mono text-[11.5px] font-medium text-white/90 tabular w-16 text-right shrink-0">
            {dbLabel(gain)}
          </span>
        </div>
      </section>

      {/* Connected Speakers */}
      <section className="flex flex-col gap-3">
        <div className="flex items-center justify-between px-1">
          <h2 className="text-[14px] font-semibold text-white">
            Connected Speakers{" "}
            <span className="text-white/48 font-normal tabular">({clients.length})</span>
          </h2>
          <button
            type="button"
            onClick={() => setView("matrix")}
            className="lg-btn h-7 px-3 rounded-full inline-flex items-center gap-1.5 text-[11.5px] font-medium"
          >
            <SlidersHorizontal className="w-3 h-3" />
            Open Matrix
          </button>
        </div>

        {clients.length === 0 ? (
          <div className="lg-card rounded-[24px] border-dashed px-6 py-10 flex flex-col items-center gap-2 text-center">
            <span className="text-[13.5px] font-medium text-white/85">Waiting for speakers to join</span>
            <span className="text-[12.5px] text-white/52 max-w-md">
              Open SyncSpeaker on another Mac, PC, or Linux machine, enter{" "}
              <span className="font-mono text-white font-semibold">{spacedCode(host.code)}</span>, and click Join.
            </span>
          </div>
        ) : (
          <div className="grid grid-cols-1 xl:grid-cols-2 gap-3.5">
            {clients.map((c) => (
              <SpeakerCard key={c.id} client={c} />
            ))}
          </div>
        )}
      </section>
    </div>
  );
};
