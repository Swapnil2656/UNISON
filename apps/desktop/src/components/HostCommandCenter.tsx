import React, { useEffect, useState } from "react";
import { Copy, Pause, Play, Repeat, Square, Volume2, VolumeX, X } from "lucide-react";
import type { ClientSpeakerInfo, HostStatus } from "../lib/api";
import { dbLabel, formatTime, formatUptime, isLoopback, spacedCode, useAppStore } from "../store/useAppStore";

/** -60 dB … +3 dB onto `segments` lit segments */
const segmentsFor = (db: number, segments: number) =>
  db <= -60 ? 0 : Math.min(segments, Math.max(0, Math.round(((db + 60) / 63) * segments)));

const Meter: React.FC<{ label: string; db: number }> = ({ label, db }) => {
  const lit = segmentsFor(db, 24);
  return (
    <div className="flex items-center gap-2">
      <span className="font-mono text-[11px] font-bold w-3">{label}</span>
      <div className="grid grid-cols-24 gap-0.5 h-5 flex-1" aria-label={`${label} level ${db.toFixed(1)} dB`}>
        {Array.from({ length: 24 }).map((_, i) => {
          const on = i < lit;
          const color = !on ? "bg-mist border-[#c7c8ae]" : i >= 23 ? "bg-alert border-ink" : i >= 18 ? "bg-[#c9c6c5] border-ink" : "bg-acid border-ink";
          return <div key={i} className={`border transition-colors duration-75 ${color}`} />;
        })}
      </div>
    </div>
  );
};

const Pill: React.FC<{ status: ClientSpeakerInfo["status"] }> = ({ status }) => {
  const style = status === "locked" ? "bg-acid" : status === "muted" ? "bg-mist" : "bg-white animate-neo-pulse";
  const text = status === "locked" ? "IN SYNC" : status === "muted" ? "MUTED" : "SYNCING";
  return <span className={`font-mono text-[10px] font-bold border border-ink px-1.5 py-0.5 ${style}`}>{text}</span>;
};

/** What to tell the host when nothing is coming in */
const SilenceNotice: React.FC<{ host: HostStatus }> = ({ host }) => {
  const { routeSound, busy, appInfo } = useAppStore();
  if (host.source_kind === "file" || host.silent_ms < 3000) return null;
  const routed = host.system_output === host.input_device;
  return (
    <div className="bg-[#fff6c2] border-2 border-ink p-4 neo-shadow-sm font-body text-sm leading-snug flex flex-col gap-2">
      <strong className="font-mono text-xs uppercase">No sound is reaching SyncSpeaker</strong>
      {host.builtin_capture ? (
        <span>
          Play something on this computer. If something is already playing, allow{" "}
          {appInfo?.platform === "macos" ? "SyncSpeaker" : "the app"} to record system audio in System Settings › Privacy
          &amp; Security › Screen &amp; System Audio Recording, then stop and start hosting.
        </span>
      ) : routed ? (
        <span>This computer's sound is being shared. Play something.</span>
      ) : host.can_route_system_sound ? (
        <span className="flex flex-wrap items-center gap-3">
          This computer's sound goes to {host.system_output ?? "another device"}, not to {host.input_device}.
          <button
            type="button"
            onClick={routeSound}
            disabled={busy !== null}
            className="px-3 py-1 bg-acid border-2 border-ink font-mono text-xs font-bold uppercase neo-shadow-sm neo-press"
          >
            Share this computer's sound
          </button>
        </span>
      ) : isLoopback(host.input_device) ? (
        <span>Set this computer's sound output to the device feeding {host.input_device}, then play something.</span>
      ) : (
        <span>Nothing is coming from {host.input_device}. Play something on this computer.</span>
      )}
    </div>
  );
};

const SpeakerCard: React.FC<{ client: ClientSpeakerInfo }> = ({ client }) => {
  const { speaker, removeSpeaker, testTone, ask } = useAppStore();
  const [volume, setVolume] = useState(client.volume);
  useEffect(() => setVolume(client.volume), [client.volume]);

  return (
    <div className="bg-white border-2 border-ink p-3 flex flex-col gap-2 neo-shadow-sm">
      <div className="flex items-start justify-between gap-2">
        <div className="flex flex-col min-w-0">
          <span className="font-display text-sm uppercase truncate">{client.name}</span>
          <span className="font-mono text-[11px] text-stone selectable">
            {client.addr} · {client.rtt_ms.toFixed(1)} ms round trip
            {client.output_latency_ms !== null && ` · ${client.output_latency_ms.toFixed(0)} ms sound card`}
          </span>
        </div>
        <Pill status={client.status} />
      </div>
      <div className="flex items-center gap-2">
        <button
          type="button"
          aria-label={client.muted ? `Unmute ${client.name}` : `Mute ${client.name}`}
          onClick={() => speaker(client.id, { muted: !client.muted })}
          className={`w-8 h-8 border-2 border-ink flex items-center justify-center ${client.muted ? "bg-ink text-paper" : "bg-white"}`}
        >
          {client.muted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
        </button>
        <input
          type="range"
          min={0}
          max={100}
          value={Math.round(volume * 100)}
          aria-label={`${client.name} volume`}
          onChange={(e) => setVolume(Number(e.target.value) / 100)}
          onPointerUp={() => speaker(client.id, { volume })}
          onKeyUp={() => speaker(client.id, { volume })}
          className="flex-1"
        />
        <span className="font-mono text-xs w-10 text-right">{Math.round(volume * 100)}%</span>
      </div>
      <div className="flex items-center justify-between gap-2 font-mono text-[11px]">
        <span className="text-moss">
          {client.channel_mode.toUpperCase()}
          {client.delay_ms !== 0 && ` · ${client.delay_ms > 0 ? "+" : ""}${client.delay_ms.toFixed(1)} MS`}
          {client.solo && " · SOLO"}
        </span>
        <div className="flex gap-1.5">
          <button
            type="button"
            onClick={() => testTone(client.id)}
            className="px-2 py-0.5 border border-ink bg-paper font-bold hover:bg-acid"
          >
            TEST TONE
          </button>
          <button
            type="button"
            aria-label={`Remove ${client.name}`}
            onClick={() =>
              ask({
                title: `Remove ${client.name}?`,
                message: "It stops playing and is told the host removed it. It can join again with the code.",
                confirmLabel: "Remove speaker",
                destructive: true,
                onConfirm: () => removeSpeaker(client.id),
              })
            }
            className="px-1.5 py-0.5 border border-ink bg-paper hover:bg-alert hover:text-white"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};

export const HostCommandCenter: React.FC = () => {
  const { status, clients, hostTelemetry, copyCode, togglePlay, stopPlayback, seek, setLoop, setGain, restoreSound, stop, ask, setView, busy } =
    useAppStore();
  const host = status?.host;
  const [copied, setCopied] = useState(false);
  const [gain, setGainLocal] = useState(host?.gain_db ?? 0);
  useEffect(() => setGainLocal(host?.gain_db ?? 0), [host?.gain_db]);
  if (!host) return null;

  const transport = host.transport;
  const [leftDb, rightDb] = hostTelemetry?.level_db_per_channel ?? [-120, -120];
  const routed = host.restore_output !== null && host.system_output === host.input_device;

  const copy = async () => {
    if (await copyCode()) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    }
  };

  const terminate = () =>
    ask({
      title: "Stop hosting?",
      message: `Every speaker playing session ${spacedCode(host.code)} stops, and the code no longer works.`,
      confirmLabel: "Stop hosting",
      destructive: true,
      onConfirm: stop,
    });

  return (
    <div className="flex flex-col">
      {/* LIVE BANNER WITH THE CODE */}
      <div className="bg-ink text-paper px-6 py-5 flex flex-wrap items-end justify-between gap-4 border-b-2 border-ink">
        <div className="flex flex-col gap-2">
          <span className="inline-flex items-center gap-2 font-mono text-xs text-acid font-bold">
            <span className="w-2 h-2 bg-acid animate-neo-pulse" /> BROADCASTING LIVE
          </span>
          <span className="font-mono text-[11px] text-paper/70">SESSION CODE — type it on every other computer</span>
          <div className="flex items-center gap-3">
            <span className="font-display text-5xl tracking-[0.12em] text-acid selectable">{spacedCode(host.code)}</span>
            <button
              type="button"
              onClick={copy}
              className="flex items-center gap-1.5 px-2 py-1 border border-paper/40 font-mono text-xs hover:bg-paper hover:text-ink"
            >
              <Copy className="w-3.5 h-3.5" />
              {copied ? "COPIED" : "COPY"}
            </button>
          </div>
          {host.lan_addresses[0] && (
            <span className="font-mono text-[11px] text-paper/60 selectable">
              If the code alone isn't found: {host.code}@{host.lan_addresses[0]}
            </span>
          )}
        </div>
        <div className="flex flex-col items-end gap-1 font-mono text-xs">
          <span className="text-paper/60">UPTIME</span>
          <span className="text-2xl font-bold">{formatUptime(host.uptime_secs)}</span>
          {host.relay.state !== "off" && (
            <span className={host.relay.state === "active" ? "text-acid" : "text-paper/70"}>
              {host.relay.state === "active" && "ALSO REACHABLE OVER THE INTERNET"}
              {host.relay.state === "connecting" && "CONNECTING TO RELAY…"}
              {host.relay.state === "failed" && `RELAY UNAVAILABLE: ${host.relay.reason}`}
            </span>
          )}
        </div>
      </div>

      <div className="p-6 flex flex-col gap-6">
        <SilenceNotice host={host} />
        {!host.discoverable && (
          <div className="bg-[#fff6c2] border-2 border-ink p-4 font-body text-sm neo-shadow-sm">
            <strong className="font-mono text-xs uppercase block">The code can't be announced on this network</strong>
            Other computers can still type the code; if that fails, {host.code}@{host.lan_addresses[0] ?? "this computer's address"}.{" "}
            {host.discovery_error}
          </div>
        )}

        {/* NOW PLAYING */}
        <section className="bg-white border-2 border-ink neo-shadow">
          <div className="bg-mist border-b-2 border-ink px-4 py-2 flex items-center justify-between gap-3">
            <span className="font-mono text-xs font-bold uppercase truncate">
              {transport ? `PLAYING FILE: ${transport.file_name}` : `SHARING: ${host.input_device}`}
            </span>
            <span className="font-mono text-[11px] shrink-0">48 KHZ · STEREO · PCM</span>
          </div>
          <div className="p-4 flex flex-col gap-4">
            {transport ? (
              <>
                <div className="flex items-end justify-between flex-wrap gap-2">
                  <span className="font-display text-3xl">
                    {formatTime(transport.position_ms)} <span className="text-stone">/</span>{" "}
                    <span className="text-moss">{formatTime(transport.duration_ms)}</span>
                  </span>
                  <span className="font-mono text-[11px] text-moss">CLICK THE BAR TO JUMP</span>
                </div>
                <div
                  role="slider"
                  aria-label="Position"
                  aria-valuemin={0}
                  aria-valuemax={transport.duration_ms}
                  aria-valuenow={transport.position_ms}
                  tabIndex={0}
                  className="relative h-5 border-2 border-ink bg-fog cursor-pointer"
                  onClick={(e) => {
                    const r = e.currentTarget.getBoundingClientRect();
                    seek(((e.clientX - r.left) / r.width) * transport.duration_ms);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowRight") seek(transport.position_ms + 5000);
                    if (e.key === "ArrowLeft") seek(transport.position_ms - 5000);
                  }}
                >
                  <div
                    className="bg-olive h-full"
                    style={{ width: `${transport.duration_ms ? Math.min(100, (transport.position_ms / transport.duration_ms) * 100) : 0}%` }}
                  />
                </div>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={togglePlay}
                    className={`px-4 py-2 border-2 border-ink font-mono text-xs font-bold uppercase flex items-center gap-1.5 neo-shadow-sm neo-press ${
                      transport.playing ? "bg-acid" : "bg-white"
                    }`}
                  >
                    {transport.playing ? <Pause className="w-4 h-4" /> : <Play className="w-4 h-4" />}
                    {transport.playing ? "Pause" : "Play"}
                  </button>
                  <button
                    type="button"
                    onClick={stopPlayback}
                    className="px-4 py-2 border-2 border-ink bg-white font-mono text-xs font-bold uppercase flex items-center gap-1.5 neo-shadow-sm neo-press"
                  >
                    <Square className="w-4 h-4" /> Stop
                  </button>
                  <button
                    type="button"
                    aria-pressed={transport.looping}
                    onClick={() => setLoop(!transport.looping)}
                    className={`px-4 py-2 border-2 border-ink font-mono text-xs font-bold uppercase flex items-center gap-1.5 neo-shadow-sm neo-press ${
                      transport.looping ? "bg-acid" : "bg-white"
                    }`}
                  >
                    <Repeat className="w-4 h-4" /> Loop {transport.looping ? "on" : "off"}
                  </button>
                </div>
              </>
            ) : (
              <div className="flex flex-wrap items-center justify-between gap-3 font-body text-sm">
                <span>
                  {host.original_stays_audible
                    ? "Everything this PC plays is shared. Its own speakers keep playing it live, about half a second ahead of the others. Turn them down if they are in the same room, or install VB-CABLE for exact sync."
                    : host.builtin_capture
                      ? "Everything this computer plays is shared. Its own sound is muted while hosting; you hear the in-sync copy."
                      : `Sharing ${host.input_device}. You hear it here through ${host.output_device}, in step with the others.`}
                </span>
                {routed && (
                  <button
                    type="button"
                    onClick={restoreSound}
                    disabled={busy !== null}
                    className="px-3 py-1 border-2 border-ink bg-white font-mono text-xs font-bold uppercase neo-shadow-sm neo-press"
                  >
                    Switch back to {host.restore_output}
                  </button>
                )}
              </div>
            )}

            <div className="flex flex-col gap-1.5">
              <div className="flex justify-between font-mono text-[11px]">
                <span className="font-bold">LEVEL BEING SENT</span>
                <span>
                  RMS {(hostTelemetry?.rms_db ?? -120) <= -59.5 ? "-∞" : hostTelemetry!.rms_db.toFixed(1)} dBFS · PEAK{" "}
                  <strong className={(hostTelemetry?.peak_db ?? -120) > -1 ? "text-alert" : ""}>
                    {(hostTelemetry?.peak_db ?? -120) <= -59.5 ? "-∞" : hostTelemetry!.peak_db.toFixed(1)} dBFS
                  </strong>
                </span>
              </div>
              <Meter label="L" db={leftDb} />
              <Meter label="R" db={rightDb} />
            </div>

            <div className="flex items-center gap-3">
              <span className="font-mono text-xs font-bold w-28">MASTER GAIN</span>
              <input
                type="range"
                min={-60}
                max={6}
                step={0.5}
                value={gain}
                aria-label="Master gain"
                onChange={(e) => setGainLocal(Number(e.target.value))}
                onPointerUp={() => setGain(gain)}
                onKeyUp={() => setGain(gain)}
                onDoubleClick={() => {
                  setGainLocal(0);
                  setGain(0);
                }}
                className="flex-1"
              />
              <span className="font-mono text-xs font-bold w-16 text-right">{dbLabel(gain)}</span>
            </div>
          </div>
        </section>

        {/* SPEAKERS */}
        <section className="flex flex-col gap-3">
          <div className="flex items-center justify-between border-b-2 border-ink pb-1">
            <span className="font-display text-sm uppercase">Speakers ({clients.length})</span>
            <button type="button" onClick={() => setView("matrix")} className="font-mono text-xs font-bold underline">
              OPEN SPEAKER MATRIX →
            </button>
          </div>
          {clients.length === 0 ? (
            <div className="border-2 border-dashed border-ink p-6 font-body text-sm text-moss text-center">
              Waiting for other computers. On each, open SyncSpeaker, type {spacedCode(host.code)} and press Join.
            </div>
          ) : (
            <div className="grid grid-cols-1 2xl:grid-cols-2 gap-3">
              {clients.map((c) => (
                <SpeakerCard key={c.id} client={c} />
              ))}
            </div>
          )}
        </section>

        <div className="flex justify-end">
          <button
            type="button"
            onClick={terminate}
            disabled={busy === "stop"}
            className="px-5 py-2.5 bg-alert text-white border-2 border-ink font-mono text-xs font-bold uppercase neo-shadow neo-press"
          >
            {busy === "stop" ? "Stopping…" : "[ Stop hosting ✕ ]"}
          </button>
        </div>
      </div>
    </div>
  );
};
