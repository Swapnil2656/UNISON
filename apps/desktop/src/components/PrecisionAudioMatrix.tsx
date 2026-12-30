import React, { useEffect, useState } from "react";
import { Mic, RotateCcw, Save, Sparkles, Volume2, VolumeX } from "lucide-react";
import type { ChannelMode, ClientSpeakerInfo, EqSettings } from "../lib/api";
import * as api from "../lib/api";
import { spacedCode, useAppStore } from "../store/useAppStore";

const MODES: ChannelMode[] = ["Stereo", "Left", "Right", "Mono"];
const MAX_DELAY_MS = 250;

const ToggleChip: React.FC<{
  on: boolean;
  onClick: () => void;
  label: string;
  title: string;
  tone?: "accent" | "amber" | "rose";
}> = ({ on, onClick, label, title, tone = "accent" }) => {
  const activeCls =
    tone === "rose"
      ? "lg-tint-rose text-rose-100"
      : tone === "amber"
        ? "lg-tint-amber text-amber-100"
        : "lg-active-pill text-black";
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

const ZONE_OPTIONS = ["Unassigned", "Living Room", "Kitchen", "Bedroom", "Office", "Patio"];

const MixerStrip: React.FC<{ client: ClientSpeakerInfo }> = ({ client }) => {
  const { speaker, testTone, speakerZones, setSpeakerZone, setNotice, fail } = useAppStore();
  const [delay, setDelay] = useState(client.delay_ms);
  const [balance, setBalance] = useState(client.balance);
  const [measuring, setMeasuring] = useState(false);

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
          <select
            aria-label={`${client.name} zone`}
            value={speakerZones[client.name] || "Unassigned"}
            onChange={(e) => setSpeakerZone(client.name, e.target.value === "Unassigned" ? "" : e.target.value)}
            className="mt-1 bg-white/[0.06] border border-white/[0.12] rounded-full px-2 py-0.5 text-[10px] text-white/75 focus:outline-none"
          >
            {ZONE_OPTIONS.map((z) => (
              <option key={z} value={z}>{z}</option>
            ))}
          </select>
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
                  active ? "lg-active-pill text-black" : "text-white/52 hover:text-white/88 border border-transparent"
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
          tone="accent"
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
          disabled={measuring}
          onClick={async () => {
            setMeasuring(true);
            try {
              const res = await api.acousticAlignSpeaker(client.id);
              if (res.confidence >= 0.25) {
                commitDelay(res.delay_ms);
                setNotice({ kind: "info", text: `${client.name}: ${res.message} Applied to delay trim.` });
              } else {
                setNotice({ kind: "info", text: `${client.name}: ${res.message}` });
              }
            } catch (e) {
              fail(e);
            } finally {
              setMeasuring(false);
            }
          }}
          title="Acoustic Align using host microphone"
          aria-label={`Acoustic align ${client.name}`}
          className={`lg-btn w-7 h-7 rounded-full flex items-center justify-center ${measuring ? "animate-pulse" : ""}`}
        >
          <Mic className="w-3.5 h-3.5" />
        </button>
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

const EqPanel: React.FC = () => {
  const { status, eqSettings, setEqSettings, startHosting, busy } = useAppStore();
  const isHost = Boolean(status?.host);

  const update = (patch: Partial<EqSettings>) => {
    setEqSettings({ ...eqSettings, ...patch });
  };

  const bands: Array<{ key: "low_db" | "mid_db" | "high_db"; label: string; freq: string }> = [
    { key: "low_db", label: "Low", freq: "150 Hz" },
    { key: "mid_db", label: "Mid", freq: "1 kHz" },
    { key: "high_db", label: "High", freq: "6.5 kHz" },
  ];

  return (
    <div className="lg-panel rounded-[22px] p-4 flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-[13.5px] font-semibold text-white">Master EQ &amp; Limiter</div>
          <div className="text-[11px] text-white/48">
            {isHost
              ? "Live DSP active on broadcast and monitor output."
              : "Host a room to hear EQ live on Spotify, Apple Music, or YouTube Music."}
          </div>
        </div>
        <div className="flex items-center gap-2">
          {!isHost && (
            <button
              type="button"
              disabled={busy !== null}
              onClick={startHosting}
              className="lg-btn-emerald h-7 px-3 font-mono text-[10px] font-bold uppercase"
            >
              Start Host
            </button>
          )}
          <ToggleChip
            on={eqSettings.limiter_enabled}
            onClick={() => update({ limiter_enabled: !eqSettings.limiter_enabled })}
            label={eqSettings.limiter_enabled ? "Limiter On" : "Limiter Off"}
            title="Soft anti-clip limiter"
            tone="accent"
          />
          <button
            type="button"
            onClick={() => update({ low_db: 0, mid_db: 0, high_db: 0 })}
            className="lg-btn h-7 px-3 rounded-full text-[11px] font-medium"
          >
            Flat
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        {bands.map(({ key, label, freq }) => (
          <label key={key} className="lg-card rounded-[16px] px-3.5 py-2.5 flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-[11.5px]">
              <span className="font-semibold text-white">
                {label} <span className="text-white/45 font-normal">· {freq}</span>
              </span>
              <span className="font-mono text-white/80 tabular">
                {eqSettings[key] > 0 ? `+${eqSettings[key].toFixed(1)}` : eqSettings[key].toFixed(1)} dB
              </span>
            </div>
            <input
              type="range"
              min={-15}
              max={15}
              step={0.5}
              value={eqSettings[key]}
              onChange={(e) => update({ [key]: Number(e.target.value) })}
              className="lg-slider w-full"
            />
          </label>
        ))}
      </div>
    </div>
  );
};

const ZonesPanel: React.FC = () => {
  const { clients, speakerZones, setZoneMute, setZoneVolume } = useAppStore();
  const zones = Array.from(new Set(clients.map((c) => speakerZones[c.name] || "Unassigned")));
  if (clients.length === 0 || (zones.length === 1 && zones[0] === "Unassigned")) return null;

  return (
    <div className="lg-panel rounded-[22px] p-4 flex flex-col gap-3">
      <div>
        <div className="text-[13.5px] font-semibold text-white">Speaker Zones</div>
        <div className="text-[11px] text-white/48">Control volume and mute across grouped rooms at once.</div>
      </div>
      <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3">
        {zones.map((zone) => {
          const members = clients.filter((c) => (speakerZones[c.name] || "Unassigned") === zone);
          const avgVol = members.reduce((acc, c) => acc + c.volume, 0) / members.length;
          const allMuted = members.every((c) => c.muted);
          return (
            <div key={zone} className="lg-card rounded-[16px] p-3 flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-[12.5px] font-semibold text-white">{zone}</div>
                  <div className="text-[10.5px] text-white/48">{members.length} speaker{members.length === 1 ? "" : "s"}</div>
                </div>
                <button
                  type="button"
                  onClick={() => setZoneMute(zone, !allMuted)}
                  className={`h-7 px-2.5 rounded-full text-[11px] font-medium flex items-center gap-1 ${
                    allMuted ? "lg-tint-rose text-rose-100" : "lg-btn text-white/80"
                  }`}
                >
                  {allMuted ? <VolumeX className="w-3 h-3" /> : <Volume2 className="w-3 h-3" />}
                  {allMuted ? "Muted" : "Mute"}
                </button>
              </div>
              <input
                type="range"
                min={0}
                max={100}
                value={Math.round(avgVol * 100)}
                onChange={(e) => setZoneVolume(zone, Number(e.target.value) / 100)}
                className="lg-slider w-full"
              />
            </div>
          );
        })}
      </div>
    </div>
  );
};

export const PrecisionAudioMatrix: React.FC<{ embedded?: boolean }> = ({ embedded = false }) => {
  const { status, clients, autoAlign, resetMatrix, savePreset, loadPreset, hasPreset, activePreset, ask, busy } =
    useAppStore();
  const [slot, setSlot] = useState(activePreset ?? 1);
  const host = status?.host;

  return (
    <div className={`w-full ${embedded ? "border-t border-[#262626] p-5" : "px-6 pt-10 pb-6"} bg-transparent flex flex-col gap-4`}>
      <div className="flex flex-wrap items-end justify-between gap-4 px-1">
        <div>
          <h2 className="text-[20px] font-bold uppercase tracking-tight text-white">Speakers &amp; Routing</h2>
          <p className="text-[12px] text-white/50 mt-0.5">
            Fine-tune channels, delay trim, stereo balance, phase, zones, and presets per speaker.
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
                        ? "lg-active-pill text-black"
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

      {!embedded && host && <EqPanel />}
      {host && <ZonesPanel />}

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
