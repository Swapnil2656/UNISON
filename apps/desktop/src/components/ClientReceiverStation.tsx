import React, { useEffect, useState } from "react";
import { Copy, Volume2, VolumeX } from "lucide-react";
import { spacedCode, useAppStore } from "../store/useAppStore";

const Hud: React.FC<{ label: string; value: string; note: string; good?: boolean }> = ({ label, value, note, good }) => (
  <div className="bg-white border-2 border-ink p-4 flex flex-col gap-1 neo-shadow-sm">
    <span className="font-mono text-[11px] font-bold uppercase text-moss">{label}</span>
    <span className={`font-display text-2xl selectable ${good === false ? "text-alert" : ""}`}>{value}</span>
    <span className="font-body text-xs text-moss">{note}</span>
  </div>
);

export const ClientReceiverStation: React.FC = () => {
  const { status, clientTelemetry, outputDevices, setOutput, setLocalVolume, setLocalMute, setTrim, copyCode, stop, ask, busy } =
    useAppStore();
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
    host.volume !== 1 || host.muted || host.channel_mode !== "Stereo" || host.delay_ms !== 0 || host.phase_inverted || host.balance !== 0;

  const leave = () =>
    ask({
      title: "Leave the session?",
      message: "This computer stops playing. You can join again with the same code while the host is running.",
      confirmLabel: "Leave",
      destructive: true,
      onConfirm: stop,
    });

  return (
    <div className="flex flex-col">
      <div className="bg-acid text-acid-ink px-6 py-5 border-b-2 border-ink flex flex-wrap items-end justify-between gap-4">
        <div className="flex flex-col gap-2">
          <span className="inline-flex items-center gap-2 font-mono text-xs font-bold">
            <span className={`w-2 h-2 bg-ink ${client.ready ? "" : "animate-neo-pulse"}`} />
            {!client.connected ? "DISCONNECTED" : client.ready ? "IN SYNC" : "MATCHING CLOCKS"}
          </span>
          <h1 className="font-display text-4xl uppercase tracking-tighter leading-none m-0">{client.host_name}</h1>
          <span className="font-mono text-xs">
            SESSION {spacedCode(client.code)} · {client.route}
          </span>
        </div>
        <div className="flex gap-2">
          <button
            type="button"
            onClick={async () => {
              if (await copyCode()) {
                setCopied(true);
                setTimeout(() => setCopied(false), 1500);
              }
            }}
            className="flex items-center gap-1.5 px-3 py-2 bg-paper border-2 border-ink font-mono text-xs font-bold neo-shadow-sm neo-press"
          >
            <Copy className="w-3.5 h-3.5" /> {copied ? "COPIED" : "COPY CODE"}
          </button>
          <button
            type="button"
            onClick={leave}
            disabled={busy === "stop"}
            className="px-3 py-2 bg-ink text-acid border-2 border-ink font-mono text-xs font-bold uppercase neo-shadow-sm neo-press"
          >
            {busy === "stop" ? "Leaving…" : "[ Leave ⎋ ]"}
          </button>
        </div>
      </div>

      <div className="p-6 flex flex-col gap-6">
        {!client.connected && (
          <div className="bg-alert text-white border-2 border-ink p-4 font-body text-sm neo-shadow-sm">
            <strong className="font-mono text-xs uppercase block">The session ended</strong>
            {client.ended_reason ?? "The host stopped or the connection was lost."} Leave, then join again once the host is back.
          </div>
        )}

        <div className="grid grid-cols-2 xl:grid-cols-4 gap-4">
          <Hud
            label="Clock difference"
            value={`${client.offset_ms >= 0 ? "+" : ""}${client.offset_ms.toFixed(2)} ms`}
            note="Host clock minus this one; corrected for"
          />
          <Hud label="Round trip" value={`${client.rtt_ms.toFixed(1)} ms`} note="To the host and back" />
          <Hud label="Clock drift" value={`${client.drift_ms_per_sec.toFixed(3)} ms/s`} note="Absorbed by tiny speed changes" />
          <Hud
            label="Buffered"
            value={`${client.buffer_ms.toFixed(0)} ms`}
            note={`${(t?.jitter_fill_pct ?? 0).toFixed(0)}% of the 500 ms budget`}
            good={client.ready ? client.buffer_ms > 100 : undefined}
          />
        </div>

        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6">
          <section className="bg-white border-2 border-ink p-4 flex flex-col gap-4 neo-shadow">
            <span className="font-display text-sm uppercase border-b-2 border-ink pb-1">This speaker</span>
            <div className="flex flex-col gap-1">
              <label htmlFor="client-output" className="font-mono text-[11px] font-bold uppercase">
                Play through
              </label>
              <select
                id="client-output"
                value={client.output_device}
                disabled={busy === "output"}
                onChange={(e) => setOutput(e.target.value)}
                className="border-2 border-ink px-2 py-2 font-mono text-xs font-bold"
              >
                {!outputDevices.some((d) => d.name === client.output_device) && <option>{client.output_device}</option>}
                {outputDevices.map((d) => (
                  <option key={d.id} value={d.name}>
                    {d.name}
                  </option>
                ))}
              </select>
              {client.output_latency_ms !== null && (
                <span className="font-mono text-[11px] text-moss">
                  Sound card delay: {client.output_latency_ms.toFixed(1)} ms (the host's auto-align uses this)
                </span>
              )}
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                aria-label={client.local_muted ? "Unmute this speaker" : "Mute this speaker"}
                onClick={() => setLocalMute(!client.local_muted)}
                className={`w-9 h-9 border-2 border-ink flex items-center justify-center ${client.local_muted ? "bg-ink text-paper" : "bg-white"}`}
              >
                {client.local_muted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={Math.round(volume * 100)}
                aria-label="This speaker's volume"
                onChange={(e) => setVolume(Number(e.target.value) / 100)}
                onPointerUp={() => setLocalVolume(volume)}
                onKeyUp={() => setLocalVolume(volume)}
                className="flex-1"
              />
              <span className="font-mono text-xs w-10 text-right">{Math.round(volume * 100)}%</span>
            </div>

            <div className="flex flex-col gap-1">
              <div className="flex justify-between font-mono text-[11px] font-bold uppercase">
                <label htmlFor="trim">Fine-tune timing</label>
                <span>{trim === 0 ? "no adjustment" : `${Math.abs(trim)} ms ${trim > 0 ? "later" : "earlier"}`}</span>
              </div>
              <input
                id="trim"
                type="range"
                min={-250}
                max={250}
                step={5}
                value={trim}
                onChange={(e) => setTrimLocal(Number(e.target.value))}
                onPointerUp={() => setTrim(trim)}
                onKeyUp={() => setTrim(trim)}
                onDoubleClick={() => {
                  setTrimLocal(0);
                  setTrim(0);
                }}
              />
              <span className="font-body text-xs text-moss">
                If this computer sounds like an echo of the others, slide until they blend into one. Speakers that add their
                own delay (Bluetooth, TVs) usually need “earlier”. Double-click to reset.
              </span>
            </div>
          </section>

          <section className="bg-white border-2 border-ink p-4 flex flex-col gap-3 neo-shadow">
            <span className="font-display text-sm uppercase border-b-2 border-ink pb-1">Set by the host</span>
            {hostChanged ? (
              <dl className="grid grid-cols-2 gap-x-4 gap-y-2 font-mono text-xs">
                <dt className="text-moss">VOLUME</dt>
                <dd className="font-bold">{host.muted ? "MUTED" : `${Math.round(host.volume * 100)}%`}</dd>
                <dt className="text-moss">CHANNELS</dt>
                <dd className="font-bold">{host.channel_mode.toUpperCase()}</dd>
                <dt className="text-moss">DELAY</dt>
                <dd className="font-bold">{host.delay_ms === 0 ? "NONE" : `${host.delay_ms > 0 ? "+" : ""}${host.delay_ms.toFixed(1)} MS`}</dd>
                <dt className="text-moss">BALANCE</dt>
                <dd className="font-bold">
                  {host.balance === 0 ? "CENTRE" : `${Math.round(Math.abs(host.balance) * 100)}% ${host.balance > 0 ? "RIGHT" : "LEFT"}`}
                </dd>
                <dt className="text-moss">PHASE</dt>
                <dd className="font-bold">{host.phase_inverted ? "INVERTED" : "NORMAL"}</dd>
              </dl>
            ) : (
              <span className="font-body text-sm text-moss">Playing the stream as it is. The host can change this speaker's volume, channels and delay.</span>
            )}
            <div className="mt-auto grid grid-cols-2 gap-2 font-mono text-[11px]">
              <span className="text-moss">PACKETS RECEIVED</span>
              <span className="font-bold text-right">{client.packets_received.toLocaleString()}</span>
              <span className="text-moss">LATE, SKIPPED</span>
              <span className="font-bold text-right">{client.late_drops.toLocaleString()}</span>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
};
