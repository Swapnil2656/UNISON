import React, { useEffect, useState } from "react";
import { RotateCcw, Save, Volume2, Zap } from "lucide-react";
import type { ChannelMode, ClientSpeakerInfo } from "../lib/api";
import { spacedCode, useAppStore } from "../store/useAppStore";

const MODES: ChannelMode[] = ["Stereo", "Left", "Right", "Mono"];
const MAX_DELAY_MS = 250;

const Toggle: React.FC<{ on: boolean; onClick: () => void; label: string; title: string; danger?: boolean }> = ({
  on,
  onClick,
  label,
  title,
  danger,
}) => (
  <button
    type="button"
    aria-pressed={on}
    title={title}
    onClick={onClick}
    className={`px-2 py-1 border-2 border-ink font-mono text-[11px] font-bold uppercase neo-press ${
      on ? (danger ? "bg-alert text-white" : "bg-acid") : "bg-white hover:bg-haze"
    }`}
  >
    {label}
  </button>
);

const Row: React.FC<{ client: ClientSpeakerInfo }> = ({ client }) => {
  const { speaker, testTone } = useAppStore();
  const [delay, setDelay] = useState(client.delay_ms);
  const [balance, setBalance] = useState(client.balance);
  useEffect(() => setDelay(client.delay_ms), [client.delay_ms]);
  useEffect(() => setBalance(client.balance), [client.balance]);

  const commitDelay = (value: number) => {
    const clamped = Math.round(Math.max(-MAX_DELAY_MS, Math.min(MAX_DELAY_MS, value)) * 10) / 10;
    setDelay(clamped);
    speaker(client.id, { delay_ms: clamped });
  };
  const commitBalance = (value: number) => {
    // Snap to the centre near it
    const snapped = Math.abs(value) < 0.05 ? 0 : Math.round(value * 100) / 100;
    setBalance(snapped);
    speaker(client.id, { balance: snapped });
  };

  return (
    <div className="bg-white border-2 border-ink neo-shadow-sm grid grid-cols-12 gap-3 p-3 items-center">
      <div className="col-span-12 2xl:col-span-3 flex flex-col min-w-0">
        <span className="font-display text-sm uppercase truncate">{client.name}</span>
        <span className="font-mono text-[11px] text-stone">
          {client.status === "syncing" ? "SYNCING" : client.status === "muted" ? "MUTED" : "IN SYNC"} ·{" "}
          {client.output_latency_ms === null ? "sound card delay unknown" : `sound card ${client.output_latency_ms.toFixed(1)} ms`}
        </span>
      </div>

      <div className="col-span-12 md:col-span-6 2xl:col-span-3 flex border-2 border-ink" role="radiogroup" aria-label={`${client.name} channels`}>
        {MODES.map((mode, i) => (
          <button
            key={mode}
            type="button"
            role="radio"
            aria-checked={client.channel_mode === mode}
            onClick={() => speaker(client.id, { channel_mode: mode })}
            className={`flex-1 py-1 font-mono text-[11px] font-bold uppercase ${i > 0 ? "border-l-2 border-ink" : ""} ${
              client.channel_mode === mode ? "bg-ink text-acid" : "bg-white hover:bg-haze"
            }`}
          >
            {mode}
          </button>
        ))}
      </div>

      <div className="col-span-12 md:col-span-6 2xl:col-span-2 flex items-center gap-1" aria-label={`${client.name} delay`}>
        <button type="button" onClick={() => commitDelay(delay - 1)} className="px-1.5 py-1 border-2 border-ink bg-white font-mono text-[11px] font-bold">
          −1
        </button>
        <button type="button" onClick={() => commitDelay(delay - 0.1)} className="px-1.5 py-1 border-2 border-ink bg-white font-mono text-[11px] font-bold">
          −.1
        </button>
        <input
          type="number"
          step={0.1}
          min={-MAX_DELAY_MS}
          max={MAX_DELAY_MS}
          value={delay}
          aria-label={`${client.name} delay in milliseconds`}
          onChange={(e) => setDelay(Number(e.target.value))}
          onBlur={() => commitDelay(delay)}
          onKeyDown={(e) => e.key === "Enter" && commitDelay(delay)}
          className="w-16 border-2 border-ink px-1 py-1 font-mono text-xs font-bold text-right"
        />
        <button type="button" onClick={() => commitDelay(delay + 0.1)} className="px-1.5 py-1 border-2 border-ink bg-white font-mono text-[11px] font-bold">
          +.1
        </button>
        <button type="button" onClick={() => commitDelay(delay + 1)} className="px-1.5 py-1 border-2 border-ink bg-white font-mono text-[11px] font-bold">
          +1
        </button>
        <span className="font-mono text-[11px]">ms</span>
      </div>

      <div className="col-span-12 md:col-span-6 2xl:col-span-2 flex items-center gap-2">
        <span className="font-mono text-[11px] font-bold">L</span>
        <input
          type="range"
          min={-100}
          max={100}
          value={Math.round(balance * 100)}
          aria-label={`${client.name} balance`}
          onChange={(e) => setBalance(Number(e.target.value) / 100)}
          onPointerUp={() => commitBalance(balance)}
          onKeyUp={() => commitBalance(balance)}
          onDoubleClick={() => commitBalance(0)}
          className="flex-1"
        />
        <span className="font-mono text-[11px] font-bold">R</span>
      </div>

      <div className="col-span-12 md:col-span-6 2xl:col-span-2 flex items-center gap-1.5 justify-end flex-wrap">
        <Toggle
          on={client.phase_inverted}
          onClick={() => speaker(client.id, { phase_inverted: !client.phase_inverted })}
          label="Ø 180°"
          title="Flip the waveform, for speakers whose bass cancels another's"
        />
        <Toggle on={client.solo} onClick={() => speaker(client.id, { solo: !client.solo })} label="Solo" title="Mute every other speaker" />
        <Toggle on={client.muted} onClick={() => speaker(client.id, { muted: !client.muted })} label="Mute" title="Mute this speaker" danger />
        <button
          type="button"
          onClick={() => testTone(client.id)}
          title="Play a 440 Hz beep on this speaker for 1.5 seconds"
          className="px-2 py-1 border-2 border-ink bg-white hover:bg-acid neo-press"
          aria-label={`Test tone on ${client.name}`}
        >
          <Volume2 className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};

export const PrecisionAudioMatrix: React.FC = () => {
  const { status, clients, autoAlign, resetMatrix, savePreset, loadPreset, hasPreset, activePreset, ask, busy } = useAppStore();
  const [slot, setSlot] = useState(activePreset ?? 1);
  const host = status?.host;

  return (
    <div className="flex flex-col">
      <div className="bg-ink text-paper px-6 py-5 border-b-2 border-ink flex flex-wrap items-end justify-between gap-4">
        <div className="flex flex-col gap-1">
          <span className="font-mono text-xs text-acid font-bold">SPEAKER MATRIX</span>
          <h1 className="font-display text-3xl uppercase tracking-tighter leading-none m-0">Each speaker, its own way</h1>
          <span className="font-mono text-[11px] text-paper/70">
            Channels, distance delay, phase and balance per speaker. Remembered by speaker name.
          </span>
        </div>
        {host && (
          <span className="font-mono text-xs text-paper/70">
            SESSION {spacedCode(host.code)} · THIS COMPUTER'S DELAY {host.monitor_delay_ms.toFixed(1)} MS
          </span>
        )}
      </div>

      <div className="p-6 flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3 bg-mist border-2 border-ink p-3 neo-shadow-sm">
          <div className="flex items-center gap-1.5">
            <span className="font-mono text-[11px] font-bold mr-1">PRESETS</span>
            {[1, 2, 3, 4].map((n) => (
              <button
                key={n}
                type="button"
                onClick={() => {
                  setSlot(n);
                  if (hasPreset(n)) loadPreset(n);
                }}
                title={hasPreset(n) ? `Load preset ${n}` : `Preset ${n} is empty`}
                className={`w-8 h-8 border-2 border-ink font-mono text-xs font-bold ${
                  activePreset === n ? "bg-acid" : slot === n ? "bg-white" : "bg-haze"
                } ${hasPreset(n) ? "" : "text-stone"}`}
              >
                {n}
              </button>
            ))}
            <button
              type="button"
              onClick={() => savePreset(slot)}
              disabled={clients.length === 0}
              className="ml-1 px-2 h-8 border-2 border-ink bg-white font-mono text-[11px] font-bold uppercase flex items-center gap-1 neo-press"
            >
              <Save className="w-3.5 h-3.5" /> Save to {slot}
            </button>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={autoAlign}
              disabled={!host || busy === "align"}
              title="Delay every speaker to match the slowest sound card, so all are heard together"
              className="px-3 h-8 border-2 border-ink bg-acid font-mono text-[11px] font-bold uppercase flex items-center gap-1 neo-shadow-sm neo-press"
            >
              <Zap className="w-3.5 h-3.5" /> {busy === "align" ? "Aligning…" : "Auto-align"}
            </button>
            <button
              type="button"
              disabled={!host}
              onClick={() =>
                ask({
                  title: "Reset every speaker?",
                  message: "Volume, channels, delay, phase, balance and solo go back to defaults for all speakers.",
                  confirmLabel: "Reset",
                  destructive: true,
                  onConfirm: resetMatrix,
                })
              }
              className="px-3 h-8 border-2 border-ink bg-white font-mono text-[11px] font-bold uppercase flex items-center gap-1 neo-shadow-sm neo-press"
            >
              <RotateCcw className="w-3.5 h-3.5" /> Reset
            </button>
          </div>
        </div>

        {!host ? (
          <div className="border-2 border-dashed border-ink p-8 font-body text-sm text-moss text-center">
            The matrix controls the speakers of a session you host. Start hosting, and speakers appear here as they join.
          </div>
        ) : clients.length === 0 ? (
          <div className="border-2 border-dashed border-ink p-8 font-body text-sm text-moss text-center">
            No speakers yet. On each other computer, type {spacedCode(host.code)} and press Join.
          </div>
        ) : (
          <>
            <div className="hidden 2xl:grid grid-cols-12 gap-3 px-3 font-mono text-[11px] font-bold text-moss">
              <span className="col-span-3">SPEAKER</span>
              <span className="col-span-3">CHANNELS</span>
              <span className="col-span-2">DELAY</span>
              <span className="col-span-2">BALANCE</span>
              <span className="col-span-2 text-right">PHASE · SOLO · MUTE · TONE</span>
            </div>
            {clients.map((c) => (
              <Row key={c.id} client={c} />
            ))}
          </>
        )}
      </div>
    </div>
  );
};
