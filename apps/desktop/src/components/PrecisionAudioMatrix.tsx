import React, { useEffect, useState } from "react";
import { RotateCcw, Save, Sparkles, Volume2 } from "lucide-react";
import type { ChannelMode, ClientSpeakerInfo } from "../lib/api";
import { spacedCode, useAppStore } from "../store/useAppStore";

const MODES: ChannelMode[] = ["Stereo", "Left", "Right", "Mono"];
const MAX_DELAY_MS = 250;

const ToggleChip: React.FC<{
  on: boolean;
  onClick: () => void;
  label: string;
  title: string;
  tone?: "indigo" | "amber" | "rose";
}> = ({ on, onClick, label, title, tone = "indigo" }) => {
  const activeCls =
    tone === "rose"
      ? "lg-tint-rose text-rose-100"
      : tone === "amber"
        ? "lg-tint-amber text-amber-100"
        : "lg-active-pill text-white";
  return (
    <button
      type="button"
      aria-pressed={on}
      title={title}
      onClick={onClick}
      className={`h-7 px-2.5 rounded-full text-[11px] font-semibold transition-all ${
        on ? activeCls : "lg-btn text-white/68"
      }`}
    >
      {label}
    </button>
  );
};

const MixerStrip: React.FC<{ client: ClientSpeakerInfo }> = ({ client }) => {
  const { speaker, testTone } = useAppStore();
  const [delay, setDelay] = useState(client.delay_ms);
  const [balance, setBalance] = useState(client.balance);

  useEffect(() => setDelay(client.delay_ms), [client.delay_ms]);
  useEffect(() => setBalance(client.balance), [client.balance]);

  const commitDelay = (value: number) => {
    if (!Number.isFinite(value)) {
      setDelay(client.delay_ms);
      return;
    }
    const clamped = Math.round(Math.max(-MAX_DELAY_MS, Math.min(MAX_DELAY_MS, value)) * 10) / 10;
    setDelay(clamped);
    speaker(client.id, { delay_ms: clamped });
  };
  const commitBalance = (value: number) => {
    const snapped = Math.abs(value) < 0.05 ? 0 : Math.round(value * 100) / 100;
    setBalance(snapped);
    speaker(client.id, { balance: snapped });
  };

  return (
    <div className="lg-panel rounded-[22px] p-4 grid grid-cols-12 gap-4 items-center">
      {/* Speaker Identity */}
      <div className="col-span-12 xl:col-span-3 flex items-center gap-2.5 min-w-0">
        <span
          className={`w-2 h-2 rounded-full shrink-0 ${
            client.status === "locked"
              ? "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]"
              : client.status === "muted"
                ? "bg-white/30"
                : "bg-amber-300 animate-pulse"
          }`}
        />
        <div className="min-w-0">
          <div className="text-[13.5px] font-semibold text-white truncate">{client.name}</div>
          <div className="text-[11px] font-mono text-white/48 tabular truncate">
            {client.output_latency_ms === null ? "Card delay unknown" : `${client.output_latency_ms.toFixed(1)} ms card`}
          </div>
        </div>
      </div>

      {/* Liquid Segmented Channel Mode */}
      <div className="col-span-12 md:col-span-6 xl:col-span-3">
        <div
          role="radiogroup"
          aria-label={`${client.name} channels`}
          className="lg-well grid grid-cols-4 p-0.5 rounded-full"
        >
          {MODES.map((mode) => {
            const active = client.channel_mode === mode;
            return (
              <button
                key={mode}
                type="button"
                role="radio"
                aria-checked={active}
                onClick={() => speaker(client.id, { channel_mode: mode })}
                className={`h-7 rounded-full text-[10.5px] font-semibold transition-all ${
                  active ? "lg-active-pill text-white" : "text-white/52 hover:text-white/88 border border-transparent"
                }`}
              >
                {mode}
              </button>
            );
          })}
        </div>
      </div>

      {/* Precision Delay Stepper */}
      <div className="col-span-12 md:col-span-6 xl:col-span-2 flex items-center gap-1" aria-label={`${client.name} delay`}>
        <button
          type="button"
          onClick={() => commitDelay(delay - 1)}
          className="lg-btn h-7 w-7 rounded-full text-[10.5px] font-mono font-semibold"
          title="−1 ms"
        >
          −1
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
          className="lg-input h-7 w-16 rounded-full px-1.5 text-center font-mono text-[11.5px] font-semibold tabular"
        />
        <button
          type="button"
          onClick={() => commitDelay(delay + 1)}
          className="lg-btn h-7 w-7 rounded-full text-[10.5px] font-mono font-semibold"
          title="+1 ms"
        >
          +1
        </button>
        <span className="text-[10.5px] font-mono text-white/48 ml-0.5">ms</span>
      </div>

      {/* Stereo Balance */}
      <div className="col-span-12 md:col-span-5 xl:col-span-2 flex items-center gap-2">
        <span className="text-[10px] font-mono font-semibold text-white/48">L</span>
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
          className="lg-slider flex-1"
        />
        <span className="text-[10px] font-mono font-semibold text-white/48">R</span>
      </div>

      {/* Phase / Solo / Mute / Tone */}
      <div className="col-span-12 md:col-span-7 xl:col-span-2 flex items-center gap-1.5 justify-end flex-wrap">
        <ToggleChip
          on={client.phase_inverted}
          onClick={() => speaker(client.id, { phase_inverted: !client.phase_inverted })}
          label="Ø"
          title="Invert phase 180°"
          tone="amber"
        />
        <ToggleChip
          on={client.solo}
          onClick={() => speaker(client.id, { solo: !client.solo })}
          label="S"
          title="Solo this speaker"
          tone="indigo"
        />
        <ToggleChip
          on={client.muted}
          onClick={() => speaker(client.id, { muted: !client.muted })}
          label="M"
          title="Mute this speaker"
          tone="rose"
        />
        <button
          type="button"
          onClick={() => testTone(client.id)}
          title="Play 440 Hz test tone (1.5s)"
          aria-label={`Test tone on ${client.name}`}
          className="lg-btn w-7 h-7 rounded-full flex items-center justify-center"
        >
          <Volume2 className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};

export const PrecisionAudioMatrix: React.FC = () => {
  const { status, clients, autoAlign, resetMatrix, savePreset, loadPreset, hasPreset, activePreset, ask, busy } =
    useAppStore();
  const [slot, setSlot] = useState(activePreset ?? 1);
  const host = status?.host;

  return (
    <div className="max-w-[1080px] mx-auto px-6 py-5 flex flex-col gap-5">
      <div className="flex flex-wrap items-end justify-between gap-4 px-1">
        <div>
          <h1 className="text-[24px] font-semibold tracking-tight text-white">Speaker Matrix</h1>
          <p className="text-[13px] text-white/58 mt-0.5">
            Fine-tune routing, acoustic distance delay, stereo balance, and phase per speaker.
          </p>
        </div>
        {host && (
          <span className="lg-card px-3.5 py-1 rounded-full font-mono text-[11px] text-white/75 tabular">
            Code {spacedCode(host.code)} · Monitor {host.monitor_delay_ms.toFixed(1)} ms
          </span>
        )}
      </div>

      {/* Presets & Actions Capsule */}
      <div className="lg-card rounded-full p-2 pl-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <span className="text-[11px] font-medium text-white/55">Presets</span>
          <div className="lg-well flex items-center gap-1 p-0.5 rounded-full">
            {[1, 2, 3, 4].map((n) => {
              const saved = hasPreset(n);
              const active = activePreset === n;
              return (
                <button
                  key={n}
                  type="button"
                  onClick={() => {
                    setSlot(n);
                    if (saved) loadPreset(n);
                  }}
                  title={saved ? `Load preset ${n}` : `Preset ${n} is empty`}
                  className={`w-7 h-7 rounded-full font-mono text-[11.5px] font-semibold transition-all ${
                    active
                      ? "lg-btn-accent"
                      : slot === n
                        ? "lg-active-pill text-white"
                        : saved
                          ? "text-white/80 hover:bg-white/[0.08]"
                          : "text-white/35 hover:bg-white/[0.06]"
                  }`}
                >
                  {n}
                </button>
              );
            })}
          </div>
          <button
            type="button"
            onClick={() => savePreset(slot)}
            disabled={clients.length === 0}
            className="lg-btn h-8 px-3.5 rounded-full text-[11.5px] font-medium flex items-center gap-1.5"
          >
            <Save className="w-3.5 h-3.5" />
            Save Slot {slot}
          </button>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={autoAlign}
            disabled={!host || busy === "align" || clients.length === 0}
            className="lg-btn-accent h-8 px-4 rounded-full text-[11.5px] font-semibold flex items-center gap-1.5"
          >
            <Sparkles className={`w-3.5 h-3.5 ${busy === "align" ? "animate-pulse" : ""}`} />
            {busy === "align" ? "Aligning…" : "Auto-Align"}
          </button>
          <button
            type="button"
            disabled={!host}
            onClick={() =>
              ask({
                title: "Reset all speakers?",
                message: "Volume, channels, delay, phase, balance, and solo will reset to defaults for every speaker.",
                confirmLabel: "Reset",
                destructive: true,
                onConfirm: resetMatrix,
              })
            }
            className="lg-btn h-8 px-3.5 rounded-full text-[11.5px] font-medium flex items-center gap-1.5"
          >
            <RotateCcw className="w-3.5 h-3.5" />
            Reset
          </button>
        </div>
      </div>

      {!host ? (
        <div className="lg-card rounded-[24px] border-dashed px-6 py-12 text-center text-[13px] text-white/55">
          Start hosting a session to configure individual speaker channels and timing.
        </div>
      ) : clients.length === 0 ? (
        <div className="lg-card rounded-[24px] border-dashed px-6 py-12 text-center text-[13px] text-white/55">
          No speakers connected yet. Join with code{" "}
          <span className="font-mono text-white font-semibold">{spacedCode(host.code)}</span> on another device.
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <div className="hidden xl:grid grid-cols-12 gap-4 px-4 text-[10.5px] font-semibold uppercase tracking-wider text-white/45">
            <span className="col-span-3">Speaker</span>
            <span className="col-span-3">Channels</span>
            <span className="col-span-2">Delay Trim</span>
            <span className="col-span-2">Balance</span>
            <span className="col-span-2 text-right">Controls</span>
          </div>
          {clients.map((c) => (
            <MixerStrip key={c.id} client={c} />
          ))}
        </div>
      )}
    </div>
  );
};
